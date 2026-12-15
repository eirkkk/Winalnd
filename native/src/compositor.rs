use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::sync::mpsc;
use std::path::Path;
use std::fs;
use std::os::unix::fs::FileTypeExt;

use crate::android::backend::smithay_backend::{AndroidSmithayState, flush_deferred_composite, render_background_tick, RenderItem};
use crate::android::backend::wayland::input::{InputRouter, RoutedInputEvent};
use crate::android::backend::wayland::seat::WinlandInputMode;
use crate::android::command_channel::{JniCommand, set_command_tx};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::Resource;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::data_device::set_data_device_selection;

struct CompositorRuntime {
    running: Arc<AtomicBool>,
    worker: JoinHandle<()>,
}

static RUNTIME: Mutex<Option<Box<CompositorRuntime>>> = Mutex::new(None);

fn is_wayland_socket_published(socket_dir: &Path, socket_name: &str) -> bool {
    let socket_path = socket_dir.join(socket_name);
    match fs::metadata(&socket_path) {
        Ok(metadata) => metadata.file_type().is_socket(),
        Err(_) => false,
    }
}

pub fn spawn(distro_id: &str) -> Result<(), String> {
    let app_context = crate::android::utils::context::get_application_context();
    let data_dir = app_context.data_dir.to_string_lossy().to_string();
    let socket_dir = app_context.data_dir.join("tmp");

    // Always update XKB config for current distro, even if compositor is already running.
    crate::android::backend::wayland::smithay_runtime::configure_xkb(&data_dir, distro_id);

    // Serialize spawn against stop (and concurrent spawns) with the
    // runtime lock. The previous lock-free pointer could use-after-free
    // or double-free when spawn/stop raced on JNI threads.
    let mut startup_guard = RUNTIME
        .lock()
        .map_err(|_| "Compositor: runtime lock poisoned".to_string())?;
    if let Some(runtime) = startup_guard.as_ref() {
        if runtime.worker.is_finished() {
            log::warn!("Compositor: thread is dead, clearing stale runtime");
            *startup_guard = None;
        } else {
            log::info!("Compositor: runtime already running (xkb updated for distro={})", distro_id);
            return Ok(());
        }
    }

    let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<JniCommand>();
    set_command_tx(cmd_tx);

    crate::android::backend::wayland::bind::bind_socket(socket_dir.to_string_lossy().as_ref());

    let running = Arc::new(AtomicBool::new(true));
    let thread_running = Arc::clone(&running);
    let thread_socket_dir = socket_dir.clone();
    let (startup_tx, startup_rx) = mpsc::channel::<Result<(), String>>();
    let (render_tx, render_rx) = crossbeam_channel::bounded::<Vec<RenderItem>>(4);

    let worker = thread::spawn(move || {
        // P1 gfx capability probe (lorie testCapabilities): own EGL display,
        // publishes GPU_PATH/legacy flags before any client connects.
        crate::android::gfx::probe::init_global();
        let mut wayland_server = match crate::android::backend::wayland::smithay_runtime::WaylandServer::bind(
            &thread_socket_dir,
            render_tx,
        ) {
            Ok(server) => {
                if !is_wayland_socket_published(&thread_socket_dir, server.socket_name()) {
                    let _ = startup_tx.send(Err(format!(
                        "Compositor: bind returned success but socket is missing at {}/{}",
                        thread_socket_dir.display(),
                        server.socket_name()
                    )));
                    return;
                }
                let _ = startup_tx.send(Ok(()));
                log::info!(
                    "Compositor: published Wayland socket {} in {}",
                    server.socket_name(),
                    thread_socket_dir.display()
                );
                Some(server)
            }
            Err(error) => {
                let _ = startup_tx.send(Err(format!(
                    "Compositor: failed to publish Wayland socket in {}: {}",
                    thread_socket_dir.display(),
                    error
                )));
                log::error!(
                    "Compositor: failed to publish Wayland socket in {}: {}",
                    thread_socket_dir.display(),
                    error
                );
                return;
            }
        };

        let mut backend_state = AndroidSmithayState::new();
        let mut input_router = InputRouter::default();
        // One-shot touch-mapping trace after every surface change (rotation):
        // logs raw/adjusted/surface/offsets/scale for the next tap so a
        // systematic landscape offset can be diagnosed from logcat.
        let mut trace_next_touch = true;
        let mut last_stats_print = Instant::now();
        // Idle frame-skip state: render on content/input activity, else a
        // 500ms heartbeat (cursor blink/animations stay alive, steppy).
        let mut last_commits = crate::android::backend::wayland::engine_timing::commit_count();
        let mut last_render = Instant::now();
        // Speed experiment, adaptive gating (TEMPORARY): uncap the loop
        // pace only while commits/commands are FRESH (100ms holdover):
        // the loop spins faster than commits arrive, so per-spin equality
        // flaps without a holdover. Idle falls back to the display-rate
        // cap (no 500Hz idle spin).
        let mut last_uncap_commits = crate::android::backend::wayland::engine_timing::commit_count();
        let mut last_uncap_active = Instant::now();
        log::info!("Compositor: runtime loop started");

        while thread_running.load(Ordering::Relaxed) {
            let loop_start = Instant::now();
            let mut commands_this_spin = 0u32;
            while let Ok(cmd) = cmd_rx.try_recv() {
                commands_this_spin += 1;
                match cmd {
                    JniCommand::TouchInput { action, id, x, y } => {
                        if trace_next_touch && (action == 0 || action == 5) && id != -1 {
                            trace_next_touch = false;
                            log::info!(
                                "TouchMap: raw=({:.0},{:.0}) off=({},{}) surf={}x{} scale={}",
                                x, y,
                                backend_state.x_offset, backend_state.y_offset,
                                backend_state.surface_size.0, backend_state.surface_size.1,
                                backend_state.current_scale,
                            );
                        }
                        // MOUSE_POINTER_ID (-1): BT mouse click, bypass route_touch in Mouse mode.
                        if id == -1 {
                            if let Some(server) = wayland_server.as_mut() {
                                if server.runtime.current_input_mode != WinlandInputMode::Mouse {
                                    continue;
                                }
                                let x_offset = backend_state.x_offset as f32;
                                let y_offset = backend_state.y_offset as f32;
                                let adjusted_x = (x - x_offset).max(0.0);
                                let adjusted_y = (y - y_offset).max(0.0);
                                let logical_w = backend_state.surface_size.0;
                                let logical_h = backend_state.surface_size.1;
                                let point = crate::android::backend::wayland::input::TouchPoint {
                                    x: adjusted_x, y: adjusted_y,
                                    x_norm: if logical_w > 0 { (adjusted_x / logical_w as f32).clamp(0.0, 1.0) } else { 0.0 },
                                    y_norm: if logical_h > 0 { (adjusted_y / logical_h as f32).clamp(0.0, 1.0) } else { 0.0 },
                                };
                                let event = match action {
                                    0 | 5 => RoutedInputEvent::TouchDown { id: 0, point },
                                    2 => RoutedInputEvent::TouchMove { id: 0, point },
                                    1 | 6 => RoutedInputEvent::TouchUp { id: 0 },
                                    3 => RoutedInputEvent::TouchCancel { id: 0 },
                                    _ => continue,
                                };
                                server.runtime.inject_routed_event(&event);
                                crate::android::backend::wayland::seat_injector::record_injection(&event);
                            }
                            continue;
                        }

                        let x_offset = backend_state.x_offset as f32;
                        let y_offset = backend_state.y_offset as f32;
                        let adjusted_x = (x - x_offset).max(0.0);
                        let adjusted_y = (y - y_offset).max(0.0);
                        let logical_w = backend_state.surface_size.0;
                        let logical_h = backend_state.surface_size.1;

                        if let Some(server) = wayland_server.as_mut() {
                            if server.runtime.current_input_mode == WinlandInputMode::Trackpad {
                                // Trackpad mode: bypass InputRouter entirely.
                                // Construct RoutedInputEvent directly so the trackpad
                                // anchor lifecycle (down→anchor, move→delta, up→clear)
                                // is never disrupted by InputRouter state.
                                let point = crate::android::backend::wayland::input::TouchPoint {
                                    x: adjusted_x, y: adjusted_y,
                                    x_norm: if logical_w > 0 { (adjusted_x / logical_w as f32).clamp(0.0, 1.0) } else { 0.0 },
                                    y_norm: if logical_h > 0 { (adjusted_y / logical_h as f32).clamp(0.0, 1.0) } else { 0.0 },
                                };
                                let event = match action {
                                    0 | 5 => RoutedInputEvent::TouchDown { id, point },
                                    2 => RoutedInputEvent::TouchMove { id, point },
                                    1 | 6 => RoutedInputEvent::TouchUp { id },
                                    3 => RoutedInputEvent::TouchCancel { id },
                                    // Unknown action: skip this event, never
                                    // kill the whole compositor thread.
                                    _ => continue,
                                };
                                server.runtime.inject_routed_event(&event);
                                crate::android::backend::wayland::seat_injector::record_injection(&event);
                            } else {
                                // Touch / Mouse mode: use InputRouter for gesture
                                // detection, multi-touch scroll, etc.
                                let events = input_router.route_touch(action, id, adjusted_x, adjusted_y, logical_w, logical_h);
                                for event in &events {
                                    server.runtime.inject_routed_event(event);
                                    crate::android::backend::wayland::seat_injector::record_injection(event);
                                }
                            }
                        }
                    }
                    JniCommand::KeyInput { keycode, is_down } => {
                        let event = input_router.route_key(keycode, is_down);
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.inject_routed_event(&event);
                            crate::android::backend::wayland::seat_injector::record_injection(&event);
                        }
                    }
                    JniCommand::TextInput { text } => {
                        let event = RoutedInputEvent::TextCommit { text };
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.inject_routed_event(&event);
                            crate::android::backend::wayland::seat_injector::record_injection(&event);
                        }
                    }
                    JniCommand::ShutdownCompositor { response } => {
                        thread_running.store(false, Ordering::Relaxed);
                        let _ = response.send(());
                    }
                    JniCommand::SetInputMode { mode } => {
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.set_input_mode(WinlandInputMode::from_bits(mode));
                        }
                    }
                    JniCommand::RelativeMotion { dx, dy, time } => {
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.inject_trackpad_relative(dx, dy, time);
                        }
                    }
                    JniCommand::MousePosition { x, y, time } => {
                        if let Some(server) = wayland_server.as_mut() {
                            let adjusted_x = (x - backend_state.x_offset as f32).max(0.0);
                            let adjusted_y = (y - backend_state.y_offset as f32).max(0.0);
                            server.runtime.inject_mouse_position(adjusted_x, adjusted_y, time);
                        }
                    }
                    JniCommand::MouseClick { action, x, y, button } => {
                        if let Some(server) = wayland_server.as_mut() {
                            if server.runtime.current_input_mode != WinlandInputMode::Mouse {
                                continue;
                            }
                            let x_offset = backend_state.x_offset as f32;
                            let y_offset = backend_state.y_offset as f32;
                            let adjusted_x = (x - x_offset).max(0.0);
                            let adjusted_y = (y - y_offset).max(0.0);
                            let logical_w = backend_state.surface_size.0;
                            let logical_h = backend_state.surface_size.1;
                            let point = crate::android::backend::wayland::input::TouchPoint {
                                x: adjusted_x, y: adjusted_y,
                                x_norm: if logical_w > 0 { (adjusted_x / logical_w as f32).clamp(0.0, 1.0) } else { 0.0 },
                                y_norm: if logical_h > 0 { (adjusted_y / logical_h as f32).clamp(0.0, 1.0) } else { 0.0 },
                            };
                            let event: RoutedInputEvent = match action {
                                0 | 5 if button == 0x111 => RoutedInputEvent::TouchRightClick { id: 0, point },
                                0 | 5 if button == 0x112 => RoutedInputEvent::TouchMiddleClick { id: 0, point },
                                0 | 5 => RoutedInputEvent::TouchDown { id: 0, point },
                                2 => RoutedInputEvent::TouchMove { id: 0, point },
                                1 | 6 => RoutedInputEvent::TouchUp { id: 0 },
                                3 => RoutedInputEvent::TouchCancel { id: 0 },
                                _ => continue,
                            };
                            server.runtime.inject_routed_event(&event);
                            crate::android::backend::wayland::seat_injector::record_injection(&event);
                        }
                    }
                    JniCommand::TrackpadClick { state, button, time } => {
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.inject_trackpad_click(state, button, time);
                        }
                    }
                    JniCommand::SetRelativeSensitivity { value } => {
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.relative_sensitivity = value;
                        }
                    }
                    JniCommand::SurfaceChanged { width, height, physical_width_mm, physical_height_mm } => {
                        // If the user has requested a specific resolution (via Dashboard),
                        // persist it through Android lifecycle surface recreations.
                        // Otherwise, use the native dimensions from surfaceChanged.
                        // Orientation guard: a stale requested_resolution from
                        // the other orientation would silently discard the
                        // real rotation (output stuck landscape-in-portrait
                        // until restart). Drop the override on conflict.
                        if let Some(req) = backend_state.requested_resolution {
                            let req_land = req.0 > req.1;
                            let live_land = width > height;
                            if req_land != live_land {
                                log::warn!(
                                    "Compositor: dropping stale requested_resolution {:?} (live surface {}x{} opposite orientation)",
                                    req, width, height
                                );
                                backend_state.requested_resolution = None;
                            }
                        }
                        let effective_size = backend_state.requested_resolution.unwrap_or((width, height));
                        backend_state.surface_size = effective_size;
                        backend_state.x_offset = 0;
                        backend_state.y_offset = 0;
                        if physical_width_mm > 0 && physical_height_mm > 0 {
                            backend_state.physical_size_mm = (physical_width_mm.max(1), physical_height_mm.max(1));
                        }
                        if effective_size.0 > 0 && effective_size.1 > 0 {
                            // Re-apply user-requested scale if set (survives lifecycle).
                            if let Some(saved_scale) = backend_state.requested_scale {
                                crate::android::command_channel::set_scale(saved_scale);
                            }
                            let scale = crate::android::command_channel::get_scale();
                            backend_state.current_scale = scale;
                            if let Some(server) = wayland_server.as_mut() {
                                let (actual_w, actual_h, _) = server.runtime.update_output_mode(effective_size.0, effective_size.1, None);
                                backend_state.surface_size = (actual_w, actual_h);
                                let ok = crate::android::backend::smithay_backend::resize_native_surface(
                                    &mut backend_state,
                                    actual_w,
                                    actual_h,
                                );
                                if !ok {
                                    backend_state.surface_size = backend_state.native_window_size;
                                    if backend_state.surface_size.0 <= 0 {
                                        backend_state.surface_size = effective_size;
                                    }
                                    let (gw, gh) = backend_state.surface_size;
                                    server.runtime.update_output_mode(gw, gh, None);
                                    crate::android::backend::wayland::output_management::OutputManagementState::broadcast_output_state(
                                        &mut server.runtime,
                                    );
                                    log::warn!(
                                        "Compositor: SurfaceChanged resize to {}x{} failed, reverted to {}x{}",
                                        actual_w, actual_h,
                                        backend_state.surface_size.0, backend_state.surface_size.1,
                                    );
                                }
                            }
                            crate::android::command_channel::set_physical_size(backend_state.physical_size_mm.0, backend_state.physical_size_mm.1);
                        }
                        // Rotation/resize invalidates in-flight touches: a finger
                        // down in portrait must not produce a click at stale
                        // coordinates (or ghost multi-touch) in landscape.
                        input_router.clear();
                        trace_next_touch = true;
                    }
                    JniCommand::BindNativeWindow { native_window, response } => {
                        let ptr = native_window.0 as *mut ndk_sys::ANativeWindow;
                        let result = crate::android::backend::smithay_backend::bind_native_window(&mut backend_state, ptr);
                        if result.is_ok() {
                            if let Some(server) = wayland_server.as_mut() {
                                server.runtime.apply_forced_focus("resume");
                                server.runtime.render_all();
                            }
                        }
                        let _ = response.send(result);
                    }
                    JniCommand::ReleaseNativeWindow { response } => {
                        crate::android::backend::smithay_backend::release_native_window(&mut backend_state);
                        let _ = response.send(());
                    }
                    JniCommand::SetScrollSensitivity { value } => {
                        backend_state.scroll_sensitivity = value.clamp(0.1, 5.0);
                    }
                    JniCommand::SetRefreshRate { value } => {
                        backend_state.refresh_rate = value.clamp(30.0, 240.0);
                    }
                    JniCommand::SetPhysicalSize { width_mm, height_mm } => {
                        backend_state.physical_size_mm = (width_mm.max(1), height_mm.max(1));
                    }
                    JniCommand::SetOffsets { x_offset, y_offset } => {
                        log::info!("Compositor: offsets ({}, {})", x_offset, y_offset);
                        backend_state.x_offset = x_offset.max(0);
                        backend_state.y_offset = y_offset.max(0);
                    }
                    JniCommand::EnableShm => {
                        crate::android::backend::smithay_backend::enable_shm_on_compositor(&mut backend_state);
                    }
                    JniCommand::DisableShm => {
                        backend_state.shm_enabled = false;
                        backend_state.shm_region = None;
                    }
                    JniCommand::EnableDmabuf => {
                        crate::android::backend::smithay_backend::enable_dmabuf_on_compositor(&mut backend_state);
                    }
                    JniCommand::SuspendRendering => {
                        crate::android::backend::smithay_backend::suspend_native_window(&mut backend_state);
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.clear_focused_surface();
                            server.runtime.clear_input_state();
                        }
                        input_router.clear();
                    }
                    JniCommand::ResumeRendering => {
                        // Resume was a no-op: re-arrange + reconfigure layers
                        // so a panel lost during suspend comes back without
                        // needing a hover to trigger its recommit.
                        if let Some(server) = wayland_server.as_mut() {
                            server.runtime.refresh_layers_on_resume();
                            // (T2) Delayed damage pulse: the configure above
                            // lands, but the client's ack arrives LATER while
                            // render_all() inside the refresh runs BEFORE it.
                            // Reuse the existing delayed-probe machinery so a
                            // second heal+paint happens after the ack instead
                            // of waiting for a chance pointer.motion.
                            // ~300ms, bounded by MAX_PROBE_ROUNDS; the frame
                            // itself is proven by the ResumeDiag line in
                            // fire_delayed_probe.
                            server.runtime.last_resume_at =
                                Some(std::time::Instant::now());
                            server.runtime.probe_rounds = 0;
                            server.runtime.delayed_probe_at = Some(
                                std::time::Instant::now()
                                    + std::time::Duration::from_millis(300),
                            );
                            log::info!("ResumeDiag: delayed damage pulse armed (300ms)");
                            // Resume must also heal a suspend-torn EGL surface:
                            // suspend destroys it, and without a later
                            // surface-changed event nothing recreates it, so
                            // flush spins "egl not ready" forever. Recover here.
                            if backend_state.egl_surface.is_none() {
                                let (gw, gh) = backend_state.surface_size;
                                if gw > 0 && gh > 0 {
                                    let ok = crate::android::backend::smithay_backend::resize_native_surface(
                                        &mut backend_state,
                                        gw,
                                        gh,
                                    );
                                    log::info!(
                                        "ResumeDiag: EGL surface recreate on resume {}x{} ok={}",
                                        gw,
                                        gh,
                                        ok
                                    );
                                }
                            }
                        }
                    }
                    JniCommand::SetResolution { width, height } => {
                        backend_state.requested_resolution = Some((width, height));
                        if let Some(server) = wayland_server.as_mut() {
                            let (actual_w, actual_h, _) = server.runtime.update_output_mode(width, height, None);
                            backend_state.surface_size = (actual_w, actual_h);
                            let ok = crate::android::backend::smithay_backend::resize_native_surface(
                                &mut backend_state,
                                actual_w,
                                actual_h,
                            );
                            if !ok {
                                backend_state.surface_size = backend_state.native_window_size;
                                if backend_state.surface_size.0 <= 0 {
                                    backend_state.surface_size = (actual_w, actual_h);
                                }
                                let (gw, gh) = backend_state.surface_size;
                                server.runtime.update_output_mode(gw, gh, None);
                                crate::android::backend::wayland::output_management::OutputManagementState::broadcast_output_state(
                                    &mut server.runtime,
                                );
                                log::warn!(
                                    "Compositor: SetResolution resize to {}x{} failed, reverted to {}x{}",
                                    actual_w, actual_h,
                                    backend_state.surface_size.0, backend_state.surface_size.1,
                                );
                            }
                        }
                        input_router.clear();
                        trace_next_touch = true;
                    }
                    JniCommand::SetScale { scale } => {
                        backend_state.requested_scale = Some(scale);
                        backend_state.current_scale = scale;
                        crate::android::command_channel::set_scale(scale);
                        let (w, h) = backend_state.surface_size;
                        if w > 0 && h > 0 {
                            if let Some(server) = wayland_server.as_mut() {
                                let (actual_w, actual_h, _) = server.runtime.update_output_mode(w, h, None);
                                backend_state.surface_size = (actual_w, actual_h);
                                let ok = crate::android::backend::smithay_backend::resize_native_surface(
                                    &mut backend_state,
                                    actual_w,
                                    actual_h,
                                );
                                if !ok {
                                    backend_state.surface_size = backend_state.native_window_size;
                                    if backend_state.surface_size.0 <= 0 {
                                        backend_state.surface_size = (actual_w, actual_h);
                                    }
                                    let (gw, gh) = backend_state.surface_size;
                                    server.runtime.update_output_mode(gw, gh, None);
                                    crate::android::backend::wayland::output_management::OutputManagementState::broadcast_output_state(
                                        &mut server.runtime,
                                    );
                                    log::warn!(
                                        "Compositor: SetScale resize to {}x{} failed, reverted to {}x{}",
                                        actual_w, actual_h,
                                        backend_state.surface_size.0, backend_state.surface_size.1,
                                    );
                                }
                            }
                        }
                    }
                    JniCommand::UpdateClipboard { text } => {
                        log::info!("[DD_DC] UpdateClipboard handler: re-setting clipboard as Compositor source len={}", text.len());
                        if let Some(server) = wayland_server.as_mut() {
                            if let Ok(mut guard) = server.runtime.clipboard_text.lock() {
                                *guard = text.clone();
                            }
                            set_data_device_selection::<crate::android::backend::wayland::seat::AndroidSeatRuntime>(
                                &server.runtime.display_handle,
                                &server.runtime.seat,
                                vec![
                                    "text/plain;charset=utf-8".to_string(),
                                    "text/plain".to_string(),
                                ],
                                text,
                            );
                        }
                    }
                    JniCommand::WaylandClipboardToAndroid { text } => {
                        crate::android::bridge_clipboard::set_clipboard_text(&text);
                    }
                    JniCommand::UpdateClipboardImage { mime, path, size } => {
                        // Single-mime offer (echo-safe: no text fallback, so
                        // new_selection can't read the path back as text).
                        // Payload IS the staged path; bytes stream on paste.
                        log::info!("[DD_DC] UpdateClipboardImage handler: offering {} size={}", mime, size);
                        if !mime.starts_with("image/") {
                            log::warn!("[DD_DC] UpdateClipboardImage non-image mime, ignoring");
                            continue;
                        }
                        let ok = std::fs::metadata(&path)
                            .map(|m| m.len() <= 64 * 1024 * 1024 && m.is_file())
                            .unwrap_or(false);
                        if !ok {
                            log::warn!("[DD_DC] UpdateClipboardImage bad/missing file, ignoring");
                            continue;
                        }
                        if let Some(server) = wayland_server.as_mut() {
                            set_data_device_selection::<crate::android::backend::wayland::seat::AndroidSeatRuntime>(
                                &server.runtime.display_handle,
                                &server.runtime.seat,
                                vec![mime],
                                path,
                            );
                        }
                    }
                    JniCommand::UriListFileReady { path, mime } => {
                        // Staged desktop file → publish (path, mime) for
                        // Kotlin polling (FileProvider ClipData). Bytes stay
                        // in cacheDir; nothing crosses JNI.
                        log::info!("[DD_DC] UriListFileReady: publishing {} ({})", path, mime);
                        crate::android::bridge_clipboard::set_clipboard_file(&path, &mime);
                    }
                    JniCommand::GetRuntimeStats { response } => {
                        let stats = crate::android::command_channel::get_runtime_stats();
                        let _ = response.send(stats);
                    }
                    JniCommand::GetSurfaceSize { response } => {
                        let _ = response.send(backend_state.surface_size);
                    }
                    JniCommand::GetScrollSensitivity { response } => {
                        let _ = response.send(backend_state.scroll_sensitivity);
                    }
                    JniCommand::GetBackendSnapshot { response } => {
                        let (sw, sh) = backend_state.surface_size;
                        let snap = format!(
                            "window_bound={}, surface={}x{}, wl_scale={:.1}, shm_enabled={}",
                            backend_state.native_window.is_some(),
                            sw, sh,
                            crate::android::command_channel::get_scale(),
                            backend_state.shm_enabled,
                        );
                        let _ = response.send(snap);
                    }
                    JniCommand::StartXwayland { display, xkb_dir, xkm_dir, runner_path, lib_path, xkbcomp_path, dri_dir, response } => {
                        let ok = if let Some(server) = wayland_server.as_mut() {
                            let base_dir = crate::android::command_channel::get_x11_socket_dir();
                            let native_lib_dir = std::path::Path::new(&lib_path)
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            server.launch_xwayland(
                                crate::android::backend::wayland::xwayland_launcher::XwaylandLaunchParams {
                                    display,
                                    base_dir,
                                    runner_path,
                                    lib_path,
                                    native_lib_dir,
                                    xkb_dir,
                                    xkm_dir,
                                    xkbcomp_path,
                                    dri_dir,
                                },
                            )
                        } else {
                            log::error!("XWayland: StartXwayland with no wayland server bound");
                            false
                        };
                        let _ = response.send(ok);
                    }
                }
            }

            if let Some(server) = wayland_server.as_mut() {
                // Check gesture timer (long-press detection)
                if let Some(event) = input_router.poll_timer() {
                    server.runtime.inject_routed_event(&event);
                    crate::android::backend::wayland::seat_injector::record_injection(&event);
                    commands_this_spin += 1;
                }

                server.pump();
                // Guest-driven output changes cannot borrow backend_state inside
                // server.pump(); apply the queued viewport here, before rendering.
                if let Some(pending_surface) = server.runtime.take_pending_backend_surface_size() {
                    // G-3: belt-and-braces positivity guard (the Apply path
                    // validates, but never trust a cross-thread queue blindly).
                    if pending_surface.0 <= 0 || pending_surface.1 <= 0 {
                        log::warn!(
                            "Compositor: dropping non-positive pending surface {}x{}",
                            pending_surface.0, pending_surface.1
                        );
                    } else {
                        // P2-4: remember pre-apply size so an EGL failure can
                        // roll the renderer back to reality (not the request).
                        let prev_surface = backend_state.surface_size;
                        backend_state.surface_size = pending_surface;
                        let ok = crate::android::backend::smithay_backend::resize_native_surface(
                            &mut backend_state,
                            pending_surface.0,
                            pending_surface.1,
                        );
                        // G-1: succeeded() was already sent for this Apply;
                        // if EGL fell back, revert to the granted size and
                        // re-broadcast the ACTUAL state so the guest re-reads
                        // and corrects instead of showing a lie until the
                        // next size event.
                        if !ok {
                            // Simpler, exact: the granted size is tracked in
                            // native_window_size (rollback writes old size).
                            backend_state.surface_size = backend_state.native_window_size;
                            if backend_state.surface_size.0 <= 0 {
                                backend_state.surface_size = prev_surface;
                            }
                            // Reset the smithay output mode to the granted size.
                            // update_output_mode broadcasts when it detects the change,
                            // but if granted==old, no broadcast happens — force one to
                            // correct the wrong-size broadcast from the Apply path.
                            let (gw, gh) = backend_state.surface_size;
                            server.runtime.update_output_mode(gw, gh, None);
                            crate::android::backend::wayland::output_management::OutputManagementState::broadcast_output_state(
                                &mut server.runtime,
                            );
                        }
                    }
                    // A guest Apply is a user scale request too: adopt it as
                    // the persisted scale so the viewport math is right even
                    // before clients recommit, and so the next SurfaceChanged
                    // re-applies THIS scale instead of clobbering it with a
                    // stale Dashboard value.
                    let guest_scale = crate::android::command_channel::get_scale().max(0.1);
                    backend_state.current_scale = guest_scale;
                    backend_state.requested_scale = Some(guest_scale);
                    // Kick one present for the applied size/scale: this drain
                    // runs inside pump() with no command counter, so without
                    // a bump the change would sit until a client recommits
                    // or the 500ms heartbeat.
                    crate::android::backend::wayland::engine_timing::note_commit();
                }
                crate::android::command_channel::set_clients_connected(server.connected_client_count() > 0);
                // Idle frame-skip: a static desktop renders at the 500ms
                // heartbeat instead of 60fps of identical SHM copies.
                // Any client commit, input command, or gesture forces fresh.
                let commits = crate::android::backend::wayland::engine_timing::commit_count();
                let heartbeat = last_render.elapsed() >= Duration::from_millis(500);
                if commits != last_commits || commands_this_spin > 0 || heartbeat {
                    server.runtime.render_all();
                    last_render = Instant::now();
                    last_commits = commits;
                }
            }
            // Screencopy: arm the pre-swap readback from the pending capture
            // (if any), then complete it with whatever this composite read.
            if let Some(server) = wayland_server.as_mut() {
                backend_state.screencopy_armed = server.runtime.screencopy_state.arm_size();
            }
            flush_deferred_composite(&mut backend_state, &render_rx);
            if let Some(server) = wayland_server.as_mut() {
                let px = backend_state.screencopy_pixels.take();
                crate::android::backend::wayland::screencopy::complete_capture(
                    &mut server.runtime,
                    px,
                );
            }
            render_background_tick(&backend_state);

            // Snapshot/diagnostics at ~2Hz, not every spin: the format!s and
            // shared-state writes below are pure overhead per iteration.
            if last_stats_print.elapsed() >= Duration::from_millis(500) {
                last_stats_print = Instant::now();
                // Update JNI diagnostics snapshot (read-only — never write cache from here)
                let (sw, sh) = crate::android::command_channel::get_surface_size();
                let cached_scale = crate::android::command_channel::get_scale();
                let snapshot = format!(
                    "window_bound={}, surface={}x{}, wl_scale={:.1}, shm_enabled={}",
                    backend_state.native_window.is_some(),
                    sw, sh,
                    cached_scale,
                    backend_state.shm_enabled,
                );
                crate::android::command_channel::set_backend_snapshot(snapshot);
                crate::android::command_channel::set_scroll_sensitivity(backend_state.scroll_sensitivity);
                crate::android::command_channel::set_physical_size(backend_state.physical_size_mm.0, backend_state.physical_size_mm.1);

                if let Some(server) = wayland_server.as_ref() {
                    let focused = server.runtime.focused_surface.as_ref()
                        .map(|s| format!("{:?}", s.id()))
                        .unwrap_or_else(|| "none".to_string());
                    let stats = format!(
                        "windows={} unmanaged={} focus={} injected={} dispatch={} focus_decision={} cursor={}",
                        server.runtime.space.elements().count(),
                        server.runtime.unmanaged_surfaces.len(),
                        focused,
                        server.runtime.injected_events,
                        server.runtime.last_seat_dispatch,
                        server.runtime.last_focus_decision,
                        server.runtime.last_cursor_mode
                    );
                    crate::android::command_channel::set_runtime_stats(stats);
                }
            }

            // Frame pacing: cap the loop at the display refresh rate instead
            // of busy-spinning (yield_now = 100% CPU core). 2ms floor keeps
            // input latency low; queued commands preserve event order anyway.
            // Speed experiment (TEMPORARY, flag-gated + adaptive): when
            // uncapped AND fresh commits/commands arrived this spin, pace
            // follows EVENTS with only the 2ms floor — no display-rate cap.
            // Otherwise (idle) keep the cap: no 500Hz idle spin. Renders
            // still happen only on commits/commands/heartbeat (gate above
            // untouched): verify no useless renders via RenderSend lines.
            // NOTE: commands_this_spin only counts JNI commands here; a
            // spin woken purely by client commits un-caps via last_uncap.
            // Holdover is RUNTIME-TUNABLE (no rebuild to compare values):
            // file WINLAND_UNCAPPED_HOLDOVER_MS containing milliseconds
            // (clamped 10..1000, default 100). Compare e.g. 50 vs 200
            // before making anything default.
            let uncapped_now = crate::android::backend::smithay_backend::loop_uncapped() && {
                let c = crate::android::backend::wayland::engine_timing::commit_count();
                if c != last_uncap_commits || commands_this_spin > 0 {
                    last_uncap_commits = c;
                    last_uncap_active = std::time::Instant::now();
                }
                last_uncap_active.elapsed()
                    < crate::android::backend::smithay_backend::uncap_holdover()
            };
            let period = if uncapped_now {
                Duration::from_millis(2)
            } else {
                Duration::from_secs_f32(1.0 / backend_state.refresh_rate.clamp(30.0, 240.0))
            };
            let elapsed = loop_start.elapsed();
            if elapsed < period {
                thread::sleep((period - elapsed).max(Duration::from_millis(2)));
            }
        }
        log::info!("Compositor: runtime loop stopped");
    });

    // Drop the runtime lock BEFORE the blocking startup wait: holding it
    // across recv_timeout stalls a concurrent stop() (same mutex) for the
    // full 10s. Re-lock only to publish on success — and refuse to publish
    // if a stop() already signalled shutdown while we waited.
    drop(startup_guard);

    match startup_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            running.store(false, Ordering::Relaxed);
            let _ = worker.join();
            return Err(error);
        }
        Err(error) => {
            running.store(false, Ordering::Relaxed);
            let _ = worker.join();
            return Err(format!(
                "Compositor startup timed out before publishing socket: {error}"
            ));
        }
    }

    log::info!("Compositor: initialized");
    let mut startup_guard = RUNTIME
        .lock()
        .map_err(|_| "Compositor: runtime lock poisoned".to_string())?;
    if !running.load(Ordering::Relaxed) {
        // A stop() ran while we waited (it signalled via ShutdownCompositor
        // through the shared channel). Do not publish a dying runtime.
        drop(startup_guard);
        let _ = worker.join();
        return Err("Compositor: stopped while starting".to_string());
    }
    if let Some(runtime) = startup_guard.as_ref() {
        if !runtime.worker.is_finished() {
            // Another spawn won the race while we waited; retire ours.
            drop(startup_guard);
            running.store(false, Ordering::Relaxed);
            let _ = worker.join();
            log::info!("Compositor: duplicate spawn retired");
            return Ok(());
        }
    }
    *startup_guard = Some(Box::new(CompositorRuntime { running, worker }));
    Ok(())
}

