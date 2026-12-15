// wlr-screencopy-unstable-v1 (minimal): full-output SHM capture only.
// No region, no damage tracking (copy_with_damage = full frame), overlay
// cursor flag ignored (cursor is already composited into the framebuffer).
// Single output (android-0). Capture plumbing (readback pre-swap) is shared
// with ext-image-copy-capture later.

#[cfg(feature = "smithay_android")]
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_shm;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::{
    Client, DataInit, DisplayHandle, New, Resource,
};

#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::AndroidSeatRuntime;

/// Capture times out (suspend / no EGL / empty composite) instead of hanging.
#[cfg(feature = "smithay_android")]
const CAPTURE_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1000);
/// Sanity cap for a single readback (64MiB >> 1080x2400x4).
#[cfg(feature = "smithay_android")]
pub(crate) const MAX_CAPTURE_BYTES: usize = 64 * 1024 * 1024;

#[cfg(feature = "smithay_android")]
pub(crate) struct MgrUserData;
#[cfg(feature = "smithay_android")]
pub(crate) struct FrameUserData;

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
struct ActiveFrame {
    frame: ZwlrScreencopyFrameV1,
    client: ClientId,
    used: bool,
    width: u32,
    height: u32,
    stride: u32,
}

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
struct PendingCapture {
    frame: ZwlrScreencopyFrameV1,
    buffer: WlBuffer,
    width: i32,
    height: i32,
    version: u32,
    with_damage: bool,
    requested_at: Instant,
}

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
pub(crate) struct ScreencopyState {
    #[allow(dead_code)]
    global: Option<GlobalId>,
    active: Vec<ActiveFrame>,
    pending: Option<PendingCapture>,
}

#[cfg(feature = "smithay_android")]
impl ScreencopyState {
    pub fn create_global<D>(display: &DisplayHandle) -> Self
    where
        D: smithay::reexports::wayland_server::GlobalDispatch<
            ZwlrScreencopyManagerV1,
            smithay::wayland::GlobalData,
        > + 'static,
    {
        let global = display.create_global::<D, ZwlrScreencopyManagerV1, _>(
            3,
            smithay::wayland::GlobalData,
        );
        log::info!("SmithayRuntime: zwlr_screencopy_manager_v1 global v3 created");
        Self {
            global: Some(global),
            active: Vec::new(),
            pending: None,
        }
    }

    fn prune_dead(&mut self) {
        self.active.retain(|a| a.frame.is_alive());
    }

    /// Size the GL side should read back (None = nothing armed).
    pub fn arm_size(&self) -> Option<(i32, i32)> {
        self.pending.as_ref().map(|p| (p.width, p.height))
    }

    fn current_size(state: &AndroidSeatRuntime) -> (i32, i32) {
        state
            .output
            .current_mode()
            .map(|m| (m.size.w, m.size.h))
            .unwrap_or((1080, 1920))
    }
}

// ── Manager bind ─────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::GlobalDispatch2<ZwlrScreencopyManagerV1, AndroidSeatRuntime>
    for smithay::wayland::GlobalData
{
    fn bind(
        &self,
        _state: &mut AndroidSeatRuntime,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        let manager: ZwlrScreencopyManagerV1 = data_init.init(resource, MgrUserData);
        log::info!(
            "SmithayRuntime: zwlr_screencopy_manager_v1 bound version={}",
            manager.version()
        );
    }
}

