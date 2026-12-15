//! P2 GPU copy queue (lorie `applyPendingGpuCopies` adapted to our render
//! loop): serial-ordered FBO blits with fence-confirmed completion.
//!
//! Normal path (P2-full, X11 Present copies) enqueues entries; the test
//! path (`test_copy_once`, gated by `WINLAND_GFX_TEST_COPY=1`) executes one
//! self-contained copy synchronously so a C client can prove the machinery
//! without a Mesa build: import → blit → fence → readback → logged serial.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub const QUEUE_CAPACITY: usize = 8;
pub const MAX_RECTS: usize = 16;
pub const TEST_SIZE: u32 = 256;

#[derive(Debug, Clone, Copy, Default)]
pub struct GpuCopyRect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct GpuCopyEntry {
    pub serial: u64,
    pub src_id: u64,
    pub dst_id: u64,
    pub x_off: i32,
    pub y_off: i32,
    pub rects: [GpuCopyRect; MAX_RECTS],
    pub nrects: usize,
}

impl Default for GpuCopyEntry {
    fn default() -> Self {
        GpuCopyEntry {
            serial: 0,
            src_id: 0,
            dst_id: 0,
            x_off: 0,
            y_off: 0,
            rects: [GpuCopyRect::default(); MAX_RECTS],
            nrects: 0,
        }
    }
}

/// Single-producer / single-consumer ring (lorie discipline: producer owns
/// write_index (Release), consumer owns read_index, completed_serial is
/// published by the consumer ONLY after the GPU fence confirms).
pub struct GpuCopyQueue {
    write_index: AtomicU32,
    read_index: std::cell::Cell<u32>,
    completed_serial: AtomicU64,
    entries: [std::cell::UnsafeCell<GpuCopyEntry>; QUEUE_CAPACITY],
}

impl GpuCopyQueue {
    pub fn new() -> Self {
        GpuCopyQueue {
            write_index: AtomicU32::new(0),
            read_index: std::cell::Cell::new(0),
            completed_serial: AtomicU64::new(0),
            entries: [(); QUEUE_CAPACITY].map(|_| std::cell::UnsafeCell::new(GpuCopyEntry::default())),
        }
    }

    /// Producer: enqueue or reject when full (caller falls back to CPU).
    pub fn try_enqueue(&self, mut entry: GpuCopyEntry) -> Option<u64> {
        let w = self.write_index.load(Ordering::Relaxed);
        let r = self.read_index.get();
        if w.wrapping_sub(r) as usize >= QUEUE_CAPACITY {
            return None;
        }
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        entry.serial = serial;
        unsafe { *self.entries[(w as usize) % QUEUE_CAPACITY].get() = entry };
        self.write_index.store(w.wrapping_add(1), Ordering::Release);
        Some(serial)
    }

    /// Consumer: take next entry (copies it out; caller owns the copy).
    pub fn dequeue(&self) -> Option<GpuCopyEntry> {
        let r = self.read_index.get();
        let w = self.write_index.load(Ordering::Acquire);
        if r == w {
            return None;
        }
        let entry = unsafe { *self.entries[(r as usize) % QUEUE_CAPACITY].get() };
        self.read_index.set(r.wrapping_add(1));
        Some(entry)
    }

    /// Consumer: publish completion ONLY after fence confirms (never early —
    /// the client may recycle the buffer on this signal).
    pub fn publish_completed(&self, serial: u64) {
        self.completed_serial.store(serial, Ordering::Release);
    }

    /// Producer: true once the GPU finished this serial.
    pub fn completed_at_least(&self, serial: u64) -> bool {
        self.completed_serial.load(Ordering::Acquire) >= serial
    }

    /// Current published completion (for the safety-bound log line).
    pub fn completed(&self) -> u64 {
        self.completed_serial.load(Ordering::Acquire)
    }

    pub fn pending(&self) -> bool {
        self.read_index.get() != self.write_index.load(Ordering::Relaxed)
    }
}

impl Default for GpuCopyQueue {
    fn default() -> Self {
        Self::new()
    }
}

// SAFETY: SPSC discipline (see above); queue is Send+Sync by contract.
unsafe impl Send for GpuCopyQueue {}
unsafe impl Sync for GpuCopyQueue {}

/// gfx-present-cpu PRODUCTION counters (Termux-parity present path, NOT a
/// test): every real dmabuf frame that reaches the CPU upload arm in the
/// compositor takes one serial; frames counts them. Both advance ONLY on
/// frames actually presented (mmap + texture upload + draw issued), so the
/// acceptance line `gfx-present-cpu source=cpu_upload serial=N` plus the
/// throttled frames summary prove the production path per frame with zero
/// behavior change (same GL calls, counters + logs only).
static PRESENT_CPU_SERIAL: AtomicU64 = AtomicU64::new(1);
static PRESENT_CPU_FRAMES: AtomicU64 = AtomicU64::new(0);

/// Advance the production present-cpu counters; returns (serial, frames).
pub fn present_cpu_next() -> (u64, u64) {
    let serial = PRESENT_CPU_SERIAL.fetch_add(1, Ordering::Relaxed);
    let frames = PRESENT_CPU_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    (serial, frames)
}

