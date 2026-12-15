/*
 * TEMPORARY crash forensics for the XWayland Present-path SEGV triage.
 *
 * Xorg's SIGSEGV handler prints one line and exits, and this build has no
 * libunwind-backed xorg_backtrace, so faults leave no location. This unit
 * installs signal handlers that, using only async-signal-safe operations
 * (write/open/read/close + _Unwind_Backtrace + dladdr), emit:
 *   1. the signal number and fault address,
 *   2. an IP+symbol backtrace (up to 32 frames),
 *   3. /proc/self/maps (capped), so a fault address can be classified as
 *      unmapped vs unmapped-tail-of-mapping (overflow) vs freed region,
 * then re-raises the signal with default disposition (debuggerd still gets
 * its tombstone chance).
 *
 * NDK sysroot lacks <unwind.h>; the two used entry points are declared
 * manually (Itanium ABI, stable values) and linked from the system static
 * libunwind archive. dladdr comes from -ldl (already linked).
 *
 * REMOVE together with patch 09 once the SEGV is located and fixed.
 */
#ifndef XWAYLAND_CRASHDIAG_H
#define XWAYLAND_CRASHDIAG_H

#ifdef __cplusplus
extern "C" {
#endif

/* Install handlers for SIGSEGV/SIGBUS/SIGABRT. Safe to call once. */
void xwl_crashdiag_install(void);

#ifdef __cplusplus
}
#endif

#endif /* XWAYLAND_CRASHDIAG_H */
