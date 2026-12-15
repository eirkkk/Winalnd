/*
 * LorieBuffer core ported from Termux:X11 (lorie/buffer.c) into XWayland.
 * See xwayland-lorie-buffer.h for provenance and the freeze boundary.
 *
 * Adaptations vs upstream: no EGL/GLES (no GL context in non-glamor
 * XWayland), no xorg_list bookkeeping, no GPU-copy counters, plain
 * (non-hidden) visibility.
 */

#include <string.h>
#include <stdlib.h>
#include <pixman.h>
#include <stdbool.h>
#include <linux/memfd.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>
#include <errno.h>
#include <android/sharedmem.h>
#include "xwayland-lorie-buffer.h"

struct XwlLorieBuffer {
    int16_t refcount;
    XwlLorieBuffer_Desc desc;

    int8_t locked;
    void* lockedData;

    /* fd + mapping of a shared-memory fragment (FD-backed buffer). */
    int fd;
    size_t size;
    off_t offset;
};

/* Mapped length of an FD-backed buffer (0 when not FD-backed).
 * Used by the stride guard (xwayland-stridecheck.c). */
size_t
XwlLorieBuffer_size(XwlLorieBuffer* buffer)
{
    if (!buffer || buffer->desc.type != XWL_LORIEBUFFER_FD)
        return 0;
    return buffer->size;
}

__attribute__((unused))
static int xwl_memfd_create(const char *name, unsigned int flags) {
#ifndef __NR_memfd_create
#if defined __i386__
#define __NR_memfd_create 356
#elif defined __x86_64__
#define __NR_memfd_create 319
#elif defined __arm__
#define __NR_memfd_create 385
#elif defined __aarch64__
#define __NR_memfd_create 279
#endif
#endif

#ifdef __NR_memfd_create
    return syscall(__NR_memfd_create, name, flags);
#else
    errno = ENOSYS;
    return -1;
#endif
}

static inline size_t xwl_align_to_page(size_t size) {
    size_t page_size = sysconf(_SC_PAGE_SIZE);
    return (size + page_size - 1) & ~(page_size - 1);
}

int XwlLorieBuffer_createRegion(char const* name, size_t size) {
    int fd = -1;
    if (__builtin_available(android 26, *))
        fd = ASharedMemory_create(name, size);
    if (fd >= 0)
        return fd;

    fd = xwl_memfd_create(name, MFD_CLOEXEC | MFD_ALLOW_SEALING);
    if (fd >= 0) {
        ftruncate(fd, (off_t) size);
        return fd;
    }

    fd = open("/dev/ashmem", O_RDWR);
    if (fd < 0)
        return fd;

    char name_buffer[ASHMEM_NAME_LEN] = {0};
    strncpy(name_buffer, name, sizeof(name_buffer));
    name_buffer[sizeof(name_buffer) - 1] = 0;

    int ret = ioctl(fd, ASHMEM_SET_NAME, name_buffer);
    if (ret < 0)
        goto error;

    ret = ioctl(fd, ASHMEM_SET_SIZE, size);
    if (ret < 0)
        goto error;

    return fd;
error:
    close(fd);
    return ret;
}