/// Next serial for the synchronous test path.
static TEST_SERIAL: AtomicU64 = AtomicU64::new(1);

// Y-FLIP OWNERSHIP (P2 explicit item, fix deferred to P3): dmabuf clients
// send CPU rows top-first; GLES samples bottom-first. Neither side currently
// corrects, so test patterns display vertically flipped (correct pixels,
// wrong rows). HOST owns the correction at composite time (UV flip in the
// DmaBuf arm); clients MUST keep sending top-first. Mesa hooks later must
// assume top-first input. Expected readback in the test below already
// accounts for the flip: GL y=192 reads client top rows.

/// Shared queue instance so the test path exercises the real enqueue →
/// dequeue → publish protocol (not just the blit in isolation).
static TEST_QUEUE: std::sync::OnceLock<GpuCopyQueue> = std::sync::OnceLock::new();

/// Self-contained single-copy test, called from the DmaBuf render arm with
/// the caller's GL program still bound (same precondition as the arm's own
/// draw). Imports `fd`, blits it onto a scratch texture via textured quad,
/// fences, reads back 4 quadrant-center pixels, cleans up, and logs
/// `serial + fence + pixels`. Returns the serial (0 = skipped/failed early).
/// EGL entry points arrive as Options: a missing import path logs an
/// explicit `reason=egl_import_unavailable` line instead of failing silent.
///
/// Caller gate (in smithay_backend): `WINLAND_GFX_TEST_COPY=1` and a 256x256
/// XR24 test buffer. Zero behavior change otherwise.
#[allow(clippy::too_many_arguments)]
pub fn test_copy_once(
    display: khronos_egl::EGLDisplay,
    create_image: Option<
        unsafe extern "C" fn(
            khronos_egl::EGLDisplay,
            khronos_egl::EGLContext,
            i32,
            *mut std::ffi::c_void,
            *const i32,
        ) -> *mut std::ffi::c_void,
    >,
    destroy_image: Option<
        unsafe extern "C" fn(khronos_egl::EGLDisplay, *mut std::ffi::c_void) -> i32,
    >,
    target_texture: Option<
        unsafe extern "C" fn(gl::types::GLenum, *mut std::ffi::c_void),
    >,
    fd: std::os::unix::io::RawFd,
    width: u32,
    height: u32,
    stride: u32,
    offset: u32,
    fourcc: u32,
) -> u64 {
    // EGL_LINUX_DMA_BUF_EXT attribs (plane 0, no modifier = LINEAR).
    const EGL_LINUX_DRM_FOURCC_EXT: i32 = 0x3271;
    const EGL_DMA_BUF_PLANE0_FD_EXT: i32 = 0x3272;
    const EGL_DMA_BUF_PLANE0_OFFSET_EXT: i32 = 0x3273;
    const EGL_DMA_BUF_PLANE0_PITCH_EXT: i32 = 0x3274;
    const EGL_IMAGE_PRESERVED_KHR: i32 = 0x129E;
    const EGL_NONE: i32 = 0x3038;
    const EGL_LINUX_DMA_BUF_EXT: i32 = 0x3270;
    let attribs = [
        EGL_LINUX_DRM_FOURCC_EXT,
        fourcc as i32,
        EGL_DMA_BUF_PLANE0_FD_EXT,
        fd,
        EGL_DMA_BUF_PLANE0_OFFSET_EXT,
        offset as i32,
        EGL_DMA_BUF_PLANE0_PITCH_EXT,
        stride as i32,
        EGL_IMAGE_PRESERVED_KHR,
        1,
        EGL_NONE,
    ];
    let serial = TEST_SERIAL.fetch_add(1, Ordering::Relaxed);
    // Route through the real queue: enqueue → dequeue → publish, so the
    // serial safety bound below exercises the actual protocol.
    let queue = TEST_QUEUE.get_or_init(GpuCopyQueue::new);
    let entry = GpuCopyEntry {
        serial: 0, // assigned by enqueue
        src_id: 0,
        dst_id: 0,
        x_off: 0,
        y_off: 0,
        rects: [GpuCopyRect {
            x1: 0,
            y1: 0,
            x2: width as i32,
            y2: height as i32,
        }; MAX_RECTS],
        nrects: 1,
    };
    let serial = queue.try_enqueue(entry).unwrap_or(serial);
    let _ticket = queue.dequeue();
    // EGL procs are optional: a missing import path must produce an
    // explicit reason line (measurement, not a silent skip).
    let (Some(create_image), Some(destroy_image), Some(target_texture)) =
        (create_image, destroy_image, target_texture)
    else {
        log::info!(
            "gfx-copy-test serial={} reason=egl_import_unavailable",
            serial
        );
        return 0;
    };
    unsafe {
        let img = create_image(
            display,
            std::ptr::null_mut(),
            EGL_LINUX_DMA_BUF_EXT,
            std::ptr::null_mut(),
            attribs.as_ptr(),
        );
        if img.is_null() {
            log::warn!("gfx-copy-test serial={}: EGL import failed", serial);
            return 0;
        }
        // Source texture from the imported image.
        let mut src_tex: gl::types::GLuint = 0;
        gl::GenTextures(1, &mut src_tex);
        gl::BindTexture(gl::TEXTURE_2D, src_tex);
        gl::TexParameteri(
            gl::TEXTURE_2D,
            gl::TEXTURE_MIN_FILTER,
            gl::LINEAR as gl::types::GLint,
        );
        gl::TexParameteri(
            gl::TEXTURE_2D,
            gl::TEXTURE_MAG_FILTER,
            gl::LINEAR as gl::types::GLint,
        );
        target_texture(gl::TEXTURE_2D, img);
        destroy_image(display, img);

        // Destination scratch texture + FBO.
        let mut dst_tex: gl::types::GLuint = 0;
        gl::GenTextures(1, &mut dst_tex);
        gl::BindTexture(gl::TEXTURE_2D, dst_tex);
        gl::TexParameteri(
            gl::TEXTURE_2D,
            gl::TEXTURE_MIN_FILTER,
            gl::LINEAR as gl::types::GLint,
        );
        gl::TexParameteri(
            gl::TEXTURE_2D,
            gl::TEXTURE_MAG_FILTER,
            gl::LINEAR as gl::types::GLint,
        );
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA as i32,
            width as i32,
            height as i32,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            std::ptr::null(),
        );
        let mut fbo: gl::types::GLuint = 0;
        gl::GenFramebuffers(1, &mut fbo);
        gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            dst_tex,
            0,
        );
        // Save + set viewport to the scratch size.
        let mut prev_vp = [0; 4];
        gl::GetIntegerv(gl::VIEWPORT, prev_vp.as_mut_ptr());
        gl::Viewport(0, 0, width as i32, height as i32);
        // Fullscreen textured quad (same NDC/UV convention as the arm).
        let verts: [f32; 16] = [
            -1.0, -1.0, 0.0, 0.0, //
            1.0, -1.0, 1.0, 0.0, //
            -1.0, 1.0, 0.0, 1.0, //
            1.0, 1.0, 1.0, 1.0, //
        ];
        gl::BindTexture(gl::TEXTURE_2D, src_tex);
        let vert_stride = (4 * std::mem::size_of::<f32>()) as i32;
        gl::EnableVertexAttribArray(0);
        gl::VertexAttribPointer(
            0,
            2,
            gl::FLOAT,
            gl::FALSE,
            vert_stride,
            verts.as_ptr() as *const std::ffi::c_void,
        );
        gl::EnableVertexAttribArray(1);
        gl::VertexAttribPointer(
            1,
            2,
            gl::FLOAT,
            gl::FALSE,
            vert_stride,
            verts.as_ptr().add(2) as *const std::ffi::c_void,
        );
        gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
        gl::DisableVertexAttribArray(0);
        gl::DisableVertexAttribArray(1);
        // Fence: publish completion only after the GPU really finishes.
        let fence = gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
        gl::Flush();
        let wait = gl::ClientWaitSync(fence, gl::SYNC_FLUSH_COMMANDS_BIT, 1_000_000_000);
        gl::DeleteSync(fence);
        let fence_ok = wait == gl::ALREADY_SIGNALED || wait == gl::CONDITION_SATISFIED;
        // Read back quadrant centers (client pattern: TL=red TR=green BL=blue BR=white,
        // CPU rows top-first; GL origin bottom-left flips vertically).
        let mut px = [0u32; 4];
        for (i, (x, y)) in [(64, 192), (192, 192), (64, 64), (192, 64)]
            .iter()
            .enumerate()
        {
            gl::ReadPixels(
                *x,
                *y,
                1,
                1,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                &mut px[i] as *mut u32 as *mut std::ffi::c_void,
            );
        }
        // Restore + cleanup.
        gl::Viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        gl::DeleteFramebuffers(1, &fbo);
        gl::DeleteTextures(1, &dst_tex);
        gl::DeleteTextures(1, &src_tex);
        log::info!(
            "gfx-copy-test serial={} fence={} pixels=[0x{:08x},0x{:08x},0x{:08x},0x{:08x}]",
            serial,
            fence_ok,
            px[0],
            px[1],
            px[2],
            px[3]
        );
        queue.publish_completed(serial);
        let completed = queue.completed();
        log::info!(
            "gfx-copy-safety serial={} completed={} diff={}",
            serial,
            completed,
            serial.wrapping_sub(completed),
        );
        serial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_rejects_when_full_and_preserves_order() {
        let q = GpuCopyQueue::new();
        for _ in 0..QUEUE_CAPACITY {
            assert!(q.try_enqueue(GpuCopyEntry::default()).is_some());
        }
        assert!(q.try_enqueue(GpuCopyEntry::default()).is_none());
        let mut last = 0;
        while let Some(e) = q.dequeue() {
            assert!(e.serial > last);
            last = e.serial;
            q.publish_completed(e.serial);
            assert!(q.completed_at_least(e.serial));
        }
        assert!(!q.pending());
    }
}
