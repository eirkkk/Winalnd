/*
 * libxwayland entry point (winland phase 1).
 *
 * Built into libxwayland.so; the host dlopens the library, resolves
 * xwayland_main, and calls it on a dedicated thread with a classic
 * X server argv, e.g.:
 *   { "Xwayland", ":0", "-rootless", "-terminate", "-shm", NULL }
 *
 * dix/stubmain.c main() is untouched (other DDXs keep working).
 * The caller owns argv/env lifetime for the duration of the call;
 * xwayland_main does not return until the server exits.
 */
#ifdef HAVE_DIX_CONFIG_H
#include <dix-config.h>
#endif

#include "dix.h"

int
xwayland_main(int argc, char *argv[], char *envp[])
{
    return dix_main(argc, argv, envp);
}
