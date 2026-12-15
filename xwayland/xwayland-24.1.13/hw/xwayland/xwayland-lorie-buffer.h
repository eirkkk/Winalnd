/*
 * LorieBuffer core ported from Termux:X11 (lorie/buffer.{c,h}) into XWayland.
 *
 * Provenance: refs/termux-x11/lorie/src/main/cpp/lorie/buffer.{c,h}.
 * Adapted for the XWayland DDX (no EXA driver, no GL context, no renderer
 * process): GL attach/bind helpers and the GPU-copy pending counters are
 * intentionally NOT ported (GPU offload stays frozen). What IS ported is the
 * full DRI3 import surface: raw mmap-able fds (INVALID/LINEAR/1274) and
 * client-allocated AHardwareBuffer handles over a Unix socket (1255/1256).
 *
 * Freeze boundary: this layer only WRAPS client-provided buffers. It never
 * allocates AHardwareBuffers for clients and never offloads copies to the
 * GPU. AHB-backed imports are CPU-locked (AHardwareBuffer_lock) for the
 * pixmap lifetime so the stock fb/Present CPU path keeps working.
 */

#pragma once
#include <fcntl.h>
#include <stddef.h>
#include <linux/ashmem.h>
#include <android/hardware_buffer.h>

#ifdef __cplusplus
extern "C" {
#endif

#ifndef AHARDWAREBUFFER_FORMAT_B8G8R8A8_UNORM
#define AHARDWAREBUFFER_FORMAT_B8G8R8A8_UNORM 5 // HAL_PIXEL_FORMAT_BGRA_8888
#endif

enum {
    XWL_LORIEBUFFER_UNKNOWN,
    XWL_LORIEBUFFER_REGULAR,
    XWL_LORIEBUFFER_FD,
    XWL_LORIEBUFFER_AHARDWAREBUFFER,
};

typedef struct {
    int32_t width, height, stride;
    uint8_t format, type;
    uint64_t id;
    AHardwareBuffer* _Nullable buffer;
    void* _Nullable data;
} XwlLorieBuffer_Desc;

typedef struct XwlLorieBuffer XwlLorieBuffer;

/* Anonymous shared-memory region (ASharedMemory/memfd/ashmem fallback). */
int XwlLorieBuffer_createRegion(char const* _Nonnull name, size_t size);

/* Wrap a client-provided mmap-able fd (dups it). */
XwlLorieBuffer* _Nullable XwlLorieBuffer_wrapFileDescriptor(int32_t width,
                                                            int32_t stride,
                                                            int32_t height,
                                                            int8_t format,
                                                            int fd,
                                                            off_t offset);

/* Wrap a client-provided AHardwareBuffer (takes ownership). */
XwlLorieBuffer* _Nullable XwlLorieBuffer_wrapAHardwareBuffer(AHardwareBuffer* _Nullable buffer);

void __XwlLorieBuffer_free(XwlLorieBuffer* _Nullable buffer);

static inline void XwlLorieBuffer_acquire(XwlLorieBuffer* _Nullable buffer) {
    if (!buffer)
        return;

    __sync_fetch_and_add((int*) buffer, 1); // refcount is the first object in the struct
}

static inline void XwlLorieBuffer_release(XwlLorieBuffer* _Nullable buffer) {
    if (buffer && __sync_fetch_and_sub((int16_t*) buffer, 1) == 1) // refcount is the first object in the struct
        __XwlLorieBuffer_free(buffer);
}

const XwlLorieBuffer_Desc* _Nonnull XwlLorieBuffer_description(XwlLorieBuffer* _Nullable buffer);

/* Dup'd fd of an FD-backed buffer (-1 otherwise); does not transfer ownership. */
int XwlLorieBuffer_fd(XwlLorieBuffer* _Nullable buffer);

/* Mapped length of an FD-backed buffer (0 otherwise). */
size_t XwlLorieBuffer_size(XwlLorieBuffer* _Nullable buffer);

/* CPU access: mmap pointer for FD, AHardwareBuffer_lock for AHB. */
int XwlLorieBuffer_lock(XwlLorieBuffer* _Nullable buffer, void* _Nullable * _Nonnull out);
int XwlLorieBuffer_unlock(XwlLorieBuffer* _Nullable buffer);

/* Raw AHB handle transfer over a client-provided Unix socket (1255/1256). */
int XwlLorieBuffer_recvAHardwareBufferHandleFromUnixSocket(int socketFd,
                                                           AHardwareBuffer* _Nullable * _Nonnull outBuffer);
void XwlLorieBuffer_describeAHardwareBuffer(AHardwareBuffer* _Nonnull buffer,
                                            AHardwareBuffer_Desc* _Nonnull outDesc);

int Xwl_ancil_send_fd(int sock, int fd);
int Xwl_ancil_recv_fd(int sock);

#ifdef __cplusplus
}
#endif
