//! GPU capability probe — lorie `testCapabilities` translated 1:1 to Rust.
//!
//! Runs once at compositor init on its own EGL display (never touches the
//! compositor's context). Result gates every GPU path downstream:
//! - `legacy_drawing=true` → CPU uploads only (glTexImage2D world).
//! - `gpu_present_disabled=true` → no Present GPU-copy offload (normal
//!   AHB/EGLImage rendering still allowed).
//! Deviations from lorie, all deliberate and documented inline:
//! - EGL/pbuffer setup failures set legacy (lorie returns silently there).

use super::ffi::*;
use crate::android::ahardwarebuffer as ahb;
use std::ffi::CStr;

/// lorie test pixel: written by CPU, must come back through GPU import.
const PROBE_PIXEL: u32 = 0xAABBCCDD;
/// X8 alpha quirk accepted by lorie (0xFF... variant).
const PROBE_PIXEL_ALPHA: u32 = 0xFFBBCCDD;

#[derive(Debug, Clone)]
pub struct GfxProbe {
    pub legacy_drawing: bool,
    pub gpu_present_disabled: bool,
    pub gl_renderer: Option<String>,
    pub ahb_dmabuf_backed: bool,
    pub pixel_roundtrip_ok: bool,
}

impl Default for GfxProbe {
    fn default() -> Self {
        GfxProbe {
            legacy_drawing: true,
            gpu_present_disabled: true,
            gl_renderer: None,
            ahb_dmabuf_backed: false,
            pixel_roundtrip_ok: false,
        }
    }
}

static CAPS: std::sync::OnceLock<GfxProbe> = std::sync::OnceLock::new();

/// Run once at startup; idempotent. Never panics (all failures → legacy).
pub fn init_global() -> &'static GfxProbe {
    CAPS.get_or_init(run_probe)
}

/// Reader for downstream code. None until init_global has run.
pub fn capabilities() -> Option<&'static GfxProbe> {
    CAPS.get()
}

fn egl_err(ctx: &str) {
    let e = unsafe { eglGetError() };
    if e != 0x3000 {
        log::warn!("gfx-probe: {}: EGL error 0x{:x}", ctx, e);
    }
}

fn get_proc(name: &[u8]) -> *mut std::ffi::c_void {
    let c = match CStr::from_bytes_with_nul(name) {
        Ok(c) => c,
        Err(_) => return std::ptr::null_mut(),
    };
    unsafe { eglGetProcAddress(c.as_ptr()) }
}

fn run_probe() -> GfxProbe {
    let mut out = GfxProbe::default();
    // All resources below are released on every exit path (no early leaks
    // that matter for a once-per-process probe, but keep it tidy anyway).
    unsafe { run_probe_inner(&mut out) };
    log::info!(
        "gfx-probe: legacy_drawing={} gpu_present_disabled={} renderer={:?} dmabuf_backed={} roundtrip_ok={}",
        out.legacy_drawing,
        out.gpu_present_disabled,
        out.gl_renderer,
        out.ahb_dmabuf_backed,
        out.pixel_roundtrip_ok,
    );
    out
}

