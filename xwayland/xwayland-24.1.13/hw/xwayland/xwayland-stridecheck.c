/*
 * XWayland stride diagnostic + defensive guard (Winland).
 * See xwayland-stridecheck.h for the design note.
 */

#include <xwayland-config.h>

#include <dlfcn.h>
#include <stdlib.h>

#include "os.h"

#include "picturestr.h"
#include "windowstr.h"

#include "xwayland-stridecheck.h"
#include "xwayland-pixmap.h"
#include "xwayland-shm.h"
#include "xwayland-dri3-cpu.h"
#include "xwayland-lorie-buffer.h"
#include "xwayland-monitor.h"

static ModifyPixmapHeaderProcPtr xwl_stride_saved_mph;
static CompositeProcPtr xwl_stride_saved_composite;
static Bool xwl_stride_installed;

/* Cached env gates (X server is single threaded here). */
static int xwl_stride_fix_cached = -1;
static int xwl_stride_dbg_cached = -1;

static Bool
xwl_stride_fix_enabled(void)
{
    if (xwl_stride_fix_cached < 0) {
        const char *e = getenv("XWAYLAND_ALIGN_STRIDE");
        xwl_stride_fix_cached = (e && e[0] == '1');
    }
    return xwl_stride_fix_cached;
}

static Bool
xwl_stride_dbg_enabled(void)
{
    if (xwl_stride_dbg_cached < 0)
        xwl_stride_dbg_cached = getenv("XWAYLAND_DRI3_DEBUG") != NULL;
    return xwl_stride_dbg_cached;
}

/* Rate limiter: first violation per pixmap pointer is logged, later ones
 * only bump the totals (log must survive at frame rate). */
#define XWL_STRIDE_RING 16
static void *xwl_stride_seen[XWL_STRIDE_RING];
static int xwl_stride_seen_pos;
static unsigned long long xwl_stride_refused_total;

static Bool
xwl_stride_seen_before(void *p)
{
    int i;
    for (i = 0; i < XWL_STRIDE_RING; i++) {
        if (xwl_stride_seen[i] == p)
            return TRUE;
    }
    xwl_stride_seen[xwl_stride_seen_pos] = p;
    xwl_stride_seen_pos = (xwl_stride_seen_pos + 1) % XWL_STRIDE_RING;
    return FALSE;
}

size_t
xwl_stridecheck_backing(PixmapPtr pixmap)
{
    XwlLorieBuffer *buf;
    size_t sz;

    if (!pixmap || !xwl_stride_installed)
        return 0;
    if (xwl_pixmap_get(pixmap)) {
        sz = xwl_shm_backing_size(pixmap);
        if (sz)
            return sz;
    }
    buf = xwl_dri3_cpu_pixmap_buf(pixmap);
    if (buf)
        return XwlLorieBuffer_size(buf);
    return 0;
}

static Bool
xwl_stride_tracked(PixmapPtr pixmap)
{
    if (!pixmap)
        return FALSE;
    return xwl_pixmap_get(pixmap) != NULL ||
        xwl_dri3_cpu_pixmap_buf(pixmap) != NULL;
}

