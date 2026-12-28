#!/usr/bin/env python3
"""Print tawcroot trap counters (--stats file: 1024 little-endian u64
slots indexed by aarch64 syscall number), busiest first.

Usage: tawc-stats.py [path] [top_n]   (default path is the on-device
session stats file; reading it needs app-data access, e.g. via sudo.)
"""
import struct
import sys

NAMES = {
    0: "io_setup", 1: "io_destroy", 21: "mount", 23: "umount2",
    29: "ioctl", 34: "mkdirat", 35: "unlinkat", 36: "symlinkat",
    37: "linkat", 38: "renameat", 43: "statfs", 46: "ftruncate",
    47: "fallocate", 48: "faccessat", 49: "chdir", 50: "fchown",
    52: "umask", 53: "chmod", 54: "fchmod", 55: "fchmodat",
    56: "openat", 57: "close", 61: "getdents64", 63: "read",
    64: "write", 65: "readv", 66: "writev", 67: "pread64",
    68: "pwrite64", 71: "pipe2", 72: "select", 73: "poll",
    78: "readlinkat", 79: "newfstatat", 80: "fstat", 81: "sync",
    93: "exit", 94: "exit_group", 96: "set_tid_address",
    98: "futex", 113: "clock_gettime", 117: "ptrace",
    129: "kill", 131: "sigaltstack", 134: "rt_sigaction",
    135: "rt_sigprocmask", 139: "rt_sigreturn", 140: "rt_sigsuspend",
    160: "uname", 172: "getpid", 174: "getuid", 175: "geteuid",
    176: "getgid", 177: "getegid", 178: "gettid", 180: "setgroups",
    181: "getgroups", 182: "setresuid", 183: "getresuid",
    184: "setresgid", 185: "getresgid", 186: "setsid",
    198: "getxattr", 199: "lgetxattr", 200: "fgetxattr",
    206: "listxattr", 207: "llistxattr", 220: "clone",
    221: "execve", 222: "mmap", 223: "mprotect", 224: "munmap",
    226: "mremap", 228: "clone3", 232: "epoll_wait",
    233: "epoll_pwait", 234: "getdents", 260: "wait4",
    261: "prlimit64", 264: "syncfs", 270: "pselect6",
    271: "ppoll", 276: "renameat2", 278: "getrandom",
    281: "epoll_pwait2", 291: "statx", 293: "rseq",
    435: "faccessat2", 437: "openat2", 440: "fchmodat2",
    441: "faccessat2", 442: "mount_setattr",
}


def main() -> int:
    args = sys.argv[1:]
    delta_path = None
    if "--delta" in args:
        i = args.index("--delta")
        delta_path = args[i + 1]
        del args[i:i + 2]
    path = args[0] if args else \
        "/data/data/com.winland.server/files/tawcroot-stats.bin"
    top_n = int(args[1]) if len(args) > 1 else 25
    try:
        data = open(path, "rb").read()
    except OSError as e:
        print(f"tawc-stats: cannot read {path}: {e}", file=sys.stderr)
        return 1
    n = len(data) // 8
    counts = struct.unpack(f"<{n}Q", data[: n * 8])
    if delta_path:
        try:
            old = open(delta_path, "rb").read()
        except OSError as e:
            print(f"tawc-stats: cannot read {delta_path}: {e}", file=sys.stderr)
            return 1
        m = min(n, len(old) // 8)
        prev = struct.unpack(f"<{m}Q", old[: m * 8])
        counts = tuple(counts[i] - prev[i] if i < m else counts[i]
                       for i in range(n))
        print(f"(delta vs {delta_path})")
    total = sum(counts)
    print(f"{path}: {total} traps")
    ranked = sorted(((c, i) for i, c in enumerate(counts) if c),
                    reverse=True)
    for c, nr in ranked[:top_n]:
        print(f"  {c:>10}  {nr:<4} {NAMES.get(nr, '')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
