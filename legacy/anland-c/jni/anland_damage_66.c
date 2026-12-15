/*
 * Anland damage hint for KWin 6.6.6 (Ubuntu 26.04 guest).
 *
 * Portal's anland-damage.so interposes KWin 6.3.6 symbols, but 6.6.6 changed
 * RenderLoop::scheduleRepaint() from (Item*, RenderLayer*, OutputLayer*) to
 * (Item*, OutputLayer*) and dropped OutputLayer::addRepaint(QRegion). Without
 * a matching shim the preload simply never fires and presentation falls back
 * to the host's slow input/heartbeat pacing, which makes X11 window drags
 * crawl and feel stuck.
 *
 * This file declares only the handful of libc entry points it uses so it can
 * be compiled with --nostdlib against no sysroot at all. Undefined symbols
 * resolve from KWin's own glibc at load time.
 */
#include <stddef.h>
#include <stdint.h>

#define RTLD_NEXT ((void *) -1L)
extern void *dlsym(void *handle, const char *symbol);
extern char *getenv(const char *name);
extern int socket(int domain, int type, int protocol);
extern int connect(int fd, const void *addr, unsigned int len);
extern long send(int fd, const void *buf, size_t len, int flags);
extern int close(int fd);
extern int clock_gettime(int clk, void *tp);
extern void *memset(void *s, int c, size_t n);
extern size_t strlen(const char *s);
extern void *memcpy(void *dst, const void *src, size_t n);

#define AF_UNIX 1
#define SOCK_DGRAM 2
#define SOCK_NONBLOCK 04000
#define SOCK_CLOEXEC 02000000
#define MSG_DONTWAIT 0x40
#define MSG_NOSIGNAL 0x4000
#define CLOCK_MONOTONIC 1

struct timespec { long tv_sec; long tv_nsec; };
struct sockaddr_un { unsigned short sun_family; char sun_path[108]; };

/* KWin 6.6.6: RenderLoop::scheduleRepaint(Item*, OutputLayer*) */
#define SCHEDULE_REPAINT_SYMBOL \
    "_ZN4KWin10RenderLoop15scheduleRepaintEPNS_4ItemEPNS_11OutputLayerE"

typedef void (*schedule_repaint_fn)(void *self, void *item, void *output_layer);

static schedule_repaint_fn real_schedule_repaint;
static int hint_fd = -1;
static long long last_connect_ns = -1000000000LL;

static long long now_ns(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000000000LL + ts.tv_nsec;
}

static void hint_connect(long long now)
{
    if (now - last_connect_ns < 1000000000LL) return;
    last_connect_ns = now;
    const char *path = getenv("ANLAND_DAMAGE_SOCKET");
    if (!path || !*path) path = "/tmp/anland/damage.sock";
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    size_t len = strlen(path);
    if (len >= sizeof(addr.sun_path)) return;
    memcpy(addr.sun_path, path, len);
    int fd = socket(AF_UNIX, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return;
    if (connect(fd, (const struct sockaddr *) &addr, sizeof(addr)) != 0) {
        close(fd);
        return;
    }
    hint_fd = fd;
}

static void damage_hint(void)
{
    if (hint_fd < 0) {
        hint_connect(now_ns());
        if (hint_fd < 0) return;
    }
    const char byte = 1;
    if (send(hint_fd, &byte, 1, MSG_DONTWAIT | MSG_NOSIGNAL) < 0) {
        close(hint_fd);
        hint_fd = -1;
    }
}

__attribute__((visibility("default")))
void _ZN4KWin10RenderLoop15scheduleRepaintEPNS_4ItemEPNS_11OutputLayerE(
    void *self, void *item, void *output_layer)
{
    /* The Anland backend's own all-null scheduleRepaint() is not forwarded:
     * that would turn every presented frame into a request for the next one. */
    if (item || output_layer) damage_hint();

    if (!real_schedule_repaint) {
        real_schedule_repaint = (schedule_repaint_fn) dlsym(RTLD_NEXT, SCHEDULE_REPAINT_SYMBOL);
        if (!real_schedule_repaint) return;
    }
    real_schedule_repaint(self, item, output_layer);
}