static Bool
xwl_stride_mph(PixmapPtr pixmap, int width, int height, int depth,
               int bpp, int devKind, void *pPixData)
{
    int old_kind, old_w, old_h;
    void *old_ptr;
    Bool tracked, ok;

    if (!pixmap)
        return (*xwl_stride_saved_mph)(pixmap, width, height, depth,
                                       bpp, devKind, pPixData);
    old_kind = pixmap->devKind;
    old_w = pixmap->drawable.width;
    old_h = pixmap->drawable.height;
    old_ptr = pixmap->devPrivate.ptr;
    tracked = xwl_stride_tracked(pixmap);

    ok = (*xwl_stride_saved_mph)(pixmap, width, height, depth,
                                 bpp, devKind, pPixData);
    if (tracked && ok) {
        Dl_info di;
        void *ret = __builtin_return_address(0);
        unsigned long rel = 0;
        size_t backing, need;

        if (dladdr(ret, &di) && di.dli_fbase)
            rel = (unsigned long)((char *)ret - (char *)di.dli_fbase);
        ErrorF("xwl-stride: MPH pixmap=%p id=%lu %dx%d d=%d kind %d->%d "
               "ptr %p->%p caller=%p rel=0x%lx\n",
               (void *)pixmap, (unsigned long)pixmap->drawable.id,
               width, height, depth, old_kind, pixmap->devKind,
               old_ptr, pixmap->devPrivate.ptr, ret, rel);

        /* Invariant: what pixman will read (devKind*h) must fit the
         * backing store. This single check covers every copy path,
         * including present_copy_region which bypasses xwayland. */
        backing = xwl_stridecheck_backing(pixmap);
        need = (size_t)pixmap->devKind *
            (size_t)pixmap->drawable.height;
        if (backing && need > backing) {
            Bool first = !xwl_stride_seen_before(pixmap);
            xwl_stride_refused_total++;
            xwl_monitor_on_copy_refused();
            if (first) {
                ErrorF("xwl-stride: VIOLATION pixmap=%p need=%zu backing=%zu "
                       "fix=%d total=%llu\n",
                       (void *)pixmap, need, backing,
                       xwl_stride_fix_enabled(),
                       xwl_stride_refused_total);
            }
            if (xwl_stride_fix_enabled()) {
                /* shm realloc is deliberately deferred (unproven which
                 * side is wrong); refuse the bad mutation instead:
                 * restore the old header so no copy can walk OOB. */
                (*xwl_stride_saved_mph)(pixmap, old_w, old_h, depth,
                                        bpp, old_kind, old_ptr);
                ErrorF("xwl-stride: REFUSED-MPH pixmap=%p restored kind=%d\n",
                       (void *)pixmap, old_kind);
                return FALSE;
            }
        }
    }
    return ok;
}

Bool
xwl_stridecheck_copy_ok(PixmapPtr src, PixmapPtr dst,
                        int x, int y, int w, int h, const char *site)
{
    PixmapPtr sides[2] = { src, dst };
    const char *names[2] = { "src", "dst" };
    int i;

    (void)x;
    (void)w;
    if (!xwl_stride_installed)
        return TRUE;
    for (i = 0; i < 2; i++) {
        PixmapPtr p = sides[i];
        size_t backing, need_full, need_box;
        if (!p)
            return FALSE;
        backing = xwl_stridecheck_backing(p);
        if (!backing)
            continue; /* unknown backing: allow, MPH invariant still guards */
        need_full = (size_t)p->devKind * (size_t)p->drawable.height;
        need_box = (size_t)p->devKind * (size_t)(y + h);
        if (need_full > backing || need_box > backing) {
            Bool first = !xwl_stride_seen_before(p);
            xwl_stride_refused_total++;
            xwl_monitor_on_copy_refused();
            if (first) {
                ErrorF("xwl-stride: REFUSE %s=%p site=%s need_full=%zu "
                       "need_box=%zu backing=%zu (kind=%d h=%d y=%d boxh=%d) "
                       "total=%llu\n",
                       names[i], (void *)p, site ? site : "?",
                       need_full, need_box, backing,
                       p->devKind, p->drawable.height, y, h,
                       xwl_stride_refused_total);
            }
            return FALSE;
        }
    }
    if (xwl_stride_dbg_enabled()) {
        ErrorF("xwl-stride: COPY site=%s src=%p %dx%d kind=%d ptr=%p "
               "backing=%zu dst=%p %dx%d kind=%d ptr=%p backing=%zu "
               "box=%dx%d@%d,%d\n",
               site ? site : "?",
               (void *)src, src->drawable.width, src->drawable.height,
               src->devKind, src->devPrivate.ptr,
               xwl_stridecheck_backing(src),
               (void *)dst, dst->drawable.width, dst->drawable.height,
               dst->devKind, dst->devPrivate.ptr,
               xwl_stridecheck_backing(dst),
               w, h, x, y);
    }
    return TRUE;
}

/* Picture -> backing pixmap (window drawables resolve via the screen's
 * own GetWindowPixmap proc). NULL when not drawable-backed (gradients). */
static PixmapPtr
xwl_stride_draw_pixmap(DrawablePtr d)
{
    if (!d)
        return NULL;
    if (d->type == DRAWABLE_PIXMAP)
        return (PixmapPtr) d;
    if (d->type == DRAWABLE_WINDOW)
        return (*d->pScreen->GetWindowPixmap) ((WindowPtr) d);
    return NULL;
}

