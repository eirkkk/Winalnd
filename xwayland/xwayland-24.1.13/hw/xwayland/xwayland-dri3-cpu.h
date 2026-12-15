#ifndef XWAYLAND_DRI3_CPU_H
#define XWAYLAND_DRI3_CPU_H

#include <xwayland-config.h>

#include "scrnintstr.h"

/* CPU DRI3 backend (Termux:X11 import channels) for non-glamor screens.
 * Registers dri3_screen_info v2 + chains DestroyPixmap for imported-buffer
 * lifetime. Safe to call only when glamor is off (the glamor path owns
 * DRI3 otherwise). */
Bool xwl_dri3_cpu_init(ScreenPtr screen);

/* Imported buffer behind a DRI3-CPU pixmap, NULL when not ours.
 * Used by the stride guard (xwayland-stridecheck.c). */
struct XwlLorieBuffer;
struct XwlLorieBuffer *xwl_dri3_cpu_pixmap_buf(PixmapPtr pixmap);

#endif /* XWAYLAND_DRI3_CPU_H */
