/*
 * CPU DRI3 backend for non-glamor XWayland, importing Termux:X11's buffer
 * channels (lorie): raw mmap-able fds (INVALID/LINEAR/1274) and
 * client-allocated AHardwareBuffers over a Unix socket (1255/1256).
 *
 * Upstream XWayland only offers DRI3 through glamor+GBM; with glamor off
 * there is no pixmap_from_fds at all and DRI3 clients fall back to SHM.
 * This backend gives them a direct-import path with the same CPU-memory
 * class (mmap + fb pixmap + stock Present CopyArea), so patched-Mesa
 * clients (Turnip/1274, AHB-socket/1255) keep working against XWayland.
 *
 * Freeze boundary (same as the buffer layer): import-only. No host-side
 * AHardwareBuffer allocation for clients, no GPU offload. AHB imports are
 * CPU-locked for the pixmap lifetime.
 */

#include <xwayland-config.h>

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#include <drm_fourcc.h>

#include "os.h"
#include "privates.h"
#include "dix.h"
#include "fb.h"
#include "pixmapstr.h"

#include <dri3.h>

#include "xwayland-dri3-cpu.h"
#include "xwayland-lorie-buffer.h"
#include "xwayland-monitor.h"
#include "xwayland-crashdiag.h"
#include "xwayland-stridecheck.h"
#include "xwayland-screen.h"

/* Termux:X11 DRI3 modifier sentinels (lorie InitOutput.c). */
#define XWL_RAW_MMAPPABLE_FD 1274
#define XWL_AHARDWAREBUFFER_SOCKET_FD 1255
#define XWL_AHARDWAREBUFFER_FLIPPED_SOCKET_FD 1256

struct xwl_dri3_cpu_priv {
    XwlLorieBuffer *buf;
};

static DevPrivateKeyRec xwl_dri3_cpu_pixmap_key;
static DestroyPixmapProcPtr xwl_dri3_cpu_saved_destroy;

static Bool xwl_dri3_cpu_debug(void) {
    static int cached = -1;
    if (cached < 0)
        cached = getenv("XWAYLAND_DRI3_DEBUG") != NULL;
    return cached;
}

static Bool
xwl_dri3_cpu_destroy_pixmap(PixmapPtr pixmap) {
    struct xwl_dri3_cpu_priv *priv =
        dixLookupPrivate(&pixmap->devPrivates, &xwl_dri3_cpu_pixmap_key);
    /* dixDestroyPixmap calls us UNCONDITIONALLY (no refcnt check); the
     * backing teardown must happen only on the last reference, mirroring
     * fbDestroyPixmap and xwl_shm_destroy_pixmap (both use refcnt == 1:
     * the caller's own reference is still counted at this point).
     * Tearing down earlier unmaps pixels out from under an in-flight
     * Present vblank (present_vblank_init refs the pixmap): the client
     * retiring a swapchain image then faults the server in pixman_blt
     * at the ex-mapping start. That was the production SIGSEGV. */
    if (priv && pixmap->refcnt == 1) {
        XwlLorieBuffer_unlock(priv->buf);
        XwlLorieBuffer_release(priv->buf);
        free(priv);
        dixSetPrivate(&pixmap->devPrivates, &xwl_dri3_cpu_pixmap_key, NULL);
        xwl_monitor_on_import_destroy();
    }
    return (*xwl_dri3_cpu_saved_destroy)(pixmap);
}

struct XwlLorieBuffer *
xwl_dri3_cpu_pixmap_buf(PixmapPtr pixmap) {
    struct xwl_dri3_cpu_priv *priv =
        dixLookupPrivate(&pixmap->devPrivates, &xwl_dri3_cpu_pixmap_key);
    return priv ? priv->buf : NULL;
}

