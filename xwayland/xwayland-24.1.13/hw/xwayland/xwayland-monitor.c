/*
 * XWayland C-side monitoring counters (Winland). See xwayland-monitor.h.
 *
 * Modifier buckets mirror the Termux:X11 channel sentinels plus the two
 * standard DRM modifiers; anything else lands in "other".
 */
#include <xwayland-config.h>

#include <stdint.h>
#include <stdio.h>

#include "os.h"
#include "xwayland-monitor.h"

/* Keep in sync with xwl_dri3_cpu_pixmap_from_fds sentinel defines. */
#define MON_RAW_MMAPPABLE_FD 1274
#define MON_AHARDWAREBUFFER_SOCKET_FD 1255
#define MON_AHARDWAREBUFFER_FLIPPED_SOCKET_FD 1256
#define MON_DRM_FORMAT_MOD_INVALID 0ULL
#define MON_DRM_FORMAT_MOD_LINEAR 1ULL

#define MON_DUMP_EVERY_FRAMES 120

static struct {
    uint64_t imports_ok;
    uint64_t imports_1274;
    uint64_t imports_linear_or_invalid;
    uint64_t imports_ahb;
    uint64_t imports_other_mod;
    uint64_t rejects;
    /* Last reject reason (short static string, copied). */
    char last_reject[48];
    uint64_t frames_presented;
    uint64_t flips_refused;
    uint64_t flips_refused_unknown;
    uint64_t live_imported;
    uint64_t imported_destroyed;
    /* Stride-guard refusals (devKind*h > backing): torn frame, no crash. */
    uint64_t copies_refused;
    /* Freeze triage (Phase 1, TEMPORARY): upstream attaches, MSC bumps,
     * present wait-queue depth (current + max). */
    uint64_t attaches;
    uintptr_t last_attach_buf;
    uint64_t msc_bumps;
    uint64_t waitq_cur;
    uint64_t waitq_max;
    uint64_t flipq_cur;
    uint64_t flipq_max;
    uint64_t blocked_cur;
    uint64_t blocked_max;
    uint64_t blocked_diverts;
    /* Speed triage (TEMPORARY): timing sums/counts/maxima per window. */
    uint64_t reqwait_sum, reqwait_max, reqwait_n;
    uint64_t execcopy_sum, execcopy_max, execcopy_n;
    uint64_t copy2_sum, copy2_max, copy2_n;
    uint64_t framecb_sum, framecb_max, framecb_n;
} g_mon;

static const char *
mon_mod_name(uint64_t modifier)
{
    if (modifier == MON_RAW_MMAPPABLE_FD)
        return "1274";
    if (modifier == MON_AHARDWAREBUFFER_SOCKET_FD ||
        modifier == MON_AHARDWAREBUFFER_FLIPPED_SOCKET_FD)
        return "ahb-sock";
    if (modifier == MON_DRM_FORMAT_MOD_INVALID ||
        modifier == MON_DRM_FORMAT_MOD_LINEAR)
        return "lin/inv";
    return "other";
}

void
xwl_monitor_on_import(uint64_t modifier, int width, int height, int ok,
                      const char *reason)
{
    (void) width;
    (void) height;
    if (ok) {
        g_mon.imports_ok++;
        if (modifier == MON_RAW_MMAPPABLE_FD)
            g_mon.imports_1274++;
        else if (modifier == MON_AHARDWAREBUFFER_SOCKET_FD ||
                 modifier == MON_AHARDWAREBUFFER_FLIPPED_SOCKET_FD)
            g_mon.imports_ahb++;
        else if (modifier == MON_DRM_FORMAT_MOD_INVALID ||
                 modifier == MON_DRM_FORMAT_MOD_LINEAR)
            g_mon.imports_linear_or_invalid++;
        else
            g_mon.imports_other_mod++;
        g_mon.live_imported++;
    } else {
        g_mon.rejects++;
        snprintf(g_mon.last_reject, sizeof(g_mon.last_reject), "%s",
                 reason ? reason : "?");
    }
}

void
xwl_monitor_on_import_destroy(void)
{
    g_mon.imported_destroyed++;
    if (g_mon.live_imported > 0)
        g_mon.live_imported--;
}

void
xwl_monitor_on_frame_presented(void)
{
    g_mon.frames_presented++;
    if (g_mon.frames_presented == 1 ||
        g_mon.frames_presented % MON_DUMP_EVERY_FRAMES == 0)
        xwl_monitor_dump();
}

void
xwl_monitor_on_flip_refused(int reason)
{
    g_mon.flips_refused++;
    /* PresentFlipReason: 0 UNKNOWN, 1 BUFFER_FORMAT, 2/3 TEARFREE*. */
    if (reason == 0)
        g_mon.flips_refused_unknown++;
}

