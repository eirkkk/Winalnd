/* KGSL presented as a DRM render node (burrow's dri identity,
 * adapted): when enabled, the guest's ioctl(DRM_IOCTL_VERSION)
 * against the KGSL device is answered with a synthetic drm_version
 * naming "kgsl", and statx reports the device as DRM major 226,
 * minor 128. Everything else — every other ioctl, DMA-BUF sync,
 * Vulkan — runs natively untouched: the seccomp filter traps
 * DRM_IOCTL_VERSION only (filter_build.c), and the handler tries
 * the real ioctl first, answering synthetically only on
 * ENOTTY/EINVAL from a device that really is KGSL.
 *
 * Opt-in (--dri-identity, exec_state v18): with it off the guest
 * sees the host KGSL device exactly as before and the session's
 * hand-built fake-drm binds carry DRM identity alone. */

#pragma once

#include "dispatch.h"

struct statx;

#define TAWC_DRM_IOCTL_VERSION 0xc0406400U

extern int tawcroot_dri_identity;      /* requested + active */
extern unsigned long long tawcroot_kgsl_rdev; /* st_rdev + 1, 0 = absent */

/* Probe /dev/kgsl-3d0 (raw syscalls; runs from the supervisor
 * bootstrap, pre-filter in prod and via the raw stub in exec-child)
 * and store its device number. `enabled` latches the identity. */
void tawcroot_dri_init(int enabled);

int tawcroot_dri_is_kgsl(unsigned int mode, unsigned long long rdev);

/* statx post-process: KGSL devices report as DRM 226:128. */
void tawcroot_dri_statx_remap(struct statx *sx);

/* ioctl handler branch for DRM_IOCTL_VERSION (burrow semantics).
 * Returns the ioctl result to report to the guest. */
long tawcroot_dri_drm_version(const tawcroot_syscall_args *args);
