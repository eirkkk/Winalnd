/* Trap counters: see include/stats.h. Runs only from the supervisor
 * bootstrap (full stack), never from the handler itself — the hot
 * increment is the inline in stats.h. */

#include <stddef.h>
#include <stdint.h>

#include "dispatch.h"
#include "io.h"
#include "raw_sys.h"
#include "stats.h"
#include "sysnr.h"

#define TAWCROOT_STATS_BYTES (TAWCROOT_DISPATCH_MAX * sizeof(uint64_t))
#define AT_FDCWD_NEG (-100)

uint64_t *tawcroot_stats_counts;
char tawcroot_stats_path[512];

void tawcroot_stats_init(const char *path)
{
	if (tawcroot_stats_counts || !path || !path[0])
		return;
	if (tawc_str_copy(tawcroot_stats_path, sizeof tawcroot_stats_path,
			  path) < 0)
		return;
	long fd = TAWC_RAW(TAWC_SYS_openat, AT_FDCWD_NEG, (long)path,
			   02 /* O_RDWR */ | 0100 /* O_CREAT */ | 02000000 /* O_CLOEXEC */,
			   0600, 0, 0);
	if (fd < 0)
		return;
	/* The counters are session-local diagnostics in the app's
	 * private dir; keep them app-only even if the name is known. */
	(void)TAWC_RAW(TAWC_SYS_fchmod, fd, 0600, 0, 0, 0, 0);
	if (TAWC_RAW(TAWC_SYS_ftruncate, fd, (long)TAWCROOT_STATS_BYTES,
		     0, 0, 0, 0) < 0) {
		TAWC_RAW(TAWC_SYS_close, fd, 0, 0, 0, 0, 0);
		return;
	}
	/* MAP_SHARED=0x01, PROT_READ|WRITE=0x3 */
	long map = TAWC_RAW(TAWC_SYS_mmap, 0, (long)TAWCROOT_STATS_BYTES, 0x3,
			    0x01, fd, 0);
	TAWC_RAW(TAWC_SYS_close, fd, 0, 0, 0, 0, 0);
	if (map < 0 && map > -4096)
		return;
	tawcroot_stats_counts = (uint64_t *)(uintptr_t)map;
}
