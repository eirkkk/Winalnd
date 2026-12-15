/*
 * XWayland stride diagnostic + defensive guard (Winland).
 *
 * Root-cause triage for the production Present-path SIGSEGV (pixman NEON
 * SRC composite reading past the end of an xwayland-shared backing store):
 * symbolization put the fault in pixman_composite_src_8888_8888_asm_neon
 * (src read), while the shm backing pixmap was allocated with
 * stride=PixmapBytePad (3456) and read with devKind=3584.
 *
 * This file answers "who changed devKind?" by chaining
 * screen->ModifyPixmapHeader (same technique as the DestroyPixmap chain in
 * xwl_dri3_cpu_init) and logging every mutation of a tracked pixmap
 * (xwl-shm or DRI3-import) with old->new devKind/ptr plus the caller
 * (absolute + fbase-relative, ready for addr2line).
 *
 * Enforcement (covers ALL copy paths, including present_copy_region which
 * bypasses the xwayland CopyArea call sites and funnels straight into
 * fbCopyArea -> pixman_blt):
 *  - invariant devKind*h <= backing size checked after every mutation;
 *  - violation is always logged; with XWAYLAND_ALIGN_STRIDE=1 the bad
 *    mutation is refused (old header restored, FALSE returned).
 *  - xwl_stridecheck_copy_ok() is a second cheap guard at the two
 *    xwayland CopyArea sites (surface validate + window buffers).
 *
 * Confined to xwayland files. fb/ and present/ are NOT touched.
 */
#ifndef XWAYLAND_STRIDECHECK_H
#define XWAYLAND_STRIDECHECK_H

#include <xwayland-config.h>

#include "scrnintstr.h"
#include "pixmapstr.h"

/* Install the ModifyPixmapHeader wrapper. Call once from xwl_dri3_cpu_init
 * (non-glamor only, same place as the DestroyPixmap chain). */
Bool xwl_stridecheck_init(ScreenPtr screen);

/* Known backing-store size of a tracked pixmap (shm memfd or DRI3 import
 * mmap), 0 when unknown/untracked (guard treats 0 as "allow"). */
size_t xwl_stridecheck_backing(PixmapPtr pixmap);

/* Pre-copy guard for the xwayland CopyArea sites. Logs the COPY line
 * (behind XWAYLAND_DRI3_DEBUG) and REFUSEs (always, rate-limited) when
 * devKind*h exceeds the known backing of either side. */
Bool xwl_stridecheck_copy_ok(PixmapPtr src, PixmapPtr dst,
                             int x, int y, int w, int h, const char *site);

#endif /* XWAYLAND_STRIDECHECK_H */