pub fn stop() {
    let runtime = match RUNTIME.lock().ok().and_then(|mut guard| guard.take()) {
        Some(runtime) => runtime,
        None => return,
    };

    // Signal exit FIRST so the loop drains even if the channel is dead;
    // the flag is the only shutdown path a stuck pump still honors.
    runtime.running.store(false, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    if crate::android::command_channel::send_command(JniCommand::ShutdownCompositor { response: tx }) {
        let _ = rx.recv_timeout(Duration::from_secs(5));
    } else {
        log::warn!("Compositor: shutdown command not delivered (channel dead)");
    }

    // Bounded join: never hang the caller (often a JNI/service thread).
    // If the worker is wedged, detach it and report instead of ANR.
    let deadline = Instant::now() + Duration::from_secs(6);
    while !runtime.worker.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    let CompositorRuntime { running: _, worker } = *runtime;
    if worker.is_finished() {
        let _ = worker.join();
        log::info!("Compositor: stopped and cleaned up");
    } else {
        log::error!("Compositor: worker did not exit in time; detaching to avoid hang");
        std::mem::forget(worker);
    }
}

#[cfg(all(test, feature = "smithay_android"))]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use super::CompositorRuntime;

    // Helper: a standalone slot with the same type as the global RUNTIME.
    fn fresh_runtime_slot() -> Mutex<Option<Box<CompositorRuntime>>> {
        Mutex::new(None)
    }

    fn dummy_runtime() -> Box<CompositorRuntime> {
        Box::new(CompositorRuntime {
            running: Arc::new(AtomicBool::new(true)),
            worker: thread::spawn(|| {}),
        })
    }

    fn shutdown(runtime: Box<CompositorRuntime>) {
        runtime.running.store(false, Ordering::Relaxed);
        let _ = runtime.worker.join();
    }

    #[test]
    fn starts_empty() {
        let slot = fresh_runtime_slot();
        assert!(slot.lock().unwrap().is_none());
    }

    #[test]
    fn store_and_take() {
        let slot = fresh_runtime_slot();
        *slot.lock().unwrap() = Some(dummy_runtime());
        assert!(slot.lock().unwrap().is_some());

        let taken = slot.lock().unwrap().take();
        assert!(taken.is_some());
        assert!(slot.lock().unwrap().is_none());
        shutdown(taken.unwrap());
    }

    #[test]
    fn take_on_empty_returns_none() {
        let slot = fresh_runtime_slot();
        assert!(slot.lock().unwrap().take().is_none());
        assert!(slot.lock().unwrap().take().is_none());
    }

    #[test]
    fn overwrite_replaces_previous() {
        let slot = fresh_runtime_slot();
        *slot.lock().unwrap() = Some(dummy_runtime());
        let old = slot.lock().unwrap().replace(dummy_runtime());
        assert!(old.is_some());
        assert!(slot.lock().unwrap().is_some());
        shutdown(old.unwrap());
        shutdown(slot.lock().unwrap().take().unwrap());
    }

    #[test]
    fn take_leaves_slot_empty() {
        let slot = fresh_runtime_slot();
        *slot.lock().unwrap() = Some(dummy_runtime());
        shutdown(slot.lock().unwrap().take().unwrap());
        assert!(slot.lock().unwrap().is_none());
    }
}
