/*
 * Winland rootless USB passthrough shim.
 *
 * Android apps cannot open /dev/bus/usb/BBB/DDD themselves; the platform only
 * hands out an already-open usbfs fd through UsbManager. The host app keeps
 * that fd alive and serves it over an abstract Unix socket named
 * "winland.server.usb" (shared because tawcroot does not create a netns).
 * This preload intercepts the guest's open()/stat()/access() calls for
 * /dev/bus/usb paths and receives the real usbfs fd with SCM_RIGHTS, so libusb
 * and other usbfs clients work without root or a kernel driver.
 *
 * Build (inside the guest, glibc):
 *   gcc -shared -fPIC -O2 -o libwinland-usb.so libwinland-usb.c -ldl
 */
#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <sys/types.h>
#include <sys/un.h>
#include <unistd.h>

#define BROKER_NAME "winland.server.usb"
#define USB_PREFIX "/dev/bus/usb/"
/* UsbBroker writes "BBB/DDD" lines here whenever devices attach/detach.
 * libusb enumerates by opendir()/readdir() on /dev/bus/usb; Android hides
 * those nodes from the app, so the shim synthesizes the directory entries. */
#define DEV_LIST "/usr/local/lib/winland/usb-devices.txt"
#define SYS_USB_DEVICES "/sys/bus/usb/devices/"

static pthread_once_t resolve_once = PTHREAD_ONCE_INIT;
static int (*real_open)(const char *, int, ...);
static int (*real_open64)(const char *, int, ...);
static int (*real_openat)(int, const char *, int, ...);
static int (*real_openat64)(int, const char *, int, ...);
static int (*real_access)(const char *, int);
static int (*real_faccessat)(int, const char *, int, int);
static int (*real_stat)(const char *, struct stat *);
static int (*real_lstat)(const char *, struct stat *);
static int (*real_fstatat)(int, const char *, struct stat *, int);
static DIR *(*real_opendir)(const char *);
static DIR *(*real_opendir64)(const char *);
static struct dirent *(*real_readdir)(DIR *);
static struct dirent64 *(*real_readdir64)(DIR *);
static int (*real_closedir)(DIR *);

static void resolve_symbols(void)
{
    real_open = dlsym(RTLD_NEXT, "open");
    real_open64 = dlsym(RTLD_NEXT, "open64");
    real_openat = dlsym(RTLD_NEXT, "openat");
    real_openat64 = dlsym(RTLD_NEXT, "openat64");
    real_access = dlsym(RTLD_NEXT, "access");
    real_faccessat = dlsym(RTLD_NEXT, "faccessat");
    real_stat = dlsym(RTLD_NEXT, "stat");
    real_lstat = dlsym(RTLD_NEXT, "lstat");
    real_fstatat = dlsym(RTLD_NEXT, "fstatat");
    real_opendir = dlsym(RTLD_NEXT, "opendir");
    real_opendir64 = dlsym(RTLD_NEXT, "opendir64");
    real_readdir = dlsym(RTLD_NEXT, "readdir");
    real_readdir64 = dlsym(RTLD_NEXT, "readdir64");
    real_closedir = dlsym(RTLD_NEXT, "closedir");
}

static int is_usb_path(const char *path)
{
    return path && strncmp(path, USB_PREFIX, sizeof(USB_PREFIX) - 1) == 0;
}

/* ---- Synthetic /dev/bus/usb directory enumeration ----------------------- */
#define MAX_FAKE_DIRS 64
#define MAX_FAKE_ENTRIES 128

struct fake_dir {
    struct dirent entries[MAX_FAKE_ENTRIES];
    int count;
    int index;
};

static pthread_mutex_t fake_dir_lock = PTHREAD_MUTEX_INITIALIZER;
static struct fake_dir *fake_dirs[MAX_FAKE_DIRS];

static int fake_dir_add(struct fake_dir *dir)
{
    for (int i = 0; i < MAX_FAKE_DIRS; i++) {
        if (fake_dirs[i] == NULL) {
            fake_dirs[i] = dir;
            return 1;
        }
    }
    free(dir);
    return 0;
}