static XwlLorieBuffer* xwl_allocate(int32_t width, int32_t stride,
                                    int32_t height, int8_t format, int8_t type,
                                    AHardwareBuffer *buf, int fd, size_t size,
                                    off_t offset, bool takeFd) {
    AHardwareBuffer_Desc desc = {0};
    static uint64_t id = 0;
    bool acceptable = (format == AHARDWAREBUFFER_FORMAT_B8G8R8A8_UNORM ||
                       format == AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM) &&
                      width > 0 && height > 0;
    XwlLorieBuffer b = { .desc = { .width = width, .stride = stride,
                                   .height = height, .format = format,
                                   .type = type, .buffer = buf, .id = id++ },
                         .fd = takeFd ? fd : dup(fd),
                         .size = size, .offset = offset };

    if (type != XWL_LORIEBUFFER_AHARDWAREBUFFER && !acceptable)
        return NULL;

    __sync_fetch_and_add(&b.refcount, 1);

    switch (type) {
        case XWL_LORIEBUFFER_REGULAR:
            b.desc.data = calloc(1, stride * height * sizeof(uint32_t));
            if (!b.desc.data)
                return NULL;
            break;
        case XWL_LORIEBUFFER_FD:
            if (b.fd < 0)
                return NULL;

            b.desc.data = mmap(NULL, b.size, PROT_READ | PROT_WRITE,
                               MAP_SHARED, b.fd, b.offset);
            if (b.desc.data == NULL || b.desc.data == MAP_FAILED) {
                close(b.fd);
                return NULL;
            }
            break;
        case XWL_LORIEBUFFER_AHARDWAREBUFFER: {
            if (!b.desc.buffer)
                return NULL;

            if (__builtin_available(android 26, *))
                AHardwareBuffer_describe(b.desc.buffer, &desc);
            b.desc.width = (int32_t) desc.width;
            b.desc.height = (int32_t) desc.height;
            b.desc.stride = (int32_t) desc.stride;
            b.desc.format = desc.format;
            break;
        }
        default:
            return NULL;
    }

    XwlLorieBuffer* buffer = calloc(1, sizeof(*buffer));
    if (!buffer) {
        switch (type) {
            case XWL_LORIEBUFFER_REGULAR:
                free(b.desc.data);
                break;
            case XWL_LORIEBUFFER_FD:
                munmap(b.desc.data, b.size);
                close(b.fd);
                break;
            case XWL_LORIEBUFFER_AHARDWAREBUFFER:
                if (__builtin_available(android 26, *))
                    AHardwareBuffer_release(b.desc.buffer);
                break;
            default:
                break;
        }

        return NULL;
    }

    *buffer = b;
    return buffer;
}

XwlLorieBuffer* XwlLorieBuffer_wrapFileDescriptor(int32_t width,
                                                  int32_t stride,
                                                  int32_t height,
                                                  int8_t format,
                                                  int fd, off_t offset) {
    return xwl_allocate(width, stride, height, format, XWL_LORIEBUFFER_FD,
                        NULL, fd, stride * height * sizeof(uint32_t),
                        offset, false);
}

XwlLorieBuffer* XwlLorieBuffer_wrapAHardwareBuffer(AHardwareBuffer* buffer) {
    return xwl_allocate(0, 0, 0, 0, XWL_LORIEBUFFER_AHARDWAREBUFFER,
                        buffer, -1, 0, 0, false);
}

void __XwlLorieBuffer_free(XwlLorieBuffer* buffer) {
    if (!buffer)
        return;

    switch (buffer->desc.type) {
        case XWL_LORIEBUFFER_REGULAR:
            free(buffer->desc.data);
            break;
        case XWL_LORIEBUFFER_FD:
            munmap(buffer->desc.data, buffer->size);
            close(buffer->fd);
            break;
        case XWL_LORIEBUFFER_AHARDWAREBUFFER:
            if (__builtin_available(android 26, *))
                AHardwareBuffer_release(buffer->desc.buffer);
            break;
        default:
            break;
    }

    free(buffer);
}

const XwlLorieBuffer_Desc* XwlLorieBuffer_description(XwlLorieBuffer* buffer) {
    static const XwlLorieBuffer_Desc none = {0};
    return buffer ? &buffer->desc : &none;
}

int XwlLorieBuffer_fd(XwlLorieBuffer* buffer) {
    if (!buffer || buffer->desc.type != XWL_LORIEBUFFER_FD)
        return -1;
    return buffer->fd;
}

