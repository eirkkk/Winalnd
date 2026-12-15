/* Link stubs for AOSP-only symbols absent from the NDK.
 * All are dead code in the swrast-server configuration:
 * - sync_merge: explicit fence-fd merging (DRI3 sync); swrast never
 *   passes fence fds, so this is never reached. Returns -1 (error).
 * - __android_log_write: mesa's internal logcat sink; the X server has
 *   its own logging, these are diagnostics only.
 */
int sync_merge(const char *name, int fd1, int fd2)
{
   (void)name;
   (void)fd1;
   (void)fd2;
   return -1;
}

int __android_log_write(int prio, const char *tag, const char *text)
{
   (void)prio;
   (void)tag;
   (void)text;
   return 0;
}