static struct fake_dir *fake_dir_find(DIR *handle)
{
    struct fake_dir *found = NULL;
    pthread_mutex_lock(&fake_dir_lock);
    for (int i = 0; i < MAX_FAKE_DIRS; i++) {
        if ((DIR *)fake_dirs[i] == handle) {
            found = fake_dirs[i];
            break;
        }
    }
    pthread_mutex_unlock(&fake_dir_lock);
    return found;
}

static void fake_dir_remove(struct fake_dir *dir)
{
    pthread_mutex_lock(&fake_dir_lock);
    for (int i = 0; i < MAX_FAKE_DIRS; i++) {
        if (fake_dirs[i] == dir) {
            fake_dirs[i] = NULL;
            break;
        }
    }
    pthread_mutex_unlock(&fake_dir_lock);
}

static int read_dev_list(char *buffer, size_t capacity)
{
    int fd = (int)syscall(SYS_openat, -100, DEV_LIST, O_RDONLY | O_CLOEXEC, 0);
    if (fd < 0)
        return 0;
    ssize_t n = syscall(SYS_read, fd, buffer, capacity - 1);
    syscall(SYS_close, fd);
    if (n <= 0)
        return 0;
    buffer[n] = '\0';
    return 1;
}

static void fake_entry(struct fake_dir *dir, const char *name)
{
    if (dir->count >= MAX_FAKE_ENTRIES)
        return;
    struct dirent *entry = &dir->entries[dir->count++];
    memset(entry, 0, sizeof(*entry));
    strncpy(entry->d_name, name, sizeof(entry->d_name) - 1);
    entry->d_ino = 1;
    entry->d_off = dir->count;
    entry->d_reclen = sizeof(*entry);
    entry->d_type = DT_CHR;
}

/* path is exactly /dev/bus/usb -> list bus numbers; /dev/bus/usb/BBB -> list
 * device numbers on that bus. */
static DIR *fake_opendir(const char *path)
{
    char list[4096];
    if (!read_dev_list(list, sizeof(list)))
        return NULL;

    int sysfs_mode = strcmp(path, "/sys/bus/usb/devices") == 0;
    const char *bus_filter = NULL;
    size_t prefix = sizeof(USB_PREFIX) - 1;
    if (!sysfs_mode && strcmp(path, "/dev/bus/usb") != 0) {
        if (strncmp(path, USB_PREFIX, prefix) != 0 ||
            strchr(path + prefix, '/') != NULL)
            return NULL;
        bus_filter = path + prefix;
    }

    struct fake_dir *dir = calloc(1, sizeof(*dir));
    if (!dir)
        return NULL;
    char *saved = NULL;
    char *line = strtok_r(list, "\r\n", &saved);
    while (line) {
        char *slash = strchr(line, '/');
        if (slash) {
            *slash = '\0';
            const char *bus = line;
            const char *dev = slash + 1;
            char name[64];
            if (sysfs_mode) {
                snprintf(name, sizeof(name), "%d-%d", atoi(bus), atoi(dev));
            } else {
                snprintf(name, sizeof(name), "%s", bus_filter ? dev : bus);
            }
            int seen = 0;
            for (int i = 0; i < dir->count; i++)
                if (strcmp(dir->entries[i].d_name, name) == 0)
                    seen = 1;
            if (!seen && name[0]) {
                fake_entry(dir, name);
                if (sysfs_mode && dir->count > 0)
                    dir->entries[dir->count - 1].d_type = DT_LNK;
            }
        }
        line = strtok_r(NULL, "\r\n", &saved);
    }
    if (!fake_dir_add(dir))
        return NULL;
    return (DIR *)dir;
}

/* libusb enumerates through /sys/bus/usb/devices, which Android denies to
 * apps. Synthesize busnum/devnum as anonymous file descriptors so the device
 * list can be built; the matching /dev/bus/usb open is handled by the broker. */