int XwlLorieBuffer_lock(XwlLorieBuffer* buffer, void** out) {
    int ret = 0;
    if (!buffer)
        return ENODEV;

    if (buffer->locked) {
        if (out)
            *out = buffer->lockedData;
        return EEXIST;
    }

    if (buffer->desc.type == XWL_LORIEBUFFER_REGULAR ||
        buffer->desc.type == XWL_LORIEBUFFER_FD)
        buffer->lockedData = buffer->desc.data;
    else if (buffer->desc.type == XWL_LORIEBUFFER_AHARDWAREBUFFER) {
        if (__builtin_available(android 26, *))
            ret = AHardwareBuffer_lock(buffer->desc.buffer,
                                       AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN |
                                       AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN,
                                       -1, NULL, &buffer->lockedData);
    }

    if (out)
        *out = buffer->lockedData;

    buffer->locked = 1;

    return ret;
}

int XwlLorieBuffer_unlock(XwlLorieBuffer* buffer) {
    int ret = 0;
    if (!buffer)
        return ENODEV;

    if (!buffer->locked)
        return ENOENT;

    if (buffer->desc.type == XWL_LORIEBUFFER_AHARDWAREBUFFER) {
        if (__builtin_available(android 26, *))
            ret = AHardwareBuffer_unlock(buffer->desc.buffer, NULL);
    }

    buffer->lockedData = NULL;
    buffer->locked = 0;

    return ret;
}

int XwlLorieBuffer_recvAHardwareBufferHandleFromUnixSocket(int socketFd,
                                                           AHardwareBuffer** outBuffer) {
    if (__builtin_available(android 26, *))
        return AHardwareBuffer_recvHandleFromUnixSocket(socketFd, outBuffer);
    return -ENOSYS;
}

void XwlLorieBuffer_describeAHardwareBuffer(AHardwareBuffer* buffer,
                                            AHardwareBuffer_Desc* outDesc) {
    if (__builtin_available(android 26, *))
        AHardwareBuffer_describe(buffer, outDesc);
}

int Xwl_ancil_send_fd(int sock, int fd) {
    char nothing = '!';
    struct iovec nothing_ptr = { .iov_base = &nothing, .iov_len = 1 };

    struct {
        struct cmsghdr align;
        int fd[1];
    } ancillary_data_buffer;

    struct msghdr message_header = {
            .msg_name = NULL,
            .msg_namelen = 0,
            .msg_iov = &nothing_ptr,
            .msg_iovlen = 1,
            .msg_flags = 0,
            .msg_control = &ancillary_data_buffer,
            .msg_controllen = sizeof(struct cmsghdr) + sizeof(int)
    };

    struct cmsghdr* cmsg = CMSG_FIRSTHDR(&message_header);
    cmsg->cmsg_len = message_header.msg_controllen;
    cmsg->cmsg_level = SOL_SOCKET;
    cmsg->cmsg_type = SCM_RIGHTS;
    ((int*) CMSG_DATA(cmsg))[0] = fd;

    return sendmsg(sock, &message_header, 0) >= 0 ? 0 : -1;
}

int Xwl_ancil_recv_fd(int sock) {
    char nothing = '!';
    struct iovec nothing_ptr = { .iov_base = &nothing, .iov_len = 1 };

    struct {
        struct cmsghdr align;
        int fd[1];
    } ancillary_data_buffer;

    struct msghdr message_header = {
            .msg_name = NULL,
            .msg_namelen = 0,
            .msg_iov = &nothing_ptr,
            .msg_iovlen = 1,
            .msg_flags = 0,
            .msg_control = &ancillary_data_buffer,
            .msg_controllen = sizeof(struct cmsghdr) + sizeof(int)
    };

    struct cmsghdr* cmsg = CMSG_FIRSTHDR(&message_header);
    cmsg->cmsg_len = message_header.msg_controllen;
    cmsg->cmsg_level = SOL_SOCKET;
    cmsg->cmsg_type = SCM_RIGHTS;
    ((int*) CMSG_DATA(cmsg))[0] = -1;

    if (recvmsg(sock, &message_header, 0) < 0)
        return -1;

    return ((int*) CMSG_DATA(cmsg))[0];
}
