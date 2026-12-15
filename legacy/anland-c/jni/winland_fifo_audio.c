#define _GNU_SOURCE
/*
 * C-only audio bridge for the proot desktop session (playback + microphone).
 *
 * Playback: the guest PulseAudio daemon (module-pipe-sink) writes raw s16le
 * stereo PCM into <files>/tmp/audio_bridge/fifo. This file drains that FIFO and
 * pushes the samples into an AAudio output stream, so the desktop hears sound
 * on the Android speaker.
 *
 * Microphone: the guest's module-pipe-source reads s16le mono PCM from
 * <files>/tmp/audio_bridge/mic_fifo, so something on the Android side has to
 * write the microphone samples there. The input stream is read in a thread and
 * the frames are handed to the FIFO writer, which never blocks the reader: a
 * guest that is not recording (or a FIFO that does not exist yet) simply drops
 * the samples instead of stalling AAudio.
 *
 * Two rules drive the design, both learned the hard way:
 *
 *  1. The FIFO must be drained even when there is no live AAudio stream. A dead
 *     stream (state DISCONNECTED after a route change) never starts again, and
 *     a pipe sink whose 64 KB buffer fills blocks the writing app inside the
 *     guest forever. Discarding samples is far better than freezing Plasma.
 *  2. The output stream must be rebuilt after any error. AAudio can close the
 *     stream underneath us (device switch, app to background, HAL restart) and
 *     the old handle stays dead, so we drop it and reopen at most once a second.
 *
 * Sample rate is pinned to the guest's 44100 Hz; AAudio resamples to the device
 * rate internally.
 */

#include <jni.h>
#include <aaudio/AAudio.h>
#include <android/log.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define TAG "WinlandFifoAudio"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, TAG, __VA_ARGS__)
#define LOGW(...) __android_log_print(ANDROID_LOG_WARN, TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, TAG, __VA_ARGS__)

#define SAMPLE_RATE 44100
#define CHANNELS 2
#define BYTES_PER_FRAME (CHANNELS * 2)
/* 400 ms of audio is plenty to ride out scheduling hiccups without adding lag. */
#define RING_FRAMES ((SAMPLE_RATE * 4) / 10)
#define READ_CHUNK 8192
#define REBUILD_INTERVAL_MS 1000
#define FIFO_RETRY_MS 200
#define READ_RETRY_US 5000

struct fifo_bridge {
    pthread_mutex_t ring_lock;
    pthread_t thread;
    volatile bool running;
    char fifo_path[512];

    uint8_t *ring;          /* RING_FRAMES * BYTES_PER_FRAME */
    size_t head;            /* write index, in frames */
    size_t tail;            /* read index, in frames */
    size_t fill;            /* frames available */

    AAudioStream *stream;   /* guarded by stream_lock */
    pthread_mutex_t stream_lock;
    int64_t last_rebuild_ms;
    bool logged_fifo_connect;
};

static struct fifo_bridge g = {
    .ring_lock = PTHREAD_MUTEX_INITIALIZER,
    .stream_lock = PTHREAD_MUTEX_INITIALIZER,
};

