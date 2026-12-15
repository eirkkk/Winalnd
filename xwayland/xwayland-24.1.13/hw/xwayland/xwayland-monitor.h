/*
 * XWayland C-side monitoring API (Winland).
 *
 * Answers, from inside the server and without any Rust involvement:
 *  - are DRI3 imports happening, per modifier, with reject reasons?
 *  - are presents executing (window frames handed upstream)?
 *  - are flips refused (with PresentFlipReason buckets)?
 *  - how many imported pixmaps are alive right now (leak/UAF gauge)?
 *
 * All functions are cheap atomics-free counters (X server is single
 * threaded here); the summary dump is throttled to every 120 presented
 * frames so logcat stays quiet. Per-event ErrorF lines stay behind
 * XWAYLAND_DRI3_DEBUG (import path only).
 */
#ifndef XWAYLAND_MONITOR_H
#define XWAYLAND_MONITOR_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* DRI3 import outcome (called from xwl_dri3_cpu_pixmap_from_fds). */
void xwl_monitor_on_import(uint64_t modifier, int width, int height,
                           int ok, const char *reason);

/* Imported-pixmap destruction (called from the DestroyPixmap wrapper). */
void xwl_monitor_on_import_destroy(void);

/* Window frame successfully attached upstream (xwl_window_attach_buffer). */
void xwl_monitor_on_frame_presented(void);

/* Flip refused by xwl_present_check_flip wrapper (reason may be UNKNOWN). */
void xwl_monitor_on_flip_refused(int reason);

/* Stride-guard refusal (devKind*h > backing): counted, never crashes. */
void xwl_monitor_on_copy_refused(void);

/* Freeze triage (Phase 1, TEMPORARY): upstream attach / MSC / queue depth.
 * attaches: xwl_window_attach_buffer handed a wl_buffer upstream.
 * msc_bumps: xwl_present_msc_bump ran (frame callback or fallback timer).
 * waitq: present wait_list depth sampled per bump (cur + max). */
void xwl_monitor_on_attach(const void *buffer);
void xwl_monitor_on_msc_bump(void);
void xwl_monitor_on_waitq(unsigned n);
/* Stall tripwire (TEMPORARY): flip/blocked queue depths per bump, plus a
 * counter for diverts into blocked_queue (the path invisible to waitq). */
void xwl_monitor_on_queues(unsigned flipq, unsigned blockedq);
void xwl_monitor_on_blocked_divert(unsigned depth);

/* Speed triage (TEMPORARY, Phase 1): per-frame CPU/wait timings in
 * microseconds (avg/max per 120-frame window, reset at dump):
 * reqwait = PresentPixmap->execute (queue wait),
 * execcopy = copy path (copy+flush+idle),
 * copy2 = xwayland CopyArea sites,
 * framecb = commit->frame-callback reply. */
void xwl_monitor_on_reqwait(uint64_t us);
void xwl_monitor_on_execcopy(uint64_t us);
void xwl_monitor_on_copy2(uint64_t us);
void xwl_monitor_on_framecb(uint64_t us);

/* Emit the one-line summary now (also auto-emitted every 120 frames). */
void xwl_monitor_dump(void);

#ifdef __cplusplus
}
#endif

#endif /* XWAYLAND_MONITOR_H */