static int text_fd(const char *text)
{
    int fd = (int)syscall(__NR_memfd_create, "winland-usb", 0U);
    if (fd < 0)
        return -1;
    ssize_t n = (ssize_t)strlen(text);
    if (syscall(SYS_write, fd, text, (size_t)n) != n ||
        syscall(SYS_lseek, fd, 0, SEEK_SET) < 0) {
        syscall(SYS_close, fd);
        return -1;
    }
    return fd;
}

static int sysfs_usb_fd(const char *path)
{
    size_t prefix = sizeof(SYS_USB_DEVICES) - 1;
    if (!path || strncmp(path, SYS_USB_DEVICES, prefix) != 0)
        return -1;
    const char *rest = path + prefix;
    const char *slash = strchr(rest, '/');
    if (!slash)
        return -1;
    char name[64];
    size_t len = (size_t)(slash - rest);
    if (len == 0 || len >= sizeof(name))
        return -1;
    memcpy(name, rest, len);
    name[len] = '\0';
    const char *field = slash + 1;
    int bus = 0, dev = 0;
    if (sscanf(name, "%d-%d", &bus, &dev) != 2)
        return -1;
    char value[32];
    if (strcmp(field, "busnum") == 0)
        snprintf(value, sizeof(value), "%d\n", bus);
    else if (strcmp(field, "devnum") == 0)
        snprintf(value, sizeof(value), "%d\n", dev);
    else
        return -1;
    return text_fd(value);
}

/*
 * Ask the host for the usbfs fd. Returns a fresh fd, or -1 with errno set.
 * The protocol is one path line followed by one status byte plus an optional
 * SCM_RIGHTS fd. A single byte is used so the guest's recvmsg can never
 * consume more than the status; the fd always rides with that byte.
 */
static int broker_open(const char *path, int flags)
{
    int sock = -1, received = -1;
    struct sockaddr_un addr;
    char request[256];
    char status = 1;
    struct iovec iov;
    struct msghdr msg;
    union {
        char buf[CMSG_SPACE(sizeof(int))];
        struct cmsghdr align;
    } control;
    struct cmsghdr *cmsg;
    int n;

    if (strlen(path) >= sizeof(request)) {
        errno = ENAMETOOLONG;
        return -1;
    }

    sock = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (sock < 0)
        return -1;

    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    /* Linux abstract namespace: sun_path starts with NUL, the name follows. */
    addr.sun_path[0] = '\0';
    strncpy(addr.sun_path + 1, BROKER_NAME, sizeof(addr.sun_path) - 2);
    socklen_t addr_len = (socklen_t)(offsetof(struct sockaddr_un, sun_path) +
                                     1 + strlen(BROKER_NAME));
    if (connect(sock, (struct sockaddr *)&addr, addr_len) < 0) {
        int saved = errno;
        close(sock);
        errno = saved;
        return -1;
    }

    n = snprintf(request, sizeof(request), "%s\n", path);
    if (n <= 0 || n >= (int)sizeof(request) ||
        send(sock, request, (size_t)n, MSG_NOSIGNAL) != n) {
        int saved = errno;
        close(sock);
        errno = saved;
        return -1;
    }

    memset(&msg, 0, sizeof(msg));
    memset(&control, 0, sizeof(control));
    iov.iov_base = &status;
    iov.iov_len = 1;
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.buf;
    msg.msg_controllen = sizeof(control.buf);

    n = recvmsg(sock, &msg, 0);
    if (n != 1 || status != 0) {
        close(sock);
        errno = EACCES;
        return -1;
    }
    for (cmsg = CMSG_FIRSTHDR(&msg); cmsg; cmsg = CMSG_NXTHDR(&msg, cmsg)) {
        if (cmsg->cmsg_level == SOL_SOCKET && cmsg->cmsg_type == SCM_RIGHTS &&
            cmsg->cmsg_len >= CMSG_LEN(sizeof(int))) {
            memcpy(&received, CMSG_DATA(cmsg), sizeof(int));
            break;
        }
    }
    close(sock);
    if (received < 0) {
        errno = EACCES;
        return -1;
    }
    if (flags & O_CLOEXEC)
        fcntl(received, F_SETFD, FD_CLOEXEC);
    return received;
}