static int64_t now_ms(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

/* Microphone side: AAudio input -> guest PulseAudio pipe source.
 *
 * The guest asks for 44100 Hz mono s16le (module-pipe-source), and AAudio
 * resamples the device rate to that. Keeping the write side non-blocking is
 * what makes this safe: PulseAudio only drains its pipe source while a client
 * records from it, so a blocking write would otherwise wedge the capture
 * thread for the whole session. */
#define MIC_CHANNELS 1
#define MIC_BYTES_PER_FRAME (MIC_CHANNELS * 2)
#define MIC_READ_TIMEOUT_MS 100
#define MIC_READ_FRAMES 1024

struct mic_bridge {
    pthread_t thread;
    volatile bool running;
    char fifo_path[512];
    AAudioStream *stream;
};

static struct mic_bridge m;

static AAudioStream *open_mic_stream(void)
{
    AAudioStreamBuilder *bld = NULL;
    if (AAudio_createStreamBuilder(&bld) != AAUDIO_OK || !bld) {
        LOGE("mic: could not create AAudio builder");
        return NULL;
    }
    AAudioStreamBuilder_setDirection(bld, AAUDIO_DIRECTION_INPUT);
    AAudioStreamBuilder_setFormat(bld, AAUDIO_FORMAT_PCM_I16);
    AAudioStreamBuilder_setChannelCount(bld, MIC_CHANNELS);
    AAudioStreamBuilder_setSampleRate(bld, SAMPLE_RATE);
    AAudioStreamBuilder_setSharingMode(bld, AAUDIO_SHARING_MODE_SHARED);
    AAudioStreamBuilder_setPerformanceMode(bld, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY);
    AAudioStreamBuilder_setInputPreset(bld, AAUDIO_INPUT_PRESET_VOICE_RECOGNITION);

    AAudioStream *stream = NULL;
    aaudio_result_t r = AAudioStreamBuilder_openStream(bld, &stream);
    AAudioStreamBuilder_delete(bld);
    if (r != AAUDIO_OK || !stream) {
        /* A missing/denied microphone is normal (permission not granted, or no
         * input device); log once per attempt and let the caller retry. */
        LOGW("mic: open input stream failed: %s", AAudio_convertResultToText(r));
        return NULL;
    }
    r = AAudioStream_requestStart(stream);
    if (r != AAUDIO_OK) {
        LOGW("mic: start input stream failed: %s", AAudio_convertResultToText(r));
        AAudioStream_close(stream);
        return NULL;
    }
    LOGI("mic: input stream started (%d Hz, %d ch)",
         AAudioStream_getSampleRate(stream), AAudioStream_getChannelCount(stream));
    return stream;
}

static void *mic_thread(void *arg)
{
    (void)arg;
    static int16_t frames[MIC_READ_FRAMES * MIC_CHANNELS];
    int fd = -1;
    int64_t last_open = 0;

    LOGI("mic: bridge running on %s", m.fifo_path);

    while (m.running) {
        /* The FIFO belongs to the guest's PulseAudio (module-pipe-source
         * creates it); never create it here, just wait for it. */
        if (fd < 0) {
            fd = open(m.fifo_path, O_WRONLY | O_NONBLOCK);
            if (fd < 0) {
                if (errno != ENXIO && errno != ENOENT) {
                    LOGW("mic: open(%s) failed: %s", m.fifo_path, strerror(errno));
                }
                usleep(FIFO_RETRY_MS * 1000);
                continue;
            }
            LOGI("mic: connected to guest FIFO");
        }

        if (!m.stream) {
            int64_t now = now_ms();
            if (now - last_open >= REBUILD_INTERVAL_MS) {
                last_open = now;
                m.stream = open_mic_stream();
            }
            if (!m.stream) {
                usleep(FIFO_RETRY_MS * 1000);
                continue;
            }
        }

        aaudio_stream_state_t st = AAudioStream_getState(m.stream);
        if (st == AAUDIO_STREAM_STATE_DISCONNECTED || st == AAUDIO_STREAM_STATE_CLOSED ||
            st == AAUDIO_STREAM_STATE_STOPPING || st == AAUDIO_STREAM_STATE_STOPPED) {
            AAudioStream_close(m.stream);
            m.stream = NULL;
            continue;
        }

        /* Blocking-style read: frames read, or a negative AAudio error code. */
        int32_t got = AAudioStream_read(m.stream, frames, MIC_READ_FRAMES,
                                        MIC_READ_TIMEOUT_MS * 1000000LL);
        if (got < 0) {
            LOGW("mic: read failed: %s", AAudio_convertResultToText(got));
            AAudioStream_close(m.stream);
            m.stream = NULL;
            continue;
        }
        if (got == 0) continue;

        const uint8_t *src = (const uint8_t *)frames;
        size_t left = (size_t)got * MIC_BYTES_PER_FRAME;
        while (left > 0) {
            ssize_t n = write(fd, src, left);
            if (n > 0) {
                src += n;
                left -= (size_t)n;
                continue;
            }
            if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
                /* Nobody is recording: drop the rest of this buffer and keep
                 * reading so the microphone stream never backs up. */
                break;
            }
            if (n < 0 && errno == EINTR) continue;
            /* EPIPE: the guest closed its end (recording stopped). */
            close(fd);
            fd = -1;
            break;
        }
    }

    if (fd >= 0) close(fd);
    if (m.stream) {
        AAudioStream_requestStop(m.stream);
        AAudioStream_close(m.stream);
        m.stream = NULL;
    }
    LOGI("mic: bridge stopped");
    return NULL;
}

/* ---- ring buffer ---- */

