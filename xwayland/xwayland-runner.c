/*
 * xwayland-runner: fork+exec target for the Winland compositor.
 *
 * The compositor must NOT dlopen libxwayland.so in-process: Xwayland's
 * FatalError/OsAbort/xwl_give_up paths call exit()/abort() on the whole
 * process, and it installs process-global signal handlers. Instead the
 * compositor spawns this tiny runner as a child (exactly like smithay's
 * XWayland::spawn), so a server crash only kills the child and the parent
 * observes it via waitpid()/displayfd-EOF and can relaunch.
 *
 * Usage: xwayland-runner <libxwayland.so absolute path> [xwayland args...]
 * Environment (set by the parent per child): WAYLAND_SOCKET, XDG_RUNTIME_DIR,
 * DISPLAY, XWAYLAND_XKM_DIR, XWAYLAND_XKBCOMP, LD_LIBRARY_PATH, PATH.
 *
 * Returns the server's exit code; normally never returns (server loop).
 */
#include <dlfcn.h>
#include <stdio.h>

extern char **environ;

int
main(int argc, char *argv[])
{
    void *handle;
    int (*entry)(int, char **, char **);
    const char *err;

    if (argc < 3) {
        fprintf(stderr, "usage: %s <libxwayland.so> [xwayland args...]\n",
                argv[0]);
        return 2;
    }
    handle = dlopen(argv[1], RTLD_NOW | RTLD_GLOBAL);
    if (!handle) {
        err = dlerror();
        fprintf(stderr, "runner: dlopen(%s) failed: %s\n",
                argv[1], err ? err : "unknown");
        return 3;
    }
    entry = (int (*)(int, char **, char **)) dlsym(handle, "xwayland_main");
    if (!entry) {
        err = dlerror();
        fprintf(stderr, "runner: dlsym(xwayland_main) failed: %s\n",
                err ? err : "unknown");
        return 4;
    }
    /* argv[2..] is the X server argv; it stays alive for the whole call. */
    return entry(argc - 2, &argv[2], environ);
}