static PixmapPtr
xwl_dri3_cpu_attach(ScreenPtr screen, XwlLorieBuffer *buf, int width,
                    int height, int depth, int stride_bytes, void *pixels) {
    PixmapPtr pixmap;
    struct xwl_dri3_cpu_priv *priv;

    pixmap = fbCreatePixmap(screen, 0, 0, depth, 0);
    if (!pixmap)
        return NULL;

    if (!(*screen->ModifyPixmapHeader)(pixmap, width, height, depth,
                                       BitsPerPixel(depth), stride_bytes,
                                       pixels)) {
        (*screen->DestroyPixmap)(pixmap);
        return NULL;
    }

    priv = calloc(1, sizeof(*priv));
    if (!priv) {
        (*screen->DestroyPixmap)(pixmap);
        return NULL;
    }
    priv->buf = buf;
    dixSetPrivate(&pixmap->devPrivates, &xwl_dri3_cpu_pixmap_key, priv);
    /* STRIDE DIAGNOSTIC: creation-time geometry (the MPH wrapper cannot
     * log it: the pixmap is untracked until this setPrivate). */
    ErrorF("xwl-stride: DRI3-ATTACH pixmap=%p id=%lu %dx%d d=%d kind=%d "
           "ptr=%p backing=%zu\n",
           (void *)pixmap, (unsigned long)pixmap->drawable.id,
           width, height, depth, pixmap->devKind,
           pixmap->devPrivate.ptr, XwlLorieBuffer_size(buf));
    return pixmap;
}