/* Append whole frames, dropping the oldest audio when the reader falls behind
 * (keeps latency bounded instead of growing an unbounded backlog). */
static void ring_push(const uint8_t *src, size_t frames)
{
    pthread_mutex_lock(&g.ring_lock);
    for (size_t i = 0; i < frames; i++) {
        memcpy(g.ring + g.head * BYTES_PER_FRAME, src + i * BYTES_PER_FRAME, BYTES_PER_FRAME);
        g.head = (g.head + 1) % RING_FRAMES;
        if (g.fill == RING_FRAMES) {
            g.tail = (g.tail + 1) % RING_FRAMES;
        } else {
            g.fill++;
        }
    }
    pthread_mutex_unlock(&g.ring_lock);
}

/* ---- AAudio ---- */

static aaudio_data_callback_result_t play_data_cb(AAudioStream *stream, void *userdata,
                                                  void *audio_data, int32_t num_frames)
{
    (void)stream;
    (void)userdata;
    uint8_t *out = audio_data;
    const size_t want = (size_t)num_frames;
    memset(out, 0, want * BYTES_PER_FRAME);

    pthread_mutex_lock(&g.ring_lock);
    size_t take = g.fill < want ? g.fill : want;
    for (size_t i = 0; i < take; i++) {
        memcpy(out + i * BYTES_PER_FRAME, g.ring + g.tail * BYTES_PER_FRAME, BYTES_PER_FRAME);
        g.tail = (g.tail + 1) % RING_FRAMES;
    }
    g.fill -= take;
    pthread_mutex_unlock(&g.ring_lock);
    return AAUDIO_CALLBACK_RESULT_CONTINUE;
}

static void play_error_cb(AAudioStream *stream, void *userdata, aaudio_result_t error)
{
    (void)stream;
    (void)userdata;
    LOGW("output stream error: %s; will rebuild", AAudio_convertResultToText(error));
}

static AAudioStream *open_play_stream(void)
{
    AAudioStreamBuilder *bld = NULL;
    if (AAudio_createStreamBuilder(&bld) != AAUDIO_OK || !bld) {
        LOGE("could not create AAudio builder");
        return NULL;
    }
    AAudioStreamBuilder_setDirection(bld, AAUDIO_DIRECTION_OUTPUT);
    AAudioStreamBuilder_setFormat(bld, AAUDIO_FORMAT_PCM_I16);
    AAudioStreamBuilder_setChannelCount(bld, CHANNELS);
    AAudioStreamBuilder_setSampleRate(bld, SAMPLE_RATE);
    AAudioStreamBuilder_setSharingMode(bld, AAUDIO_SHARING_MODE_SHARED);
    AAudioStreamBuilder_setPerformanceMode(bld, AAUDIO_PERFORMANCE_MODE_NONE);
    AAudioStreamBuilder_setUsage(bld, AAUDIO_USAGE_MEDIA);
    AAudioStreamBuilder_setContentType(bld, AAUDIO_CONTENT_TYPE_MUSIC);
    AAudioStreamBuilder_setDataCallback(bld, play_data_cb, NULL);
    AAudioStreamBuilder_setErrorCallback(bld, play_error_cb, NULL);

    AAudioStream *stream = NULL;
    aaudio_result_t r = AAudioStreamBuilder_openStream(bld, &stream);
    AAudioStreamBuilder_delete(bld);
    if (r != AAUDIO_OK || !stream) {
        LOGE("open output stream failed: %s", AAudio_convertResultToText(r));
        return NULL;
    }
    r = AAudioStream_requestStart(stream);
    if (r != AAUDIO_OK) {
        LOGE("start output stream failed: %s", AAudio_convertResultToText(r));
        AAudioStream_close(stream);
        return NULL;
    }
    LOGI("output stream started (%d Hz, %d ch)",
         AAudioStream_getSampleRate(stream), AAudioStream_getChannelCount(stream));
    return stream;
}

static void close_play_stream_locked(void)
{
    if (!g.stream) return;
    AAudioStream_requestStop(g.stream);
    AAudioStream_close(g.stream);
    g.stream = NULL;
}

/* ---- reader thread ---- */

