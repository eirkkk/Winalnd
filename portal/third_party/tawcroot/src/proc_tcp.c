/* Endpoint snapshots for app-owned sockets when Android denies proc/net.
 * Ownership is never inferred from a port: lsof still joins kernel socket
 * inodes with real /proc/PID/fd links. No traffic is intercepted. */
#include <asm/unistd.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include "raw_sys.h"
#include "path.h"
#include "identity.h"
#include "io.h"
#include "tawc_string.h"
#include "proc_tcp.h"

#define COUNT 2048
#define MAGIC 0x54435031
struct address { unsigned short family, port; unsigned char data[24]; };
struct endpoint {
    unsigned long inode;
    struct address local, peer;
    unsigned uid, state;
    unsigned type; /* SOCK_STREAM=1 / SOCK_DGRAM=2 (registry v2) */
};
/* `live` is unused (the walk keeps its marks private) but stays for the
 * on-disk layout. */
struct registry { unsigned magic, overflow; struct endpoint entries[COUNT]; unsigned char live[COUNT]; };
struct dent { unsigned long ino; long off; unsigned short size; unsigned char type; char name[]; };

static int enabled(void) {
    static int cached;
    int value = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (value) return value > 0;
    long fd = tawc_openat(-100, "/proc/net/tcp", O_RDONLY | O_CLOEXEC, 0);
    if (fd >= 0) tawc_close(fd);
    value = fd == -13 || fd == -1 ? 1 : -1;
    __atomic_store_n(&cached, value, __ATOMIC_RELAXED);
    return value > 0;
}
static long registry_open(struct registry **out) {
    long fd = tawc_openat(tawcroot_rootfs_fd, ".tawcroot-tcp-v2",
                         O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0) return fd;
    long e = TAWC_RAW(__NR_flock, fd, 2, 0, 0, 0, 0);
    if (!e) e = TAWC_RAW(__NR_ftruncate, fd, sizeof(struct registry), 0, 0, 0, 0);
    if (e < 0) { tawc_close(fd); return e; }
    long p = tawc_mmap(0, sizeof(struct registry), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (p < 0 && p >= -4095) { tawc_close(fd); return p; }
    *out = (struct registry *)p;
    if ((*out)->magic && (*out)->magic != MAGIC) {
        tawc_munmap(*out, sizeof(**out)); tawc_close(fd); return -5;
    }
    (*out)->magic = MAGIC;
    return fd;
}
static void registry_close(int fd, struct registry *r) {
    tawc_munmap(r, sizeof(*r));
    tawc_close(fd);
}
/* Scan only descriptors the kernel permits us to inspect. This also covers
 * dup, fork, exec and SCM_RIGHTS without keeping another descriptor alive.
 * Marks live[j] for each snap[j] some process holds; `mem` is 8 KiB.
 * The /proc directory comes from the rootfs fd, not the kernel path:
 * a guest process's /proc/<pid>/fd entries surface only through the
 * proc bind of its own view — the kernel's root view here lists the
 * host's processes, whose socket inodes never match the registry. */
static long walk(const unsigned long *snap, unsigned char *live, char *mem) {
    /* tawcroot_rootfs_fd is the configured rootfs; its "proc" entry is
     * the host /proc bind in an ordinary session, so getdents on it
     * walks host processes rather than the guest tree that owns the
     * registry sockets. The guest processes are visible through the
     * kernel /proc at the host level. Opening the guest-view path
     * from the handler would instead be translated against the
     * current view and can hit the reserved-fd shim; the raw path is
     * the reliable host enumeration for this internal snapshot. */
    long proc = tawc_openat(-100, "/proc",
                            O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
    if (proc < 0) return proc;
    char *pbuf = mem, *fbuf = pbuf + 4096;
    char path[96], link[96];
    long n;
    while ((n = tawc_getdents64(proc, pbuf, 4096)) > 0) {
        for (long pos = 0; pos < n;) {
            struct dent *d = (struct dent *)(pbuf + pos);
            if (!d->size || pos + d->size > n) { n = -5; goto done; }
            pos += d->size;
            if (d->name[0] < '0' || d->name[0] > '9') continue;
            size_t len = 0;
            tawc_str_append(path, sizeof(path), &len, d->name);
            tawc_str_append(path, sizeof(path), &len, "/fd");
            long dir = tawc_openat(proc, path, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
            if (dir < 0) continue;
            long count;
            while ((count = tawc_getdents64(dir, fbuf, 4096)) > 0) {
                for (long off = 0; off < count;) {
                    struct dent *f = (struct dent *)(fbuf + off);
                    if (!f->size || off + f->size > count) break;
                    off += f->size;
                    long k = TAWC_RAW(__NR_readlinkat, dir, (long)f->name,
                                     (long)link, sizeof(link)-1, 0, 0);
                    if (k <= 9) continue;
                    link[k] = 0;
                    if (!tawc_starts_with(link, "socket:[")) continue;
                    unsigned long ino = 0;
                    const char *s = link + 8;
                    while (*s >= '0' && *s <= '9') ino = ino * 10 + *s++ - '0';
                    if (*s != ']') continue;
                    for (unsigned j = 0; j < COUNT; j++)
                        if (snap[j] == ino) live[j] = 1;
                }
            }
            tawc_close(dir);
        }
    }
done:
    tawc_close(proc);
    return n;
}
/* Free the slots of sockets no process holds any more. The walk reads
 * every process's fds, tens of ms with a desktop session running, so it
 * runs on a snapshot with the registry unlocked: connect() and accept()
 * in every process wait on that lock. Called and returns with it held;
 * slots recorded meanwhile are kept. 0 or -errno. */
static long reap(int fd, struct registry *r) {
    size_t size = 8192 + COUNT * sizeof(unsigned long) + COUNT;
    long mem = tawc_mmap(0, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (mem < 0 && mem >= -4095) return mem;
    unsigned long *snap = (unsigned long *)(mem + 8192);
    unsigned char *live = (unsigned char *)(snap + COUNT);
    for (unsigned j = 0; j < COUNT; j++) snap[j] = r->entries[j].inode;
    TAWC_RAW(__NR_flock, fd, 8, 0, 0, 0, 0);
    long n = walk(snap, live, (char *)mem);
    long e;
    while ((e = TAWC_RAW(__NR_flock, fd, 2, 0, 0, 0, 0)) == -4) {}
    if (e < 0) n = e;
    else if (n >= 0) {
        for (unsigned j = 0; j < COUNT; j++)
            if (snap[j] && !live[j] && r->entries[j].inode == snap[j])
                r->entries[j].inode = 0;
        if (r->overflow) {
            unsigned used = 0;
            for (unsigned j = 0; j < COUNT; j++)
                used += r->entries[j].inode != 0;
            if (used < COUNT)
                r->overflow = 0;
        }
    }
    tawc_munmap((void *)mem, size);
    return n < 0 ? n : 0;
}
void tawcroot_tcp_record(int socket) {
    if (!enabled()) return;
    struct endpoint e = {0};
    unsigned len = sizeof(e.local);
    if (TAWC_RAW(__NR_getsockname, socket, (long)&e.local, (long)&len, 0, 0, 0) < 0 ||
        (e.local.family != 2 && e.local.family != 10)) return;
    int type = 0;
    unsigned tlen = sizeof(type);
    if (TAWC_RAW(__NR_getsockopt, socket, 1 /*SOL_SOCKET*/, 3 /*SO_TYPE*/,
                 (long)&type, (long)&tlen, 0) < 0 ||
        (type != 1 && type != 2)) return;
    e.type = (unsigned)type;
    unsigned char info[256] = {0};
    len = sizeof(info);
    int have_info = TAWC_RAW(__NR_getsockopt, socket, 6, 11, (long)info, (long)&len, 0) >= 0;
    if (!have_info && type != 2) return;
    len = sizeof(e.peer);
    if (TAWC_RAW(__NR_getpeername, socket, (long)&e.peer, (long)&len, 0, 0, 0) < 0)
        e.peer.family = e.local.family;
    if (have_info) e.state = info[0];
    else {
        unsigned int nonzero = e.peer.port != 0;
        for (unsigned k = 0; k < sizeof(e.peer.data); k++)
            nonzero |= e.peer.data[k];
        e.state = nonzero ? 1 : 7;
    }
    struct stat st;
    if (TAWC_RAW(__NR_fstat, socket, (long)&st, 0, 0, 0, 0) < 0) return;
    e.inode = st.st_ino;
    if (!e.inode) {
        /* Android reports st_ino 0 for sockets through some paths;
         * the fd link carries the real inode (walk() reads the
         * same links, so registry and liveness must agree). */
        char fdpath[48] = "/proc/self/fd/";
        char link[64];
        size_t base = 14;
        unsigned v = (unsigned)socket;
        char digits[12];
        int nd = 0;
        if (!v) digits[nd++] = '0';
        while (v) { digits[nd++] = (char)('0' + v % 10); v /= 10; }
        for (int k = nd - 1; k >= 0; k--) fdpath[base++] = digits[k];
        fdpath[base] = 0;
        long ln = TAWC_RAW(__NR_readlinkat, -100, (long)fdpath,
                           (long)link, sizeof(link) - 1, 0, 0);
        if (ln > 10) {
            link[ln] = 0;
            const char *s = link + 8; /* "socket:[" */
            unsigned long ino = 0;
            while (*s >= '0' && *s <= '9') ino = ino * 10 + *s++ - '0';
            if (*s == ']') e.inode = ino;
        }
        if (!e.inode) return;
    }
    e.uid = tawcroot_identity_euid();
    struct registry *r;
    long fd = registry_open(&r);
    if (fd < 0) return;
    int slot = -1;
    for (unsigned j = 0; j < COUNT; j++) {
        if (r->entries[j].inode == e.inode) { slot = j; break; }
        if (!r->entries[j].inode && slot < 0) slot = j;
    }
    /* A full table costs a walk of every process's fds. Free every dead
     * slot in that one walk, as tawcroot_tcp_open does, so the next
     * connects find room without walking again. */
    if (slot < 0) {
        if (!reap((int)fd, r))
            for (unsigned j = 0; j < COUNT; j++)
                if (!r->entries[j].inode || r->entries[j].inode == e.inode) { slot = j; break; }
    }
    if (slot >= 0) {
        r->entries[slot] = e;
        if (r->overflow) {
            unsigned used = 0;
            for (unsigned j = 0; j < COUNT; j++)
                used += r->entries[j].inode != 0;
            if (used < COUNT)
                r->overflow = 0;
        }
    }
    else r->overflow = 1;
    registry_close(fd, r);
}
static void hex(char *s, size_t *len, unsigned long n, unsigned digits) {
    const char *alphabet = "0123456789ABCDEF";
    for (unsigned i = digits; i; i--) s[(*len)++] = alphabet[(n >> ((i-1)*4)) & 15];
    s[*len] = 0;
}
static void address(char *s, size_t *len, struct address *a, int ipv6) {
    unsigned words[4] = {0};
    memcpy(words, a->data + (ipv6 ? 4 : 0), ipv6 ? 16 : 4);
    for (unsigned i = 0; i < (ipv6 ? 4u : 1u); i++) hex(s, len, words[i], 8);
    s[(*len)++] = ':';
    hex(s, len, ((a->port & 255) << 8) | (a->port >> 8), 4);
}
static long entries_open(int ipv6, unsigned protocol, const char *real_path)
{
    long real = tawc_openat(-100, real_path, O_RDONLY | O_CLOEXEC, 0);
    if (real >= 0 || (real != -13 && real != -1)) return real;
    struct registry *r;
    long fd = registry_open(&r);
    if (fd < 0) return fd;
    long result = reap((int)fd, r);
    if (result < 0) {
        registry_close(fd, r); return result;
    }
    if (r->overflow) {
        /* reap() above already clears the latch when the live set
         * fits again; a still-full table keeps refusing reads with
         * EOVERFLOW rather than serving a silently truncated one. */
        registry_close(fd, r);
        return -75 /* EOVERFLOW */;
    }
    long out = tawc_memfd_create("tawcroot-tcp", 1);
    if (out >= 0) {
        const char *header = ipv6
            ? "  sl  local_address remote_address st tx_queue rx_queue tr tm->when retrnsmt uid timeout inode\n"
            : "  sl  local_address rem_address st tx_queue rx_queue tr tm->when retrnsmt uid timeout inode\n";
        result = tawc_write(out, header, tawc_strlen(header));
        for (unsigned j = 0; j < COUNT && result >= 0; j++) {
            struct endpoint *e = &r->entries[j];
            if (!e->inode) continue;
            if (e->local.family != (ipv6 ? 10 : 2)) continue;
            if (e->type != protocol) continue;
            char line[320]; size_t len = 0;
            tawc_str_append_dec(line, sizeof(line), &len, j);
            tawc_str_append(line, sizeof(line), &len, ": ");
            address(line, &len, &e->local, ipv6);
            tawc_str_append(line, sizeof(line), &len, " ");
            address(line, &len, &e->peer, ipv6);
            tawc_str_append(line, sizeof(line), &len, " ");
            hex(line, &len, e->state, 2);
            tawc_str_append(line, sizeof(line), &len, " 00000000:00000000 00:00000000 00000000 ");
            tawc_str_append_dec(line, sizeof(line), &len, e->uid);
            tawc_str_append(line, sizeof(line), &len, " 0 ");
            tawc_str_append_dec(line, sizeof(line), &len, e->inode);
            tawc_str_append(line, sizeof(line), &len, " 1 0000000000000000\n");
            result = tawc_write(out, line, len);
        }
        if (result < 0) { tawc_close(out); out = result; }
        else tawc_lseek(out, 0, 0);
    }
    registry_close(fd, r);
    return out;
}

long tawcroot_tcp_open(int ipv6)
{
    return entries_open(ipv6, 1, ipv6 ? "/proc/net/tcp6" : "/proc/net/tcp");
}

long tawcroot_udp_open(int ipv6)
{
    return entries_open(ipv6, 2, ipv6 ? "/proc/net/udp6" : "/proc/net/udp");
}

/* /proc/net/unix: header only, like burrow — the registry keeps no
 * socket paths, and listing host paths would leak the wrong view. */
long tawcroot_unix_open(void)
{
    long real = tawc_openat(-100, "/proc/net/unix", O_RDONLY | O_CLOEXEC, 0);
    if (real >= 0 || (real != -13 && real != -1)) return real;
    long out = tawc_memfd_create("tawcroot-unix", 1);
    if (out < 0) return out;
    const char *header =
        "Num       RefCount Protocol Flags    Type St Inode Path\n";
    long result = tawc_write(out, header, tawc_strlen(header));
    if (result < 0) { tawc_close(out); return result; }
    tawc_lseek(out, 0, 0);
    return out;
}

struct tawc_nlhdr { unsigned len; unsigned short type; unsigned short flags; unsigned seq, pid; };
struct tawc_ifinfomsg {
    unsigned char family, pad, type, pad2;
    int index;
    unsigned flags, change;
};
struct tawc_rtattr { unsigned short len, type; };
struct tawc_sockaddr_nl {
    unsigned short family, pad;
    unsigned pid, groups;
};

/* /proc/net/dev: interface names from a raw RTM_GETLINK dump (the
 * kernel answers our own netlink socket even where /proc/net is
 * denied), counters zero — Android will not show an app its traffic
 * counters, same answer burrow gives. */
long tawcroot_dev_open(void)
{
    long real = tawc_openat(-100, "/proc/net/dev", O_RDONLY | O_CLOEXEC, 0);
    if (real >= 0 || (real != -13 && real != -1)) return real;
    long out = tawc_memfd_create("tawcroot-dev", 1);
    if (out < 0) return out;
    const char *header =
        "Inter-|   Receive                                                |  Transmit\n"
        " face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n";
    long result = tawc_write(out, header, tawc_strlen(header));
    /* Scratch: names (32*16) + indexes (32*4) + dump buffer, off the stack. */
    size_t scratch_size = 8192 + 640;
    long mem = tawc_mmap(0, scratch_size, PROT_READ | PROT_WRITE,
                         MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (mem < 0 && mem >= -4095) { tawc_close(out); return mem; }
    char *names = (char *)(uintptr_t)mem;
    int *indexes = (int *)(names + 512);
    char *buf = names + 640;
    unsigned count = 0;
    long s = TAWC_RAW(__NR_socket, 16 /*AF_NETLINK*/, 3 /*SOCK_RAW*/, 0, 0, 0, 0);
    if (s >= 0 && result >= 0) {
        struct tawc_nlhdr req = {
            .len = sizeof(req) + 1, .type = 18 /*RTM_GETLINK*/,
            .flags = 1 | 0x300 /*NLM_F_REQUEST|NLM_F_DUMP*/,
            .seq = 1, .pid = 0,
        };
        unsigned char rtgen_family = 0;
        struct tawc_sockaddr_nl nl = {0};
        nl.family = 16;
        /* Send header and rtgenmsg in one buffer on the stack (small). */
        unsigned char reqbuf[sizeof(req) + 1];
        memcpy(reqbuf, &req, sizeof(req));
        reqbuf[sizeof(req)] = rtgen_family;
        long tv[2] = {2, 0};
        TAWC_RAW(__NR_setsockopt, s, 1 /*SOL_SOCKET*/, 20 /*SO_RCVTIMEO*/,
                 (long)tv, (long)sizeof tv, 0);
        if (TAWC_RAW(__NR_sendto, s, (long)reqbuf, (long)sizeof(reqbuf), 0,
                     (long)&nl, (long)sizeof(nl)) >= 0) {
            int done = 0;
            for (int iter = 0; iter < 64 && !done; iter++) {
                long n = TAWC_RAW(__NR_recvfrom, s, (long)buf,
                                  (long)(scratch_size - 640), 0, 0, 0);
                if (n <= 0) break;
                for (long at = 0; at + (long)sizeof(struct tawc_nlhdr) <= n;) {
                    struct tawc_nlhdr *h = (struct tawc_nlhdr *)(buf + at);
                    if (h->len < sizeof(*h) || (long)h->len > n - at) { at = n; break; }
                    if (h->type == 16 /*RTM_NEWLINK*/ &&
                        h->len >= sizeof(*h) + sizeof(struct tawc_ifinfomsg)) {
                        struct tawc_ifinfomsg *ifi =
                            (struct tawc_ifinfomsg *)(h + 1);
                        unsigned i = 0;
                        while (i < count && indexes[i] != ifi->index) i++;
                        if (i == count && count < 32) {
                            indexes[count] = ifi->index;
                            names[count * 16] = 0;
                            count++;
                        }
                        if (i < count && names[i * 16] == 0) {
                            for (long a = (long)(sizeof(*h) +
                                                 sizeof(*ifi));
                                 a + (long)sizeof(struct tawc_rtattr) <= (long)h->len;) {
                                struct tawc_rtattr *rta =
                                    (struct tawc_rtattr *)(buf + at + a);
                                if (rta->len < 4 || a + (long)rta->len > (long)h->len) break;
                                if (rta->type == 3 /*IFLA_IFNAME*/ &&
                                    rta->len > 4) {
                                    long length = (long)rta->len - 4;
                                    if (length > 15) length = 15;
                                    memcpy(names + i * 16,
                                           (const char *)rta + 4, length);
                                    names[i * 16 + length] = 0;
                                }
                                a += ((long)rta->len + 3) & ~3L;
                            }
                        }
                    }
                    if (h->type == 2 /*NLMSG_DONE*/) { done = 1; at = n; break; }
                    at += ((long)h->len + 3) & ~3L;
                }
            }
        }
        TAWC_RAW(__NR_close, s, 0, 0, 0, 0, 0);
    }
    if (result >= 0 && count == 0) {
        /* The kernel always has lo; an empty dump means the query
         * failed, not an interface-less machine. */
        indexes[0] = 1;
        names[0] = 'l'; names[1] = 'o'; names[2] = 0;
        count = 1;
    }
    for (unsigned i = 0; i < count && result >= 0; i++) {
        char line[96];
        size_t len = 0;
        if (names[i * 16]) {
            tawc_str_append(line, sizeof(line), &len, names + i * 16);
        } else {
            tawc_str_append(line, sizeof(line), &len, "if");
            tawc_str_append_dec(line, sizeof(line), &len,
                                (unsigned long)indexes[i]);
        }
        tawc_str_append(line, sizeof(line), &len,
                        ": 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n");
        result = tawc_write(out, line, len);
    }
    tawc_munmap((void *)(uintptr_t)mem, scratch_size);
    if (result < 0) { tawc_close(out); return result; }
    tawc_lseek(out, 0, 0);
    return out;
}
