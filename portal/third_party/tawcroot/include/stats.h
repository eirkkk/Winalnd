/* Trap counters (Winland test-branch addition, modelled on burrow's
 * -s stats): one uint64 slot per syscall number in a MAP_SHARED file
 * mapping, incremented in the SIGSYS handler. The mapping survives
 * fork and execve (same file), so a whole guest tree accumulates
 * into one file that tools/tawc-stats.py (Winland scripts/) reads
 * host-side. Disabled (NULL pointer) unless --stats named a file;
 * every failure here is silent — diagnostics must never break a
 * session. The path is carried across execs in exec_state (v17),
 * never read back from the guest environment. */

#pragma once

#include <stddef.h>
#include <stdint.h>

#include "dispatch.h"

extern uint64_t *tawcroot_stats_counts; /* NULL = off */
extern char tawcroot_stats_path[512];   /* ferried into exec_state */

/* Attach the counters file at `path` (host absolute). Never zeroes
 * prior counts: Winland launches many short top-level guest commands
 * beside the session, and each must not reset the session's totals —
 * comparisons read deltas between snapshots (tawc-stats.py --delta).
 * No-op for NULL/empty path; silent on error. */
void tawcroot_stats_init(const char *path);

/* Hot path, inlined: one load + predictable branch + increment. */
static inline void tawcroot_stats_count(long nr)
{
	if (tawcroot_stats_counts && nr >= 0 && nr < TAWCROOT_DISPATCH_MAX)
		tawcroot_stats_counts[nr]++;
}