static bool stream_is_dead_locked(void)
{
    if (!g.stream) return true;
    aaudio_stream_state_t st = AAudioStream_getState(g.stream);
    if (st == AAUDIO_STREAM_STATE_DISCONNECTED || st == AAUDIO_STREAM_STATE_CLOSED ||
        st == AAUDIO_STREAM_STATE_STOPPING || st == AAUDIO_STREAM_STATE_STOPPED) {
        return true;
    }
    return false;
}

static void maybe_rebuild_stream(void)
{
    pthread_mutex_lock(&g.stream_lock);
    bool dead = stream_is_dead_locked();
    if (dead) close_play_stream_locked();
    int64_t now = now_ms();
    if (!g.stream && now - g.last_rebuild_ms >= REBUILD_INTERVAL_MS) {
        g.last_rebuild_ms = now;
        g.stream = open_play_stream();
    }
    pthread_mutex_unlock(&g.stream_lock);
}

static bool has_live_stream(void)
{
    pthread_mutex_lock(&g.stream_lock);
    bool live = !stream_is_dead_locked();
    pthread_mutex_unlock(&g.stream_lock);
    return live;
}

static int open_fifo_nonblock(void)
{
    struct stat st;
    if (stat(g.fifo_path, &st) != 0) {
        if (mkfifo(g.fifo_path, 0666) != 0 && errno != EEXIST) {
            LOGE("mkfifo(%s) failed: %s", g.fifo_path, strerror(errno));
            return -1;
        }
        chmod(g.fifo_path, 0666);
    }
    int fd = open(g.fifo_path, O_RDONLY | O_NONBLOCK);
    if (fd < 0 && errno == ENXIO) {
        /* No guest writer connected yet; that is not an error. */
        return -2;
    }
    return fd;
}

/* True when the FIFO on disk is no longer the inode we hold open (the guest
 * recreated it at boot). Only then may the read end be dropped: closing a
 * read end while the guest's PulseAudio is writing makes the write fail with
 * EPIPE/SIGPIPE, which took the guest daemon down and silenced the session. */
static bool fifo_path_replaced(int fd)
{
    struct stat by_path, by_fd;
    if (stat(g.fifo_path, &by_path) != 0) return true;
    if (fstat(fd, &by_fd) != 0) return true;
    return by_path.st_dev != by_fd.st_dev || by_path.st_ino != by_fd.st_ino;
}

static void *reader_thread(void *arg)
{
    (void)arg;
    uint8_t buf[READ_CHUNK];
    int fd = -1;
    bool idle_logged = false;
    int64_t last_stat_ms = now_ms();
    int64_t stat_bytes = 0;

    LOGI("FIFO bridge running on %s", g.fifo_path);

    while (g.running) {
        /* Throughput probe: makes "the guest is not producing audio" and
         * "AAudio is not playing it" distinguishable in logcat. */
        int64_t now = now_ms();
        if (now - last_stat_ms >= 5000) {
            int64_t delta = stat_bytes;
            stat_bytes = 0;
            last_stat_ms = now;
            pthread_mutex_lock(&g.stream_lock);
            bool live = !stream_is_dead_locked();
            pthread_mutex_unlock(&g.stream_lock);
            LOGI("playback: %lld bytes in 5s, live_stream=%d, buffered_frames=%zu",
                 (long long)delta, live ? 1 : 0, g.fill);
        }

        if (fd < 0) {
            maybe_rebuild_stream();
            fd = open_fifo_nonblock();
            if (fd < 0) {
                usleep(FIFO_RETRY_MS * 1000);
                continue;
            }
            g.logged_fifo_connect = true;
            idle_logged = false;
            LOGI("connected to guest FIFO");
        }

        ssize_t n = read(fd, buf, sizeof(buf));
        if (n > 0) {
            size_t frames = (size_t)n / BYTES_PER_FRAME;
            if (frames > 0) {
                /* Queued even when the stream is momentarily dead: the ring
                 * keeps only the newest 400 ms, so nothing accumulates, and
                 * a rebuilt stream starts with sound instead of silence. */
                ring_push(buf, frames);
                stat_bytes += n;
            }
            continue;
        }
        if (n == 0) {
            /* No writer attached yet. Hold the read end open: it is the same
             * inode the guest will open, and tearing it down mid-write killed
             * the guest's PulseAudio. Reopen only if the guest replaced it. */
            if (!idle_logged) {
                LOGI("guest FIFO has no writer yet; holding it open");
                idle_logged = true;
            }
            maybe_rebuild_stream();
            if (fifo_path_replaced(fd)) {
                LOGI("guest FIFO was recreated; reopening");
                close(fd);
                fd = -1;
            }
            usleep(READ_RETRY_US);
            continue;
        }
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            maybe_rebuild_stream();
            usleep(READ_RETRY_US);
            continue;
        }
        LOGE("FIFO read failed: %s", strerror(errno));
        close(fd);
        fd = -1;
        usleep(FIFO_RETRY_MS * 1000);
    }

    if (fd >= 0) close(fd);
    pthread_mutex_lock(&g.stream_lock);
    close_play_stream_locked();
    pthread_mutex_unlock(&g.stream_lock);
    LOGI("FIFO bridge stopped");
    return NULL;
}