// ── Manager dispatch ─────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrScreencopyManagerV1, AndroidSeatRuntime> for MgrUserData {
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                Self::capture_full(state, client, data_init, frame, overlay_cursor, output);
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                output: _,
                x: _,
                y: _,
                width: _,
                height: _,
                overlay_cursor: _,
            } => {
                // Minimal scope: region capture unimplemented — explicit
                // failed, not silent success.
                let frame: ZwlrScreencopyFrameV1 = data_init.init(frame, FrameUserData);
                log::warn!("SmithayRuntime: screencopy capture_output_region unimplemented -> failed");
                frame.failed();
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

#[cfg(feature = "smithay_android")]
impl MgrUserData {
    fn capture_full(
        state: &mut AndroidSeatRuntime,
        client: &Client,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
        frame: New<ZwlrScreencopyFrameV1>,
        overlay_cursor: i32,
        output: WlOutput,
    ) {
        let (w, h) = ScreencopyState::current_size(state);
        let sc = &mut state.screencopy_state;
        sc.prune_dead();

        // Single output: accept only our own wl_output.
        let ours = smithay::output::Output::from_resource(&output).is_some();
        let frame: ZwlrScreencopyFrameV1 = data_init.init(frame, FrameUserData);
        // Authority is the FRAME's own negotiated version (not the manager's,
        // not a constant): v1/v2 frames must never see v3 events.
        let frame_version = frame.version().min(3);
        if !ours {
            log::warn!("SmithayRuntime: screencopy capture for unknown output -> failed");
            frame.failed();
            return;
        }
        // One live frame per (client, output).
        let cid = client.id();
        if sc.active.iter().any(|a| a.client == cid) {
            log::warn!("SmithayRuntime: screencopy duplicate capture for same client -> failed");
            frame.failed();
            return;
        }
        let stride = (w as u32) * 4;
        // overlay_cursor is baked into our framebuffer already; the flag is
        // accepted and logged, cursor always included (documented limit).
        if overlay_cursor == 0 {
            log::info!("SmithayRuntime: screencopy overlay_cursor=0 requested, cursor still included (baked in)");
        }
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride);
        if frame_version >= 3 {
            frame.buffer_done();
        }
        log::info!(
            "SmithayRuntime: screencopy capture_output {}x{} stride={} (shm Xrgb8888)",
            w, h, stride
        );
        sc.active.push(ActiveFrame {
            frame,
            client: cid,
            used: false,
            width: w as u32,
            height: h as u32,
            stride,
        });
    }
}

// ── Frame dispatch ───────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrScreencopyFrameV1, AndroidSeatRuntime> for FrameUserData {
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        _client: &Client,
        resource: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => {
                Self::begin_copy(state, resource, buffer, false);
            }
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                // No damage tracking (minimal): full frame + full-rect damage.
                Self::begin_copy(state, resource, buffer, true);
            }
            zwlr_screencopy_frame_v1::Request::Destroy => {
                let id = resource.id();
                state
                    .screencopy_state
                    .active
                    .retain(|a| a.frame.is_alive() && a.frame.id() != id);
            }
            _ => {}
        }
    }
}

#[cfg(feature = "smithay_android")]
impl FrameUserData {
    fn begin_copy(
        state: &mut AndroidSeatRuntime,
        frame: &ZwlrScreencopyFrameV1,
        buffer: WlBuffer,
        with_damage: bool,
    ) {
        let id = frame.id();
        let pos = state
            .screencopy_state
            .active
            .iter()
            .position(|a| a.frame.is_alive() && a.frame.id() == id);
        let Some(pos) = pos else {
            log::warn!("SmithayRuntime: screencopy copy on unknown/destroyed frame");
            return;
        };
        if state.screencopy_state.active[pos].used {
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::AlreadyUsed as u32,
                "frame already used for copy".to_string(),
            );
            return;
        }
        let (aw, ah, astride) = {
            let a = &state.screencopy_state.active[pos];
            (a.width, a.height, a.stride)
        };
        // Strict validation: fatal protocol error on mismatch (client bug),
        // mirroring wlroots invalid_buffer.
        let info = match smithay::wayland::shm::with_buffer_contents(&buffer, |_, _, data| {
            (data.format, data.width, data.height, data.stride, data.offset)
        }) {
            Ok(info) => info,
            Err(_) => {
                frame.post_error(
                    zwlr_screencopy_frame_v1::Error::InvalidBuffer as u32,
                    "copy buffer is not a wl_shm buffer".to_string(),
                );
                return;
            }
        };
        let (format, bw, bh, bstride, boffset) = info;
        if format != wl_shm::Format::Xrgb8888
            || bw != aw as i32
            || bh != ah as i32
            || bstride != astride as i32
            || boffset != 0
        {
            log::warn!(
                "SmithayRuntime: screencopy invalid buffer fmt={:?} {}x{} stride={} off={} (want Xrgb8888 {}x{} stride={} off=0)",
                format, bw, bh, bstride, boffset, aw, ah, astride
            );
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::InvalidBuffer as u32,
                "buffer size/format/stride mismatch".to_string(),
            );
            return;
        }
        state.screencopy_state.active[pos].used = true;
        state.screencopy_state.pending = Some(PendingCapture {
            frame: frame.clone(),
            buffer,
            width: aw as i32,
            height: ah as i32,
            version: frame.version(),
            with_damage,
            requested_at: Instant::now(),
        });
        // Force a fresh composite so the readback sees the current desktop.
        crate::android::backend::wayland::engine_timing::note_commit();
        log::info!(
            "SmithayRuntime: screencopy copy accepted {}x{} (damage={})",
            aw, ah, with_damage
        );
    }
}

