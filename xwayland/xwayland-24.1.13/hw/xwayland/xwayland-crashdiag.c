/* See xwayland-crashdiag.h. TEMPORARY (patch 09); remove after triage. */
#include <xwayland-config.h>

#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <unistd.h>
#include <fcntl.h>
#include <dlfcn.h>
#include <sys/uio.h>
#include <sys/ucontext.h>

#include "xwayland-crashdiag.h"

/* Minimal Itanium unwinder client (NDK sysroot has no <unwind.h>). */
typedef enum {
    XWL_URC_NO_REASON = 0,
    XWL_URC_END_OF_STACK = 5
} xwl_urc_t;
struct xwl_unwind_context;
typedef xwl_urc_t (*xwl_trace_fn_t)(struct xwl_unwind_context *, void *);
extern xwl_urc_t _Unwind_Backtrace(xwl_trace_fn_t, void *);
extern uintptr_t _Unwind_GetIP(struct xwl_unwind_context *);

#define XWL_DIAG_MAX_FRAMES 32
/* Full maps here run past 100KB (hundreds of system libs); anything less
 * cuts exactly the mmap-zone lines needed to classify fault addresses. */
#define XWL_DIAG_MAPS_CAP (256 * 1024)

static void xwl_diag_write_str(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    if (n) (void) write(STDERR_FILENO, s, n);
}

static void xwl_diag_write_hex(uintptr_t v, int width) {
    char buf[20];
    int i;
    buf[0] = '0'; buf[1] = 'x';
    for (i = 0; i < width; i++) {
        int shift = (width - 1 - i) * 4;
        int d = (v >> shift) & 0xf;
        buf[2 + i] = (char)(d < 10 ? '0' + d : 'a' + d - 10);
    }
    buf[2 + width] = '\0';
    xwl_diag_write_str(buf);
}

static void xwl_diag_write_dec(int v) {
    char buf[16];
    int i = 0, neg = 0;
    unsigned int u;
    if (v < 0) { neg = 1; u = (unsigned int)(-v); }
    else u = (unsigned int) v;
    do { buf[i++] = (char)('0' + (u % 10)); u /= 10; } while (u && i < 15);
    if (neg && i < 15) buf[i++] = '-';
    while (i > 0) {
        char c = buf[--i];
        (void) write(STDERR_FILENO, &c, 1);
    }
}

struct xwl_bt_state {
    void **cur;
    void **end;
};

static xwl_urc_t xwl_bt_cb(struct xwl_unwind_context *ctx, void *arg) {
    struct xwl_bt_state *s = (struct xwl_bt_state *) arg;
    if (s->cur == s->end)
        return XWL_URC_END_OF_STACK;
    *s->cur++ = (void *) _Unwind_GetIP(ctx);
    return XWL_URC_NO_REASON;
}

static void xwl_diag_backtrace(void) {
    void *frames[XWL_DIAG_MAX_FRAMES];
    struct xwl_bt_state s = { frames, frames + XWL_DIAG_MAX_FRAMES };
    Dl_info info;
    void **p;

    _Unwind_Backtrace(xwl_bt_cb, &s);
    for (p = frames; p < s.cur; p++) {
        const char *sym = "?";
        long off = 0;
        xwl_diag_write_str("DIAG-BT #");
        xwl_diag_write_dec((int)(p - frames));
        xwl_diag_write_str(" ");
        xwl_diag_write_hex((uintptr_t) *p, 16);
        xwl_diag_write_str(" ");
        if (dladdr(*p, &info) && info.dli_sname) {
            sym = info.dli_sname;
            off = (long)((char *) *p - (char *) info.dli_saddr);
        }
        xwl_diag_write_str(sym);
        xwl_diag_write_str("+0x");
        xwl_diag_write_hex((uintptr_t) off, 8);
        xwl_diag_write_str("\n");
    }
}

static void xwl_diag_maps(void) {
    int fd = open("/proc/self/maps", O_RDONLY);
    /* Carry-over for lines split across read() chunks. */
    static char carry[512];
    static size_t carry_len = 0;
    char buf[1024];
    size_t total = 0;
    ssize_t n;
    if (fd < 0)
        return;
    carry_len = 0;
    xwl_diag_write_str("DIAG-MAPS begin\n");
    while (total < XWL_DIAG_MAPS_CAP &&
           ((n = read(fd, buf, sizeof(buf))) > 0)) {
        size_t i = 0;
        while (i < (size_t) n && total < XWL_DIAG_MAPS_CAP) {
            size_t j = i;
            while (j < (size_t) n && buf[j] != '\n')
                j++;
            if (j >= (size_t) n) {
                /* Incomplete tail: carry to next chunk (bounded). */
                size_t k;
                for (k = i; k < (size_t) n &&
                     carry_len < sizeof(carry) - 1; k++)
                    carry[carry_len++] = buf[k];
                break;
            }
            xwl_diag_write_str("DIAG-MAP ");
            {
                size_t k;
                for (k = 0; k < carry_len &&
                     total < XWL_DIAG_MAPS_CAP; k++) {
                    (void) write(STDERR_FILENO, &carry[k], 1);
                    total++;
                }
                carry_len = 0;
                for (k = i; k <= j && total < XWL_DIAG_MAPS_CAP; k++) {
                    (void) write(STDERR_FILENO, &buf[k], 1);
                    total++;
                }
            }
            i = j + 1;
        }
    }
    xwl_diag_write_str("DIAG-MAPS end\n");
    close(fd);
}

