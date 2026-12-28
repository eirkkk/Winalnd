/* KGSL-as-DRM identity: see include/dri.h. */

#include <stddef.h>
#include <stdint.h>
#include <fcntl.h>
#include <sys/stat.h>

#include "dispatch.h"
#include "dri.h"
#include "raw_sys.h"
#include "sysnr.h"
#include "tawc_uapi.h"
#include "usercopy.h"

#define TAWC_AT_FDCWD (-100)
#define TAWC_AT_EMPTY_PATH 0x1000

int tawcroot_dri_identity;
unsigned long long tawcroot_kgsl_rdev;

void tawcroot_dri_init(int enabled)
{
	tawcroot_dri_identity = enabled ? 1 : 0;
	tawcroot_kgsl_rdev = 0;
	if (!enabled)
		return;
	long fd = TAWC_RAW(TAWC_SYS_openat, TAWC_AT_FDCWD,
			   (long)"/dev/kgsl-3d0",
			   O_PATH | O_CLOEXEC,
			   0, 0, 0);
	if (fd < 0)
		return;
	struct stat st;
	long rv = TAWC_RAW(TAWC_SYS_fstat, fd, (long)&st, 0, 0, 0, 0);
	TAWC_RAW(TAWC_SYS_close, fd, 0, 0, 0, 0, 0);
	if (rv == 0 && (st.st_mode & S_IFMT) == S_IFCHR)
		tawcroot_kgsl_rdev = (unsigned long long)st.st_rdev + 1;
}

int tawcroot_dri_is_kgsl(unsigned int mode, unsigned long long rdev)
{
	return tawcroot_kgsl_rdev && (mode & S_IFMT) == S_IFCHR &&
		rdev == tawcroot_kgsl_rdev - 1;
}

static unsigned long long dri_encode_dev(unsigned int major,
					 unsigned int minor)
{
	return (unsigned long long)(minor & 0xff) |
		(((unsigned long long)major & 0xfff) << 8) |
		(((unsigned long long)minor & ~0xffu) << 12) |
		(((unsigned long long)major & ~0xfffu) << 32);
}

void tawcroot_dri_statx_remap(struct statx *sx)
{
	if (!tawcroot_dri_identity || !sx)
		return;
	unsigned long long dev = dri_encode_dev(sx->stx_rdev_major,
						sx->stx_rdev_minor);
	if (tawcroot_dri_is_kgsl(sx->stx_mode, dev)) {
		sx->stx_rdev_major = 226;
		sx->stx_rdev_minor = 128;
	}
}

struct tawc_drm_version {
	int major, minor, patchlevel;
	int _pad;
	uint64_t name_length;
	char *name;
	uint64_t date_length;
	char *date;
	uint64_t desc_length;
	char *desc;
};

long tawcroot_dri_drm_version(const tawcroot_syscall_args *args)
{
	long fd = args->a;
	long arg = args->c;
	long r = TAWC_RAW(TAWC_SYS_ioctl, fd, (long)TAWC_DRM_IOCTL_VERSION,
			  arg, 0, 0, 0);
	if (r != -25 /* ENOTTY */ && r != -22 /* EINVAL */)
		return r;
	struct stat st;
	if (TAWC_RAW(TAWC_SYS_fstat, fd, (long)&st, 0, 0, 0, 0) < 0 ||
	    !tawcroot_dri_is_kgsl((unsigned int)st.st_mode,
				  (unsigned long long)st.st_rdev))
		return r;
	if (!arg)
		return -14 /* EFAULT */;
	struct tawc_drm_version v;
	if (tawc_copy_from_guest(&v, sizeof v,
				 (const void *)(uintptr_t)arg) < 0)
		return -14 /* EFAULT */;
	static const char *const strings[] = {
		"kgsl", "20260101", "Qualcomm KGSL (tawcroot)"
	};
	size_t *lengths[] = { &v.name_length, &v.date_length,
			      &v.desc_length };
	char *buffers[] = { v.name, v.date, v.desc };
	v.major = 1;
	v.minor = 0;
	v.patchlevel = 0;
	for (int i = 0; i < 3; i++) {
		size_t length = 0;
		while (strings[i][length])
			length++;
		if (buffers[i]) {
			size_t n = *lengths[i] < length ? (size_t)*lengths[i]
							: length;
			if (tawc_copy_to_guest(buffers[i], strings[i], n) < 0)
				return -14 /* EFAULT */;
		}
		*lengths[i] = length;
	}
	if (tawc_copy_to_guest((void *)(uintptr_t)arg, &v, sizeof v) < 0)
		return -14 /* EFAULT */;
	return 0;
}