// ── Completion (called from the compositor loop, same thread) ────────────────

/// Push a successfully captured frame to the Android clipboard pipeline
/// (screenshot → ClipData). Runs on the compositor thread at `ready` time:
/// pixels cross JNI once per screenshot (not streamed), Kotlin PNG-encodes
/// and publishes on the UI thread. Text/uri-list paths untouched.
#[cfg(feature = "smithay_android")]
static NATIVE_BRIDGE_CLASS: std::sync::OnceLock<jni::objects::GlobalRef> =
    std::sync::OnceLock::new();

/// Cache NativeBridge's class from a Java-attached thread (init path).
/// FindClass from an attached NATIVE thread uses the system loader and
/// cannot see app classes (ClassNotFoundException) — so the lookup must
/// happen here once, never on the compositor thread.
#[cfg(feature = "smithay_android")]
pub(crate) fn cache_native_bridge_class(env: &mut jni::JNIEnv) {
    match env.find_class("com/winland/server/NativeBridge") {
        Ok(cls) => match env.new_global_ref(cls) {
            Ok(g) => {
                let _ = NATIVE_BRIDGE_CLASS.set(g);
                log::info!("[DD_DC] shot-cb cached NativeBridge class");
            }
            Err(e) => log::warn!("[DD_DC] shot-cb global ref failed: {}", e),
        },
        Err(e) => log::warn!("[DD_DC] shot-cb find_class failed: {}", e),
    }
}

#[cfg(feature = "smithay_android")]
fn notify_screenshot_rgba(pixels: &[u8], w: i32, h: i32) {
    use jni::objects::JValue;
    log::info!("[DD_DC] shot-cb enter bytes={} {}x{}", pixels.len(), w, h);
    let Some(vm) = crate::java_vm() else {
        log::warn!("[DD_DC] shot-cb no JVM, dropping");
        return;
    };
    crate::android::utils::ndk::run_in_jvm(
        |env| {
            // Never let a pending Java exception escape: it would abort the
            // process on the next JNI call. Clear before every early return.
            let clear_pending = |env: &mut jni::JNIEnv| {
                if let Ok(true) = env.exception_check() {
                    let _ = env.exception_clear();
                }
            };
            let bytes = match env.byte_array_from_slice(pixels) {
                Ok(a) => a,
                Err(e) => {
                    log::warn!("Screencopy: screenshot JNI array failed: {}", e);
                    clear_pending(env);
                    return;
                }
            };
            log::info!("[DD_DC] shot-cb jbyteArray ok");
            let Some(cls) = NATIVE_BRIDGE_CLASS.get() else {
                log::warn!("[DD_DC] shot-cb class not cached, dropping");
                clear_pending(env);
                return;
            };
            if let Err(e) = env.call_static_method(
                cls,
                "onScreenshotCaptured",
                "([BII)V",
                &[
                    JValue::from(&bytes),
                    JValue::from(w),
                    JValue::from(h),
                ],
            ) {
                log::warn!("Screencopy: onScreenshotCaptured call failed: {}", e);
            }
            clear_pending(env);
            log::info!("[DD_DC] shot-cb exit");
        },
        vm,
    );
}