static int open_common(const char *path, int flags, mode_t mode,
                       int (*next)(const char *, int, ...))
{
    int sysfd = sysfs_usb_fd(path);
    if (sysfd >= 0)
        return sysfd;
    if (is_usb_path(path)) {
        int fd = broker_open(path, flags);
        if (fd >= 0)
            return fd;
        /* The broker is absent (no USB permission / older app). Fall through
         * to the real open so the error is the platform's usual ENOENT or
         * EACCES rather than a misleading broker failure. */
        errno = EACCES;
    }
    return next(path, flags, mode);
}

static int openat_common(int dirfd, const char *path, int flags, mode_t mode,
                         int (*next)(int, const char *, int, ...))
{
    int sysfd = sysfs_usb_fd(path);
    if (sysfd >= 0)
        return sysfd;
    /* libusb walks sysfs with openat(dirfd, "busnum"), not with an absolute
     * path. Resolve the directory fd through procfs and retry. */
    if (path && path[0] != '/') {
        char procpath[64], link[256], full[512];
        snprintf(procpath, sizeof(procpath), "/proc/self/fd/%d", dirfd);
        ssize_t n = syscall(SYS_readlinkat, AT_FDCWD, procpath, link, sizeof(link) - 1);
        if (n > 0 && n < (ssize_t)sizeof(link)) {
            link[n] = '\0';
            snprintf(full, sizeof(full), "%s/%s", link, path);
            sysfd = sysfs_usb_fd(full);
            if (sysfd >= 0)
                return sysfd;
        }
    }
    if (is_usb_path(path)) {
        int fd = broker_open(path, flags);
        if (fd >= 0)
            return fd;
        errno = EACCES;
    }
    return next(dirfd, path, flags, mode);
}

/* Export the broker protocol for guest CLI tools (winland-lsusb). */
int winland_usb_open_fd(const char *path)
{
    pthread_once(&resolve_once, resolve_symbols);
    return broker_open(path, O_RDWR | O_CLOEXEC);
}

int open(const char *path, int flags, ...)
{
    mode_t mode = 0;
    if (flags & (O_CREAT | O_TMPFILE)) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    pthread_once(&resolve_once, resolve_symbols);
    return open_common(path, flags, mode, real_open);
}

int open64(const char *path, int flags, ...)
{
    mode_t mode = 0;
    if (flags & (O_CREAT | O_TMPFILE)) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    pthread_once(&resolve_once, resolve_symbols);
    return open_common(path, flags, mode, real_open64 ? real_open64 : real_open);
}

int openat(int dirfd, const char *path, int flags, ...)
{
    mode_t mode = 0;
    if (flags & (O_CREAT | O_TMPFILE)) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    pthread_once(&resolve_once, resolve_symbols);
    return openat_common(dirfd, path, flags, mode, real_openat);
}

int openat64(int dirfd, const char *path, int flags, ...)
{
    mode_t mode = 0;
    if (flags & (O_CREAT | O_TMPFILE)) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    pthread_once(&resolve_once, resolve_symbols);
    return openat_common(dirfd, path, flags, mode, real_openat64 ? real_openat64 : real_openat);
}

int __open_2(const char *path, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    return open_common(path, flags, 0, real_open);
}

int __openat_2(int dirfd, const char *path, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    return openat_common(dirfd, path, flags, 0, real_openat);
}

int __open64_2(const char *path, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    return open_common(path, flags, 0, real_open64 ? real_open64 : real_open);
}

int __openat64_2(int dirfd, const char *path, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    return openat_common(dirfd, path, flags, 0,
                         real_openat64 ? real_openat64 : real_openat);
}

int access(const char *path, int mode)
{
    pthread_once(&resolve_once, resolve_symbols);
    if (is_usb_path(path))
        return 0;
    return real_access ? real_access(path, mode) : -1;
}

int faccessat(int dirfd, const char *path, int mode, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    if (is_usb_path(path))
        return 0;
    return real_faccessat ? real_faccessat(dirfd, path, mode, flags) : -1;
}