static void
xwl_stride_check_side(PixmapPtr p, const char *tag)
{
    size_t backing, need;
    if (!p || !xwl_stride_tracked(p))
        return;
    backing = xwl_stridecheck_backing(p);
    if (!backing)
        return;
    need = (size_t) p->devKind * (size_t) p->drawable.height;
    if (need > backing) {
        Bool first = !xwl_stride_seen_before(p);
        xwl_stride_refused_total++;
        xwl_monitor_on_copy_refused();
        if (first) {
            ErrorF("xwl-stride: VIOLATION-COMP %s=%p need=%zu backing=%zu "
                   "(kind=%d h=%d) total=%llu\n",
                   tag, (void *)p, need, backing,
                   p->devKind, p->drawable.height,
                   xwl_stride_refused_total);
        }
    }
}

/* Render path wrapper (screen->Composite is void: log + count only,
 * never refuse). Catches the OVER/bilinear-class crashes that never
 * pass through any CopyArea site. */
static void
xwl_stride_composite(CARD8 op,
                     PicturePtr pSrc,
                     PicturePtr pMask,
                     PicturePtr pDst,
                     INT16 xSrc,
                     INT16 ySrc,
                     INT16 xMask,
                     INT16 yMask,
                     INT16 xDst, INT16 yDst, CARD16 width, CARD16 height)
{
    PixmapPtr sp = (pSrc && pSrc->pDrawable) ?
        xwl_stride_draw_pixmap(pSrc->pDrawable) : NULL;
    PixmapPtr dp = (pDst && pDst->pDrawable) ?
        xwl_stride_draw_pixmap(pDst->pDrawable) : NULL;
    Bool st = sp && xwl_stride_tracked(sp);
    Bool dt = dp && xwl_stride_tracked(dp);

    (void) xMask;
    (void) yMask;
    if ((st || dt) && xwl_stride_dbg_enabled()) {
        ErrorF("xwl-stride: COMP op=%d srcFmt=0x%x/%d srcPix=%p kind=%d "
               "ptr=%p backing=%zu maskFmt=%s dstFmt=0x%x/%d dstPix=%p "
               "kind=%d ptr=%p backing=%zu %dx%d src@%d,%d dst@%d,%d\n",
               op,
               pSrc && pSrc->pFormat ? pSrc->pFormat->format : 0,
               pSrc && pSrc->pFormat ? pSrc->pFormat->depth : -1,
               (void *)sp, sp ? sp->devKind : -1,
               sp ? sp->devPrivate.ptr : NULL,
               sp ? xwl_stridecheck_backing(sp) : 0,
               (pMask && pMask->pFormat) ? "pict" : "-",
               pDst && pDst->pFormat ? pDst->pFormat->format : 0,
               pDst && pDst->pFormat ? pDst->pFormat->depth : -1,
               (void *)dp, dp ? dp->devKind : -1,
               dp ? dp->devPrivate.ptr : NULL,
               dp ? xwl_stridecheck_backing(dp) : 0,
               width, height, xSrc, ySrc, xDst, yDst);
    }
    if (st || dt) {
        /* Transforms read outside the nominal box: check the full
         * pixmap invariant, not just the box. */
        xwl_stride_check_side(sp, "src");
        xwl_stride_check_side(dp, "dst");
    }
    (*xwl_stride_saved_composite)(op, pSrc, pMask, pDst,
                                  xSrc, ySrc, xMask, yMask,
                                  xDst, yDst, width, height);
}

Bool
xwl_stridecheck_init(ScreenPtr screen)
{
    if (xwl_stride_installed)
        return TRUE;
    xwl_stride_saved_mph = screen->ModifyPixmapHeader;
    screen->ModifyPixmapHeader = xwl_stride_mph;
    /* Render/Composite path (the OVER/bilinear crash was NOT a CopyArea):
     * chain the PictureScreen proc the same way. fb/present untouched. */
    {
        PictureScreenPtr ps = GetPictureScreenIfSet(screen);
        if (ps && ps->Composite) {
            xwl_stride_saved_composite = ps->Composite;
            ps->Composite = xwl_stride_composite;
        }
    }
    xwl_stride_installed = TRUE;
    return TRUE;
}