/// Write `pixels` (RGBA top-down as read by glReadPixels... note: GL origin
/// is bottom-left, handled here) into the client's SHM buffer and emit
/// ready/failed. `pixels=None` means no composite ran this spin: keep waiting
/// until CAPTURE_TIMEOUT, then fail (suspend / no EGL path).
#[cfg(feature = "smithay_android")]
pub fn complete_capture(state: &mut AndroidSeatRuntime, pixels: Option<Vec<u8>>) {
    let Some(p) = state.screencopy_state.pending.as_ref() else {
        return;
    };
    let elapsed = p.requested_at.elapsed();
    let Some(px) = pixels else {
        if elapsed >= CAPTURE_TIMEOUT {
            let frame = state.screencopy_state.pending.take().unwrap().frame;
            log::warn!(
                "SmithayRuntime: screencopy capture timed out after {:?} (suspend/no EGL?) -> failed",
                elapsed
            );
            if frame.is_alive() {
                frame.failed();
            }
        }
        return;
    };
    let pending = state.screencopy_state.pending.take().unwrap();
    let want = (pending.width as usize) * (pending.height as usize) * 4;
    // Size changed mid-capture (rotation/resize): explicit failure.
    let (cw, ch) = ScreencopyState::current_size(state);
    if px.len() != want || cw != pending.width || ch != pending.height {
        log::warn!(
            "SmithayRuntime: screencopy size changed mid-capture (armed {}x{}, now {}x{}, px={}) -> failed",
            pending.width, pending.height, cw, ch, px.len()
        );
        if pending.frame.is_alive() {
            pending.frame.failed();
        }
        return;
    }
    if !pending.frame.is_alive() {
        return;
    }
    // RGBA bottom-up (GL) -> Xrgb8888 top-down (wl_shm): flip Y, swap R/B,
    // force alpha 255. Raw pointer writes: the pool may be mutated by the
    // client concurrently, so no shared references are created.
    let w = pending.width as usize;
    let h = pending.height as usize;
    let stride = (w * 4) as isize;
    let ok = smithay::wayland::shm::with_buffer_contents_mut(&pending.buffer, |ptr, len, data| {
        let need = (data.stride as usize) * h;
        if (data.offset as usize) + need > len || data.stride < stride as i32 {
            return false;
        }
        unsafe {
            let base = ptr.add(data.offset as usize);
            for y in 0..h {
                let src_row = (h - 1 - y) * w * 4;
                let dst_row = base.add(y * data.stride as usize);
                for x in 0..w {
                    let s = src_row + x * 4;
                    let d = x * 4;
                    // Xrgb8888 LE bytes: B, G, R, X.
                    *dst_row.add(d) = *px.get_unchecked(s + 2);
                    *dst_row.add(d + 1) = *px.get_unchecked(s + 1);
                    *dst_row.add(d + 2) = *px.get_unchecked(s);
                    *dst_row.add(d + 3) = 255;
                }
            }
        }
        true
    });
    match ok {
        Ok(true) => {
            if pending.version >= 2 && pending.with_damage {
                pending.frame.damage(0, 0, w as u32, h as u32);
            }
            pending.frame.flags(zwlr_screencopy_frame_v1::Flags::empty());
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            let secs = now.as_secs();
            pending.frame.ready(
                (secs >> 32) as u32,
                (secs & 0xFFFF_FFFF) as u32,
                now.subsec_nanos(),
            );
            // Screenshot → Android clipboard (event-driven): notify after
            // ready was sent to the client; protocol order unchanged.
            // Bitmap.ARGB_8888 (LE int) consumes the framebuffer's native
            // [B,G,R] order as-is: flip Y + force alpha only, NO R/B swap.
            // (The swap belongs to the PNG/grim path, whose byte order is
            // [R,G,B] — copying it here turned teal into gold.)
            // Transient 2x buffer, dropped after the JNI copy.
            let wu = w as usize;
            let hu = h as usize;
            let mut top = vec![0u8; wu * hu * 4];
            for y in 0..hu {
                let s = (hu - 1 - y) * wu * 4;
                let d = y * wu * 4;
                for x in 0..wu {
                    top[d + x * 4] = px[s + x * 4];
                    top[d + x * 4 + 1] = px[s + x * 4 + 1];
                    top[d + x * 4 + 2] = px[s + x * 4 + 2];
                    top[d + x * 4 + 3] = 255;
                }
            }
            notify_screenshot_rgba(&top, w as i32, h as i32);
            log::info!(
                "SmithayRuntime: screencopy ready {}x{} ({} bytes, {:?})",
                w, h, want, elapsed
            );
        }
        _ => {
            log::warn!("SmithayRuntime: screencopy shm write failed -> failed");
            if pending.frame.is_alive() {
                pending.frame.failed();
            }
        }
    }
    // `px` drops here: no intermediate heap copy is retained (memory bound).
}