static PixmapPtr
xwl_dri3_cpu_pixmap_from_fds(ScreenPtr screen, CARD8 num_fds, const int *fds,
                             CARD16 width, CARD16 height,
                             const CARD32 *strides, const CARD32 *offsets,
                             CARD8 depth, CARD8 bpp, CARD64 modifier) {
    XwlLorieBuffer *buf;
    PixmapPtr pixmap;
    void *pixels;
    struct stat st;

    memset(&st, 0, sizeof(st));

    if (num_fds != 1) {
        xwl_monitor_on_import(modifier, width, height, 0, "num_fds");
        return NULL;
    }
    if (modifier != DRM_FORMAT_MOD_INVALID &&
        modifier != DRM_FORMAT_MOD_LINEAR &&
        modifier != XWL_RAW_MMAPPABLE_FD &&
        modifier != XWL_AHARDWAREBUFFER_SOCKET_FD &&
        modifier != XWL_AHARDWAREBUFFER_FLIPPED_SOCKET_FD) {
        xwl_monitor_on_import(modifier, width, height, 0, "modifier");
        return NULL;
    }
    if (depth != 24 && depth != 32) {
        xwl_monitor_on_import(modifier, width, height, 0, "depth");
        return NULL;
    }
    if (width == 0 || height == 0 || strides[0] < (CARD32)(width * 4)) {
        xwl_monitor_on_import(modifier, width, height, 0, "dims-stride");
        return NULL;
    }

    /* Raw mmap-able fd channel (INVALID/LINEAR/1274): dup + shared mmap,
     * exactly lorie's wrapFileDescriptor semantics. */
    if (modifier == DRM_FORMAT_MOD_INVALID ||
        modifier == DRM_FORMAT_MOD_LINEAR ||
        modifier == XWL_RAW_MMAPPABLE_FD) {
        /* Best-effort size check: a lying stride must not SIGBUS us. */
        if (fstat(fds[0], &st) == 0 && st.st_size > 0 &&
            (off_t)(offsets[0] + (off_t)strides[0] * height) > st.st_size) {
            xwl_monitor_on_import(modifier, width, height, 0, "fstat-range");
            return NULL;
        }

        buf = XwlLorieBuffer_wrapFileDescriptor(width, strides[0] / 4,
                                                height,
                                                AHARDWAREBUFFER_FORMAT_B8G8R8A8_UNORM,
                                                fds[0], offsets[0]);
        if (!buf) {
            xwl_monitor_on_import(modifier, width, height, 0, "wrap-fail");
            return NULL;
        }

        if (XwlLorieBuffer_lock(buf, &pixels) != 0 || !pixels) {
            XwlLorieBuffer_release(buf);
            xwl_monitor_on_import(modifier, width, height, 0, "lock-fail");
            return NULL;
        }

        pixmap = xwl_dri3_cpu_attach(screen, buf, width, height, depth,
                                     strides[0], pixels);
        if (!pixmap) {
            XwlLorieBuffer_unlock(buf);
            XwlLorieBuffer_release(buf);
            xwl_monitor_on_import(modifier, width, height, 0, "attach-fail");
            return NULL;
        }

        if (xwl_dri3_cpu_debug())
            ErrorF("xwayland-dri3-cpu: imported raw fd, modifier %llu, %ux%u stride %u "
                   "fd=%d st_size=%lld map_len=%zu off=%u\n",
                   (unsigned long long) modifier, width, height, strides[0],
                   fds[0], (long long) st.st_size,
                   (size_t) strides[0] * height, offsets[0]);
        xwl_monitor_on_import(modifier, width, height, 1, NULL);
        return pixmap;
    }

    /* AHB-socket channel (1255/1256): the fd is a control socket; signal
     * the client and receive its AHardwareBuffer handle, then CPU-lock it
     * for the pixmap lifetime (no GL context here by design). */
    {
        AHardwareBuffer *ahb = NULL;
        AHardwareBuffer_Desc desc = {0};
        struct stat info;
        uint8_t sig = 1;

        if (fstat(fds[0], &info) != 0 || !S_ISSOCK(info.st_mode)) {
            xwl_monitor_on_import(modifier, width, height, 0, "not-socket");
            return NULL;
        }
        if (write(fds[0], &sig, 1) != 1) {
            xwl_monitor_on_import(modifier, width, height, 0, "socket-write");
            return NULL;
        }
        if (XwlLorieBuffer_recvAHardwareBufferHandleFromUnixSocket(fds[0], &ahb) != 0 || !ahb) {
            xwl_monitor_on_import(modifier, width, height, 0, "ahb-recv");
            return NULL;
        }

        XwlLorieBuffer_describeAHardwareBuffer(ahb, &desc);
        if (desc.format != AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM &&
            desc.format != AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM &&
            desc.format != AHARDWAREBUFFER_FORMAT_B8G8R8A8_UNORM) {
            if (__builtin_available(android 26, *))
                AHardwareBuffer_release(ahb);
            xwl_monitor_on_import(modifier, width, height, 0, "ahb-format");
            return NULL;
        }

        buf = XwlLorieBuffer_wrapAHardwareBuffer(ahb);
        if (!buf) {
            if (__builtin_available(android 26, *))
                AHardwareBuffer_release(ahb);
            xwl_monitor_on_import(modifier, width, height, 0, "ahb-wrap");
            return NULL;
        }

        if (XwlLorieBuffer_lock(buf, &pixels) != 0 || !pixels) {
            XwlLorieBuffer_release(buf);
            xwl_monitor_on_import(modifier, width, height, 0, "ahb-lock");
            return NULL;
        }

        {
            const XwlLorieBuffer_Desc *d = XwlLorieBuffer_description(buf);
            pixmap = xwl_dri3_cpu_attach(screen, buf, d->width, d->height,
                                         depth, d->stride * 4, pixels);
        }
        if (!pixmap) {
            XwlLorieBuffer_unlock(buf);
            XwlLorieBuffer_release(buf);
            xwl_monitor_on_import(modifier, width, height, 0, "attach-fail");
            return NULL;
        }

        if (xwl_dri3_cpu_debug())
            ErrorF("xwayland-dri3-cpu: imported AHardwareBuffer, modifier %llu\n",
                   (unsigned long long) modifier);
        xwl_monitor_on_import(modifier, width, height, 1, NULL);
        return pixmap;
    }
}

static int
xwl_dri3_cpu_open(ScreenPtr screen, RRProviderPtr provider, int *fd) {
    /* No render node inside the app sandbox; clients open their own device
     * (Turnip/KGSL, dma_heap) and hand us importable fds. */
    return BadMatch;
}