void
xwl_monitor_on_copy_refused(void)
{
    g_mon.copies_refused++;
}

void
xwl_monitor_on_attach(const void *buffer)
{
    g_mon.attaches++;
    g_mon.last_attach_buf = (uintptr_t) buffer;
}

void
xwl_monitor_on_msc_bump(void)
{
    g_mon.msc_bumps++;
}

void
xwl_monitor_on_waitq(unsigned n)
{
    g_mon.waitq_cur = n;
    if (n > g_mon.waitq_max)
        g_mon.waitq_max = n;
}

void
xwl_monitor_on_queues(unsigned flipq, unsigned blockedq)
{
    g_mon.flipq_cur = flipq;
    if (flipq > g_mon.flipq_max)
        g_mon.flipq_max = flipq;
    g_mon.blocked_cur = blockedq;
    if (blockedq > g_mon.blocked_max)
        g_mon.blocked_max = blockedq;
}

void
xwl_monitor_on_blocked_divert(unsigned depth)
{
    (void) depth;
    g_mon.blocked_diverts++;
}

#define XWL_MON_TIMING(fn, field) \
void \
xwl_monitor_on_##fn(uint64_t us) \
{ \
    g_mon.field##_sum += us; \
    if (us > g_mon.field##_max) \
        g_mon.field##_max = us; \
    g_mon.field##_n++; \
}

XWL_MON_TIMING(reqwait, reqwait)
XWL_MON_TIMING(execcopy, execcopy)
XWL_MON_TIMING(copy2, copy2)
XWL_MON_TIMING(framecb, framecb)

void
xwl_monitor_dump(void)
{
    ErrorF("xwl-monitor: import ok=%llu (1274=%llu lin/inv=%llu ahb=%llu other=%llu) "
           "rejects=%llu last_reject=%s frames=%llu flips_refused=%llu (unknown=%llu) "
           "live_imported=%llu destroyed=%llu refused=%llu "
           "attaches=%llu last_buf=%p msc=%llu waitq=%llu/%llu "
           "flipq=%llu/%llu blocked=%llu/%llu bdiv=%llu "
           "reqwait=%llu/%llu exec=%llu/%llu copy2=%llu/%llu fcb=%llu/%llu\n",
           (unsigned long long) g_mon.imports_ok,
           (unsigned long long) g_mon.imports_1274,
           (unsigned long long) g_mon.imports_linear_or_invalid,
           (unsigned long long) g_mon.imports_ahb,
           (unsigned long long) g_mon.imports_other_mod,
           (unsigned long long) g_mon.rejects,
           g_mon.last_reject[0] ? g_mon.last_reject : "-",
           (unsigned long long) g_mon.frames_presented,
           (unsigned long long) g_mon.flips_refused,
           (unsigned long long) g_mon.flips_refused_unknown,
           (unsigned long long) g_mon.live_imported,
           (unsigned long long) g_mon.imported_destroyed,
           (unsigned long long) g_mon.copies_refused,
           (unsigned long long) g_mon.attaches,
           (void *) g_mon.last_attach_buf,
           (unsigned long long) g_mon.msc_bumps,
           (unsigned long long) g_mon.waitq_cur,
           (unsigned long long) g_mon.waitq_max,
           (unsigned long long) g_mon.flipq_cur,
           (unsigned long long) g_mon.flipq_max,
           (unsigned long long) g_mon.blocked_cur,
           (unsigned long long) g_mon.blocked_max,
           (unsigned long long) g_mon.blocked_diverts,
           (unsigned long long) (g_mon.reqwait_n ? g_mon.reqwait_sum / g_mon.reqwait_n : 0),
           (unsigned long long) g_mon.reqwait_max,
           (unsigned long long) (g_mon.execcopy_n ? g_mon.execcopy_sum / g_mon.execcopy_n : 0),
           (unsigned long long) g_mon.execcopy_max,
           (unsigned long long) (g_mon.copy2_n ? g_mon.copy2_sum / g_mon.copy2_n : 0),
           (unsigned long long) g_mon.copy2_max,
           (unsigned long long) (g_mon.framecb_n ? g_mon.framecb_sum / g_mon.framecb_n : 0),
           (unsigned long long) g_mon.framecb_max);
    /* Reset per-window timing accumulators (queues/counters stay). */
    g_mon.reqwait_sum = g_mon.reqwait_max = g_mon.reqwait_n = 0;
    g_mon.execcopy_sum = g_mon.execcopy_max = g_mon.execcopy_n = 0;
    g_mon.copy2_sum = g_mon.copy2_max = g_mon.copy2_n = 0;
    g_mon.framecb_sum = g_mon.framecb_max = g_mon.framecb_n = 0;
}