/* libusb stats each /sys/bus/usb/devices entry and skips non-directories. */
static int fake_sysfs_stat(const char *path, struct stat *st)
{
    if (!path || strncmp(path, SYS_USB_DEVICES, sizeof(SYS_USB_DEVICES) - 1) != 0)
        return 0;
    const char *rest = path + sizeof(SYS_USB_DEVICES) - 1;
    if (!rest[0] || strchr(rest, '/') != NULL)
        return 0;
    memset(st, 0, sizeof(*st));
    st->st_mode = S_IFDIR | 0755;
    st->st_nlink = 2;
    return 1;
}

static void fake_stat(const char *path, struct stat *st)
{
    unsigned int bus = 0, dev = 0;
    memset(st, 0, sizeof(*st));
    st->st_mode = S_IFCHR | 0666;
    st->st_nlink = 1;
    if (sscanf(path, "/dev/bus/usb/%u/%u", &bus, &dev) == 2)
        st->st_rdev = makedev(bus, dev);
}

int stat(const char *path, struct stat *st)
{
    pthread_once(&resolve_once, resolve_symbols);
    if (st && fake_sysfs_stat(path, st))
        return 0;
    if (is_usb_path(path) && st) {
        fake_stat(path, st);
        return 0;
    }
    return real_stat ? real_stat(path, st) : -1;
}

int lstat(const char *path, struct stat *st)
{
    pthread_once(&resolve_once, resolve_symbols);
    if (st && fake_sysfs_stat(path, st))
        return 0;
    if (is_usb_path(path) && st) {
        fake_stat(path, st);
        return 0;
    }
    return real_lstat ? real_lstat(path, st) : -1;
}

int fstatat(int dirfd, const char *path, struct stat *st, int flags)
{
    pthread_once(&resolve_once, resolve_symbols);
    if (st && fake_sysfs_stat(path, st))
        return 0;
    if (is_usb_path(path) && st) {
        fake_stat(path, st);
        return 0;
    }
    return real_fstatat ? real_fstatat(dirfd, path, st, flags) : -1;
}

/* glibc's stat64/lstat64/fstatat64 are aliases on 64-bit; keep the symbols for
 * binaries that still request them explicitly. */
int stat64(const char *path, struct stat64 *st)
{
    return stat(path, (struct stat *)st);
}

int lstat64(const char *path, struct stat64 *st)
{
    return lstat(path, (struct stat *)st);
}

int fstatat64(int dirfd, const char *path, struct stat64 *st, int flags)
{
    return fstatat(dirfd, path, (struct stat *)st, flags);
}

DIR *opendir(const char *path)
{
    pthread_once(&resolve_once, resolve_symbols);
    DIR *fake = fake_opendir(path);
    if (fake)
        return fake;
    return real_opendir ? real_opendir(path) : NULL;
}

DIR *opendir64(const char *path)
{
    pthread_once(&resolve_once, resolve_symbols);
    DIR *fake = fake_opendir(path);
    if (fake)
        return fake;
    return real_opendir64 ? real_opendir64(path) : real_opendir(path);
}

struct dirent *readdir(DIR *handle)
{
    pthread_once(&resolve_once, resolve_symbols);
    struct fake_dir *dir = fake_dir_find(handle);
    if (dir) {
        if (dir->index >= dir->count)
            return NULL;
        return &dir->entries[dir->index++];
    }
    return real_readdir ? real_readdir(handle) : NULL;
}

struct dirent64 *readdir64(DIR *handle)
{
    pthread_once(&resolve_once, resolve_symbols);
    struct fake_dir *dir = fake_dir_find(handle);
    if (dir) {
        if (dir->index >= dir->count)
            return NULL;
        return (struct dirent64 *)&dir->entries[dir->index++];
    }
    return real_readdir64 ? real_readdir64(handle) : (struct dirent64 *)real_readdir(handle);
}

int closedir(DIR *handle)
{
    pthread_once(&resolve_once, resolve_symbols);
    struct fake_dir *dir = fake_dir_find(handle);
    if (dir) {
        fake_dir_remove(dir);
        free(dir);
        return 0;
    }
    return real_closedir ? real_closedir(handle) : -1;
}