/* ---- JNI entry points (com.winland.server.AnlandNative) ---- */

JNIEXPORT jboolean JNICALL
Java_com_winland_server_AnlandNative_nativeStartFifoAudio(JNIEnv *env, jobject thiz, jstring path)
{
    (void)thiz;
    if (g.running) return JNI_TRUE;
    if (!path) return JNI_FALSE;

    const char *utf = (*env)->GetStringUTFChars(env, path, NULL);
    if (!utf) return JNI_FALSE;
    size_t len = strlen(utf);
    if (len == 0 || len >= sizeof(g.fifo_path)) {
        (*env)->ReleaseStringUTFChars(env, path, utf);
        LOGE("invalid FIFO path");
        return JNI_FALSE;
    }
    strncpy(g.fifo_path, utf, sizeof(g.fifo_path) - 1);
    g.fifo_path[sizeof(g.fifo_path) - 1] = '\0';
    (*env)->ReleaseStringUTFChars(env, path, utf);

    if (!g.ring) {
        g.ring = calloc(RING_FRAMES, BYTES_PER_FRAME);
        if (!g.ring) {
            LOGE("out of memory for the audio ring");
            return JNI_FALSE;
        }
    }
    pthread_mutex_lock(&g.ring_lock);
    g.head = g.tail = g.fill = 0;
    pthread_mutex_unlock(&g.ring_lock);
    g.last_rebuild_ms = 0;
    g.running = true;

    if (pthread_create(&g.thread, NULL, reader_thread, NULL) != 0) {
        LOGE("could not start the FIFO reader thread");
        g.running = false;
        return JNI_FALSE;
    }
    return JNI_TRUE;
}

JNIEXPORT void JNICALL
Java_com_winland_server_AnlandNative_nativeStopFifoAudio(JNIEnv *env, jobject thiz)
{
    (void)env;
    (void)thiz;
    if (!g.running) return;
    g.running = false;
    pthread_join(g.thread, NULL);
    pthread_mutex_lock(&g.ring_lock);
    g.head = g.tail = g.fill = 0;
    pthread_mutex_unlock(&g.ring_lock);
    LOGI("FIFO bridge released");
}

JNIEXPORT jboolean JNICALL
Java_com_winland_server_AnlandNative_nativeStartFifoMic(JNIEnv *env, jobject thiz, jstring path)
{
    (void)thiz;
    if (m.running) return JNI_TRUE;
    if (!path) return JNI_FALSE;

    const char *utf = (*env)->GetStringUTFChars(env, path, NULL);
    if (!utf) return JNI_FALSE;
    size_t len = strlen(utf);
    if (len == 0 || len >= sizeof(m.fifo_path)) {
        (*env)->ReleaseStringUTFChars(env, path, utf);
        LOGE("mic: invalid FIFO path");
        return JNI_FALSE;
    }
    strncpy(m.fifo_path, utf, sizeof(m.fifo_path) - 1);
    m.fifo_path[sizeof(m.fifo_path) - 1] = '\0';
    (*env)->ReleaseStringUTFChars(env, path, utf);

    m.stream = NULL;
    m.running = true;
    if (pthread_create(&m.thread, NULL, mic_thread, NULL) != 0) {
        LOGE("mic: could not start the capture thread");
        m.running = false;
        return JNI_FALSE;
    }
    return JNI_TRUE;
}

JNIEXPORT void JNICALL
Java_com_winland_server_AnlandNative_nativeStopFifoMic(JNIEnv *env, jobject thiz)
{
    (void)env;
    (void)thiz;
    if (!m.running) return;
    m.running = false;
    pthread_join(m.thread, NULL);
    LOGI("mic: bridge released");
}