unsafe fn run_probe_inner(out: &mut GfxProbe) {
    // --- step 1: EGL display (own display, not the compositor's) ---
    let display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if display.is_null() {
        log::warn!("gfx-probe: no EGL display → legacy");
        return;
    }
    let (mut major, mut minor) = (0, 0);
    if eglInitialize(display, &mut major, &mut minor) != EGL_TRUE {
        egl_err("eglInitialize");
        log::warn!("gfx-probe: EGL init failed → legacy");
        return;
    }
    eglBindAPI(EGL_OPENGL_ES_API);

    // --- step 2: AHB 64x64 probe buffer ---
    let desc = ahb::AHardwareBufferDesc {
        width: 64,
        height: 64,
        layers: 1,
        format: ahb::AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM,
        usage: ahb::AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE
            | ahb::AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN
            | ahb::AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN,
        stride: 0,
        rfu0: 0,
        rfu1: 0,
    };
    let mut ahb_buf: *mut std::ffi::c_void = std::ptr::null_mut();
    if ahb::AHardwareBuffer_allocate(&desc, &mut ahb_buf) != 0 || ahb_buf.is_null() {
        log::warn!("gfx-probe: AHB allocate failed → legacy");
        return;
    }

    // --- step 3: CPU lock, write sentinel, unlock ---
    let mut pixels: *mut std::ffi::c_void = std::ptr::null_mut();
    if ahb::AHardwareBuffer_lock(
        ahb_buf,
        ahb::AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN
            | ahb::AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN,
        -1,
        std::ptr::null(),
        &mut pixels,
    ) != 0
        || pixels.is_null()
    {
        log::warn!("gfx-probe: AHB lock failed → legacy");
        ahb::AHardwareBuffer_release(ahb_buf);
        return;
    }
    *(pixels as *mut u32) = PROBE_PIXEL;
    ahb::AHardwareBuffer_unlock(ahb_buf, std::ptr::null_mut());

    // --- step 4: dma-buf backing check via socketpair (lorie) ---
    out.ahb_dmabuf_backed = ahb_is_dmabuf_backed(ahb_buf);
    if !out.ahb_dmabuf_backed {
        log::warn!("gfx-probe: AHB not dma-buf-backed → present offload disabled");
        out.gpu_present_disabled = true;
    } else {
        out.gpu_present_disabled = false;
    }

    // --- step 5: EGL client buffer + image ---
    let get_client_buffer: super::ffi::EglGetNativeClientBufferAndroidFn = {
        let p = get_proc(b"eglGetNativeClientBufferANDROID\0");
        if p.is_null() {
            log::warn!("gfx-probe: no eglGetNativeClientBufferANDROID → legacy");
            ahb::AHardwareBuffer_release(ahb_buf);
            return;
        }
        std::mem::transmute(p)
    };
    let client_buffer = get_client_buffer(ahb_buf);
    if client_buffer.is_null() {
        log::warn!("gfx-probe: null client buffer → legacy");
        ahb::AHardwareBuffer_release(ahb_buf);
        return;
    }
    let img_attrs = [EGL_IMAGE_PRESERVED_KHR, EGL_TRUE as EGLint, EGL_NONE];
    let img = eglCreateImageKHR(
        display,
        EGL_NO_CONTEXT,
        EGL_NATIVE_BUFFER_ANDROID,
        client_buffer,
        img_attrs.as_ptr(),
    );
    if img == EGL_NO_IMAGE_KHR {
        egl_err("eglCreateImageKHR");
        log::warn!("gfx-probe: EGL image failed → legacy");
        ahb::AHardwareBuffer_release(ahb_buf);
        return;
    }

    // --- step 6: throwaway pbuffer context ---
    let cfg_attribs = [
        EGL_SURFACE_TYPE,
        EGL_PBUFFER_BIT,
        EGL_RENDERABLE_TYPE,
        EGL_OPENGL_ES2_BIT,
        EGL_RED_SIZE,
        8,
        EGL_GREEN_SIZE,
        8,
        EGL_BLUE_SIZE,
        8,
        EGL_ALPHA_SIZE,
        8,
        EGL_NONE,
    ];
    let (mut cfg, mut ncfg) = (std::ptr::null_mut(), 0);
    if eglChooseConfig(display, cfg_attribs.as_ptr(), &mut cfg, 1, &mut ncfg) != EGL_TRUE
        || ncfg == 0
    {
        egl_err("eglChooseConfig");
        eglDestroyImageKHR(display, img);
        ahb::AHardwareBuffer_release(ahb_buf);
        log::warn!("gfx-probe: pbuffer config failed → legacy");
        return;
    }
    let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
    let ctx = eglCreateContext(display, cfg, EGL_NO_CONTEXT, ctx_attribs.as_ptr());
    if ctx == EGL_NO_CONTEXT {
        eglDestroyImageKHR(display, img);
        ahb::AHardwareBuffer_release(ahb_buf);
        log::warn!("gfx-probe: test context failed → legacy");
        return;
    }
    let surf_attribs = [EGL_WIDTH, 64, EGL_HEIGHT, 64, EGL_NONE];
    let surf = eglCreatePbufferSurface(display, cfg, surf_attribs.as_ptr());
    if surf == EGL_NO_SURFACE
        || eglMakeCurrent(display, surf, surf, ctx) != EGL_TRUE
    {
        if surf != EGL_NO_SURFACE {
            eglDestroySurface(display, surf);
        }
        eglDestroyContext(display, ctx);
        eglDestroyImageKHR(display, img);
        ahb::AHardwareBuffer_release(ahb_buf);
        log::warn!("gfx-probe: pbuffer make-current failed → legacy");
        return;
    }

    // --- step 7: renderer blacklist (Mesa+Intel only; Turnip uses roundtrip) ---
    let renderer_str = {
        let p = glGetString(GL_RENDERER);
        if p.is_null() {
            None
        } else {
            Some(CStr::from_ptr(p as *const std::os::raw::c_char).to_string_lossy().into_owned())
        }
    };
    out.gl_renderer = renderer_str.clone();
    if let Some(ref r) = renderer_str {
        if r.contains("Mesa") && r.contains("Intel") {
            log::warn!("gfx-probe: Intel Mesa detected → present offload disabled");
            out.gpu_present_disabled = true;
        }
    }

    // --- step 8: texture + FBO + readback ---
    let target_tex_fn: super::ffi::GlEGLImageTargetTexture2DOESFn = {
        let p = get_proc(b"glEGLImageTargetTexture2DOES\0");
        if p.is_null() {
            log::warn!("gfx-probe: no glEGLImageTargetTexture2DOES → legacy");
            teardown(display, surf, ctx, img, ahb_buf);
            return;
        }
        std::mem::transmute(p)
    };
    let (mut tex, mut fbo) = (0, 0);
    glActiveTexture(GL_TEXTURE0);
    glGenTextures(1, &mut tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GlInt);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GlInt);
    target_tex_fn(GL_TEXTURE_2D, img);
    glGenFramebuffers(1, &mut fbo);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
    let mut pixel: u32 = 0;
    glReadPixels(
        0,
        0,
        1,
        1,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        &mut pixel as *mut u32 as *mut std::ffi::c_void,
    );
    glDeleteFramebuffers(1, &fbo);
    glDeleteTextures(1, &tex);
    if pixel == PROBE_PIXEL || pixel == PROBE_PIXEL_ALPHA {
        out.pixel_roundtrip_ok = true;
        out.legacy_drawing = false;
        log::info!("gfx-probe: roundtrip OK pixel=0x{:08x} → GPU path", pixel);
    } else {
        log::warn!("gfx-probe: broken pixels 0x{:08x} → legacy", pixel);
    }
    teardown(display, surf, ctx, img, ahb_buf);
}