static int
xwl_dri3_cpu_fds_from_pixmap(ScreenPtr screen, PixmapPtr pixmap, int *fds,
                             uint32_t *strides, uint32_t *offsets,
                             uint64_t *modifier) {
    struct xwl_dri3_cpu_priv *priv =
        dixLookupPrivate(&pixmap->devPrivates, &xwl_dri3_cpu_pixmap_key);
    const XwlLorieBuffer_Desc *d;

    if (!priv)
        return 0;
    d = XwlLorieBuffer_description(priv->buf);
    if (d->type != XWL_LORIEBUFFER_FD)
        return 0;

    fds[0] = dup(XwlLorieBuffer_fd(priv->buf));
    if (fds[0] < 0)
        return 0;
    strides[0] = d->stride * 4;
    offsets[0] = 0;
    *modifier = DRM_FORMAT_MOD_INVALID;
    return 1;
}

static int
xwl_dri3_cpu_get_formats(ScreenPtr screen, CARD32 *num_formats,
                         CARD32 **formats) {
    static CARD32 fmts[] = { DRM_FORMAT_XRGB8888, DRM_FORMAT_ARGB8888 };
    *num_formats = 2;
    *formats = fmts;
    return Success;
}

static int
xwl_dri3_cpu_get_modifiers(ScreenPtr screen, uint32_t format,
                           uint32_t *num_modifiers, uint64_t **modifiers) {
    static uint64_t mods[] = { DRM_FORMAT_MOD_INVALID, DRM_FORMAT_MOD_LINEAR };
    if (format != DRM_FORMAT_XRGB8888 && format != DRM_FORMAT_ARGB8888)
        return BadMatch;
    *num_modifiers = 2;
    *modifiers = mods;
    return Success;
}

static int
xwl_dri3_cpu_get_drawable_modifiers(DrawablePtr draw, uint32_t format,
                                    uint32_t *num_modifiers,
                                    uint64_t **modifiers) {
    return xwl_dri3_cpu_get_modifiers(draw->pScreen, format, num_modifiers,
                                      modifiers);
}

static const dri3_screen_info_rec xwl_dri3_cpu_info = {
    .version = 2,
    .open = xwl_dri3_cpu_open,
    .pixmap_from_fd = NULL,
    .fd_from_pixmap = NULL,
    .open_client = NULL,
    .pixmap_from_fds = xwl_dri3_cpu_pixmap_from_fds,
    .fds_from_pixmap = xwl_dri3_cpu_fds_from_pixmap,
    .get_formats = xwl_dri3_cpu_get_formats,
    .get_modifiers = xwl_dri3_cpu_get_modifiers,
    .get_drawable_modifiers = xwl_dri3_cpu_get_drawable_modifiers,
    .import_syncobj = NULL,
};

Bool
xwl_dri3_cpu_init(ScreenPtr screen) {
    /* TEMPORARY DIAGNOSTIC (patch 09): install the in-house crash tracer
     * (backtrace + maps to stderr) before anything else can fault. The
     * tracer re-raises with default disposition, so debuggerd still gets
     * its tombstone chance. REMOVE once the Present-path SEGV is fixed. */
    xwl_crashdiag_install();

    if (!dixRegisterPrivateKey(&xwl_dri3_cpu_pixmap_key, PRIVATE_PIXMAP, 0))
        return FALSE;

    xwl_dri3_cpu_saved_destroy = screen->DestroyPixmap;
    screen->DestroyPixmap = xwl_dri3_cpu_destroy_pixmap;

    /* STRIDE DIAGNOSTIC (Present SEGV triage): chain ModifyPixmapHeader
     * to log every devKind/ptr mutation of tracked pixmaps and enforce
     * devKind*h <= backing (covers the Present path too, which bypasses
     * the xwayland CopyArea call sites). See xwayland-stridecheck.h. */
    xwl_stridecheck_init(screen);

    if (!dri3_screen_init(screen, &xwl_dri3_cpu_info))
        return FALSE;

    ErrorF("xwayland-dri3-cpu: CPU DRI3 backend active (raw/1274 + AHB-socket/1255-1256 import, Termux:X11 channels)\n");
    return TRUE;
}