static void xwl_diag_handler(int signo, siginfo_t *si, void *unused) {
    static volatile sig_atomic_t in_handler;
    (void) unused;
    /* A fault inside this handler must not re-enter it (stack walk touches
     * untrusted memory): restore default and die loudly instead. */
    if (in_handler) {
        signal(signo, SIG_DFL);
        raise(signo);
        return;
    }
    in_handler = 1;
    xwl_diag_write_str("DIAG-CRASH signal=");
    xwl_diag_write_dec(signo);
    xwl_diag_write_str(" code=");
    xwl_diag_write_dec(si ? si->si_code : 0);
    xwl_diag_write_str(" errno=");
    xwl_diag_write_dec(si ? si->si_errno : 0);
    xwl_diag_write_str(" addr=");
    xwl_diag_write_hex(si ? (uintptr_t) si->si_addr : 0, 16);
    xwl_diag_write_str("\n");
#if defined(__aarch64__)
    /* Machine state straight from the kernel: fault PC + SP + frame/link
     * registers. An insane SP (far from thread stack in DIAG-MAPS) means
     * stack smash; a sane SP with wild PC/data addr means heap/UAF. */
    if (unused) {
        const ucontext_t *uc = (const ucontext_t *) unused;
        xwl_diag_write_str("DIAG-REGS pc=");
        xwl_diag_write_hex((uintptr_t) uc->uc_mcontext.pc, 16);
        xwl_diag_write_str(" sp=");
        xwl_diag_write_hex((uintptr_t) uc->uc_mcontext.sp, 16);
        xwl_diag_write_str(" x29=");
        xwl_diag_write_hex((uintptr_t) uc->uc_mcontext.regs[29], 16);
        xwl_diag_write_str(" x30=");
        xwl_diag_write_hex((uintptr_t) uc->uc_mcontext.regs[30], 16);
        xwl_diag_write_str("\n");
        /* Frame-pointer chain walk: names the caller without any unwinder
         * (the _Unwind path only ever yields handler+trampoline).
         * AArch64 frame: [fp]=prev fp, [fp+8]=return address. Strictly
         * validated (aligned, ascending, bounded step) so garbage stops
         * the walk instead of faulting (re-entry guard above is backup). */
        {
            uintptr_t fp = (uintptr_t) uc->uc_mcontext.regs[29];
            int n;
            for (n = 0; n < 16 && fp; n++) {
                uintptr_t *fr = (uintptr_t *) fp;
                uintptr_t next, lr;
                Dl_info fi;
                if (fp & 7)
                    break;
                next = fr[0];
                lr = fr[1];
                if (next <= fp || next - fp > (1 << 20) || !lr)
                    break;
                xwl_diag_write_str("DIAG-FP #");
                xwl_diag_write_dec(n);
                xwl_diag_write_str(" fp=");
                xwl_diag_write_hex(fp, 16);
                xwl_diag_write_str(" lr=");
                xwl_diag_write_hex(lr, 16);
                if (dladdr((void *) lr, &fi) && fi.dli_fname) {
                    xwl_diag_write_str(" mod=");
                    xwl_diag_write_str(fi.dli_fname);
                    if (fi.dli_fbase) {
                        xwl_diag_write_str(" rel=0x");
                        xwl_diag_write_hex((uintptr_t)
                            ((char *) lr - (char *) fi.dli_fbase), 8);
                    }
                    if (fi.dli_sname) {
                        xwl_diag_write_str(" sym=");
                        xwl_diag_write_str(fi.dli_sname);
                    } else {
                        xwl_diag_write_str(" sym=?");
                    }
                } else {
                    xwl_diag_write_str(" mod=?");
                }
                xwl_diag_write_str("\n");
                fp = next;
            }
        }
        /* Module identity for fault PC and return address: which .so,
         * loaded where, nearest symbol+offset. This names the crashing
         * code without needing the (truncated) maps. */
        {
            Dl_info info;
            void *pcs[2];
            int i;
            pcs[0] = (void *) uc->uc_mcontext.pc;
            pcs[1] = (void *) uc->uc_mcontext.regs[30];
            for (i = 0; i < 2; i++) {
                xwl_diag_write_str(i ? "DIAG-MOD lr=" : "DIAG-MOD pc=");
                xwl_diag_write_hex((uintptr_t) pcs[i], 16);
                if (dladdr(pcs[i], &info) && info.dli_fname) {
                    xwl_diag_write_str(" mod=");
                    xwl_diag_write_str(info.dli_fname);
                    xwl_diag_write_str(" base=");
                    xwl_diag_write_hex((uintptr_t) info.dli_fbase, 16);
                    if (info.dli_sname) {
                        xwl_diag_write_str(" sym=");
                        xwl_diag_write_str(info.dli_sname);
                        xwl_diag_write_str("+0x");
                        xwl_diag_write_hex((uintptr_t)
                            ((char *) pcs[i] - (char *) info.dli_saddr), 8);
                    } else {
                        xwl_diag_write_str(" sym=?");
                    }
                } else {
                    xwl_diag_write_str(" mod=?");
                }
                xwl_diag_write_str("\n");
            }
        }
    }
#endif
    xwl_diag_backtrace();
    xwl_diag_maps();
    /* Re-raise with default disposition: debuggerd still gets its chance. */
    signal(signo, SIG_DFL);
    raise(signo);
}

void xwl_crashdiag_install(void) {
    static int installed = 0;
    struct sigaction sa;
    if (installed)
        return;
    installed = 1;
    sa.sa_sigaction = xwl_diag_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = SA_SIGINFO | SA_NODEFER;
    sigaction(SIGSEGV, &sa, NULL);
    sigaction(SIGBUS, &sa, NULL);
    sigaction(SIGABRT, &sa, NULL);
}