unsafe fn teardown(
    display: EGLDisplay,
    surf: EGLSurface,
    ctx: EGLContext,
    img: EGLImage,
    ahb_buf: *mut std::ffi::c_void,
) {
    eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    eglDestroyContext(display, ctx);
    eglDestroySurface(display, surf);
    eglDestroyImageKHR(display, img);
    ahb::AHardwareBuffer_release(ahb_buf);
}

/// lorie dma-buf check: AHB handle through a socketpair must yield a real
/// dma-buf fd (readlink /proc/self/fd → dmabuf|dma_heap|/dev/dma).
/// socketpair failure → assume best (lorie).
unsafe fn ahb_is_dmabuf_backed(ahb_buf: *mut std::ffi::c_void) -> bool {
    use nix::sys::socket::{recvmsg, ControlMessageOwned, MsgFlags};
    use std::os::unix::io::{AsRawFd, FromRawFd, OwnedFd};

    let mut sv = [-1, -1];
    if libc::socketpair(
        libc::AF_UNIX,
        libc::SOCK_STREAM,
        0,
        sv.as_mut_ptr(),
    ) != 0
    {
        return true;
    }
    let pair = [unsafe { OwnedFd::from_raw_fd(sv[0]) }, unsafe {
        OwnedFd::from_raw_fd(sv[1])
    }];
    if ahb::AHardwareBuffer_sendHandleToUnixSocket(ahb_buf, pair[0].as_raw_fd()) != 0 {
        return false;
    }
    unsafe { libc::shutdown(pair[0].as_raw_fd(), libc::SHUT_WR) };
    let mut data = [0u8; 4096];
    let mut cmsg = [0u8; 2048];
    let mut found = false;
    loop {
        let mut iov = [std::io::IoSliceMut::new(&mut data)];
        let msg = match recvmsg::<()>(
            pair[1].as_raw_fd(),
            &mut iov,
            Some(&mut cmsg[..]),
            MsgFlags::empty(),
        ) {
            Ok(m) => m,
            Err(_) => break,
        };
        if msg.bytes == 0 {
            break;
        }
        if let Ok(cmsg_iter) = msg.cmsgs() {
            for c in cmsg_iter {
                if let ControlMessageOwned::ScmRights(fds) = c {
                for fd in &fds {
                    if let Ok(t) =
                        std::fs::read_link(format!("/proc/self/fd/{}", fd.as_raw_fd()))
                    {
                        let s = t.to_string_lossy();
                        if s.contains("dmabuf") || s.contains("dma_heap") || s.contains("/dev/dma")
                        {
                            found = true;
                        }
                    }
                }
            }
        }
        }
    }
    found
}
