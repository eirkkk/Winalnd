#[cfg(feature = "smithay_android")]
use std::io::Read;
#[cfg(feature = "smithay_android")]
use smithay::desktop::Window;
#[cfg(feature = "smithay_android")]
use smithay::utils::SERIAL_COUNTER;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::SelectionTarget;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::data_device::{
    request_data_device_client_selection, set_data_device_selection,
};
#[cfg(feature = "smithay_android")]
use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
#[cfg(feature = "smithay_android")]
use smithay::xwayland::X11Wm;
#[cfg(feature = "smithay_android")]
use smithay::xwayland::XWaylandClientData;
#[cfg(feature = "smithay_android")]
use smithay::xwayland::XwmHandler;
#[cfg(feature = "smithay_android")]
use smithay::xwayland::xwm::{WmWindowType, XwmId, ResizeEdge, Reorder, WmWindowProperty, X11Surface};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

/// Outstanding X11→Wayland clipboard reader threads (spawned thread + its
/// inner blocking reader). Caps leak from hung X clients that never close
/// their selection fd: beyond the cap new selections are dropped with a
/// warn instead of spawning unbounded threads.
#[cfg(feature = "smithay_android")]
static CLIPBOARD_READERS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "smithay_android")]
const MAX_CLIPBOARD_READERS: usize = 8;
/// Max seconds to wait for an X client to deliver clipboard bytes.
#[cfg(feature = "smithay_android")]
const CLIPBOARD_READ_TIMEOUT_SECS: u64 = 5;
/// Max clipboard bytes accepted (binary/image pastes are text-only here).
#[cfg(feature = "smithay_android")]
const MAX_CLIPBOARD_BYTES: u64 = 1024 * 1024;

#[cfg(feature = "smithay_android")]
impl AndroidSeatRuntime {
    /// Drop every X11 window after server death/restart (teardown path).
    /// Without this, dead wl keys linger in wl_to_window (focus/manipulate
    /// hit stale entries) and frozen buffers keep rendering with no live
    /// client behind them — taps pass through visible-but-dead pixels.
    /// Mirrors unmapped_window/destroyed_window but needs no XWM (gone).
    /// Single unified helper: all three teardown paths (drop_all,
    /// disconnected, server teardown) must converge here so pending maps,
    /// pings, grabs and focus never diverge.
    pub(crate) fn drop_all_x11_windows(&mut self, reason: &str) {
        let dead: Vec<WlSurface> = self
            .wl_to_window
            .iter()
            .filter_map(|(wl, w)| {
                if w.x11_surface().is_some() {
                    Some(wl.clone())
                } else {
                    None
                }
            })
            .collect();
        // Always clear transient X state even when no mapped windows remain,
        // otherwise deferred maps resurrect after restart and pings leak.
        self.pending_x11_maps.clear();
        self.x11_pending_pings.clear();
        self.popup_grab_active = false;
        self.popup_grab_surface = None;
        if dead.is_empty() {
            return;
        }
        log::info!(
            "XWayland: drop_all_x11_windows reason={} count={}",
            reason,
            dead.len()
        );
        for wl in &dead {
            if let Some(x11_window) = self.wl_to_window.remove(wl) {
                self.space
                    .unmap_elem(&WindowElement(x11_window));
            }
            self.minimized.remove(wl);
            self.maximize_restore.remove(wl);
            self.fullscreen_restore.remove(wl);
            self.evict_texture(wl);
            self.unmanaged_surfaces.retain(|s| s != wl);
            if let Some(ft) = self.foreign_toplevel_handles.remove(wl) {
                self.foreign_toplevel_list_state.remove_toplevel(&ft);
            }
            self.wlr_toplevel_closed(wl);
        }
        self.x11_window_to_surface.clear();
        if let Some(focused) = self.focused_surface.clone() {
            if dead.contains(&focused) {
                self.focused_surface = None;
                let candidate = self.choose_focus_candidate();
                let _ = self.apply_focus_candidate("xwayland_drop_all", candidate);
            }
        }
        // Re-assert keyboard focus so no dead X surface keeps it.
        if let Some(keyboard) = self.keyboard.clone() {
            let still_focused = self.focused_surface.clone();
            keyboard.set_focus(self, still_focused, SERIAL_COUNTER.next_serial());
        }
        self.popups.cleanup();
    }

    /// Shared mapping body: position, configure, ping, space registration,
    /// toplevel advertisement, raise + activation + keyboard focus.
    /// Called from map_window_request (wl already present) and from
    /// surface_associated (deferred case). Idempotent per wl_surface.
    fn complete_x11_map(&mut self, window: &X11Surface, wl: WlSurface) {
        let window_id = window.window_id();
        let title = window.title();
        let class = window.class();
        let window_type = window.window_type();
        let transient_parent = window.is_transient_for();
        let skip_focus = matches!(window_type, Some(WmWindowType::Tooltip | WmWindowType::Notification | WmWindowType::PopupMenu | WmWindowType::DropdownMenu | WmWindowType::Menu));
        if !self.wl_to_window.contains_key(&wl) {
                let (sw, sh) = self.usable_screen_size();
                let geometry = window.geometry();
                let is_dialog = window_type == Some(WmWindowType::Dialog);
                let (rect, _) = if geometry.size.w == 0 || geometry.size.h == 0 || is_dialog {
                    // Zero-size fallback is a fixed 640x480 landscape box
                    // (labwc VIEW_FALLBACK_W/H), never an 0.8 screen fill:
                    // a screen-fraction default towers on portrait outputs
                    // and clients honor it, opening tall from first map.
                    let (target_w, target_h) = if is_dialog {
                        ((sw as f32 * 0.5) as i32, (sh as f32 * 0.4) as i32)
                    } else {
                        (640, 480)
                    };
                    let (lx, ly) = if is_dialog {
                        if let Some(parent_id) = transient_parent {
                            if let Some(parent_wl) = self.x11_window_to_surface.get(&parent_id) {
                                if let Some(parent_window) = self.wl_to_window.get(parent_wl) {
                                    if let Some(parent_loc) = self.space.element_location(&WindowElement(parent_window.clone())) {
                                        let pw = parent_window.bbox().size.w;
                                        let ph = parent_window.bbox().size.h;
                                        (parent_loc.x + ((pw as i32 - target_w) / 2).max(0),
                                         parent_loc.y + ((ph as i32 - target_h) / 2).max(0))
                                    } else {
                                        ((sw - target_w) / 2, (sh - target_h) / 2)
                                    }
                                } else {
                                    ((sw - target_w) / 2, (sh - target_h) / 2)
                                }
                            } else {
                                ((sw - target_w) / 2, (sh - target_h) / 2)
                            }
                        } else {
                            ((sw - target_w) / 2, (sh - target_h) / 2)
                        }
                    } else if let Some(parent_id) = transient_parent {
                        if let Some(parent_wl) = self.x11_window_to_surface.get(&parent_id) {
                            if let Some(parent_window) = self.wl_to_window.get(parent_wl) {
                                if let Some(parent_loc) = self.space.element_location(&WindowElement(parent_window.clone())) {
                                    let pw = parent_window.bbox().size.w;
                                    let ph = parent_window.bbox().size.h;
                                    let off_w = (pw as f32 * 0.1) as i32;
                                    let off_h = (ph as f32 * 0.1) as i32;
                                    (parent_loc.x + off_w, parent_loc.y + off_h)
                                } else {
                                    ((sw - target_w) / 2, self.reserved_top() + 40)
                                }
                            } else {
                                ((sw - target_w) / 2, self.reserved_top() + 40)
                            }
                        } else {
                            ((sw - target_w) / 2, self.reserved_top() + 40)
                        }
                    } else {
                        let offset_count = self.wl_to_window.len() as i32;
                        let cascade = 30;
                        let base_x = (sw - target_w) / 2;
                        let base_y = self.reserved_top() + 40;
                        (base_x + (offset_count % 10) * cascade, base_y + (offset_count % 10) * cascade)
                    };
                    let rect = smithay::utils::Rectangle::new(
                        (lx.max(0), ly.max(self.reserved_top())).into(),
                        (target_w.max(100), target_h.max(100)).into(),
                    );
                    (rect, (lx.max(0), ly.max(self.reserved_top())))
                } else {
                    (geometry, (geometry.loc.x, geometry.loc.y))
                };
                // Upper clamp to the usable zone: client geometry bigger
                // than the screen (or a tall 0.8 default on portrait)
                // otherwise maps an off-screen giant the user can never
                // reach. Position is kept but made non-negative.
                let top = self.reserved_top();
                let cw = rect.size.w.min(sw).max(100);
                let ch = rect.size.h.min(sh).max(100);
                let cx = rect.loc.x.max(0).min((sw - cw).max(0));
                // P2: client-top floor keeps SSD bar room (bar at [y-bh,y)).
                let cy = rect
                    .loc
                    .y
                    .max(self.client_top_floor(&wl))
                    .min((sh - ch).max(top));
                let rect = smithay::utils::Rectangle::new(
                    (cx, cy).into(),
                    (cw, ch).into(),
                );
                let pos = (cx, cy);
                let _ = window.configure(rect);
                let ping_ts: u32 = SERIAL_COUNTER.next_serial().into();
                let _ = window.send_ping(ping_ts);
                self.x11_pending_pings
                    .insert(window_id, std::time::Instant::now());
                self.x11_window_to_surface.insert(window_id, wl.clone());
                let x11_window = Window::new_x11_window(window.clone());
                let elem = WindowElement(x11_window.clone());
                self.space.map_element(elem.clone(), pos, true);
                // Explicit raise + activation on (re)map (cosmic
                // raise_with_children equivalent): a remapped window must
                // come to front with X _NET_WM_STATE_FOCUSED set, or taps
                // keep landing on the window beneath it.
                self.space.raise_element(&elem, false);
                x11_window.set_activated(true);
                self.wl_to_window.insert(wl.clone(), x11_window);

                if !skip_focus && !self.foreign_toplevel_handles.contains_key(&wl) {
                    let app_id = if class.is_empty() { "x11" } else { &class };
                    self.wlr_toplevel_created(&wl, &title, app_id);
                    let ft = self.foreign_toplevel_list_state.new_toplevel::<Self>(title, app_id);
                    ft.send_done();
                    self.foreign_toplevel_handles.insert(wl.clone(), ft);
                }
                // FS-2: push the live preferred scale to freshly mapped X11
                // windows (mirrors new_toplevel in handlers.rs) — otherwise a
                // window opened at fractional scale keeps a stale preferred
                // until the next output update.
                self.push_preferred_scale_to_surface(&wl);
            }
            if !skip_focus {
                self.focused_surface = Some(wl.clone());
                if let Some(keyboard) = self.keyboard.clone() {
                    keyboard.set_focus(self, Some(wl), SERIAL_COUNTER.next_serial());
                }
            }
    }
}
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::AndroidSeatRuntime;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::server::WaylandClientState;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::shell::WindowElement;

#[cfg(feature = "smithay_android")]
impl XWaylandShellHandler for AndroidSeatRuntime {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }

    fn surface_associated(
        &mut self,
        _xwm: XwmId,
        wl_surface: smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        _window: X11Surface,
    ) {
        use smithay::reexports::wayland_server::Resource;
        if self.xwayland_client.is_none() {
            if let Some(client) = wl_surface.client() {
                self.xwayland_client = Some(client.clone());

                // Start at the LIVE output scale, not 1.0: windows mapped
                // while the output runs fractional hit-tested 25% oversized
                // until the next update_output_mode corrected them.
                let live_scale = self.output.current_scale().fractional_scale();
                if let Some(data) = client.get_data::<WaylandClientState>() {
                    data.compositor_state.set_client_scale(live_scale);
                    log::info!("XWayland: set client_scale={}", live_scale);
                } else if let Some(data) = client.get_data::<XWaylandClientData>() {
                    data.compositor_state.set_client_scale(live_scale);
                    log::info!("XWayland: set client_scale={} (XWaylandClientData)", live_scale);
                } else {
                    log::info!("XWayland: no client compositor_state found, scale stays default");
                }
            }
        }
        log::debug!("XWayland: X11 surface associated with wl_surface");
        // Complete a deferred map: the X window mapped before its
        // wl_surface existed (map_window_request ran with wl=None).
        // Without this the window stays mapped in X but invisible and
        // untargetable here forever.
        let wid = _window.window_id();
        if _window.is_override_redirect() {
            // Identity bridge (wid→wl) for override-redirect surfaces:
            // unmanaged positioning (x11_unmanaged_geo/anchor) is keyed by
            // wid, but render/hit/focus look up by wl — without this link
            // those maps are unreachable and every X11 menu falls back.
            // No managed behavior (no map_element, no focus steal).
            self.x11_window_to_surface.insert(wid, wl_surface.clone());
            log::debug!(
                "XWayland: override-redirect associated id={} wl={:?}",
                wid,
                wl_surface.id()
            );
        }
        if !_window.is_override_redirect()
            && _window.is_mapped()
            && self.pending_x11_maps.remove(&wid)
        {
            log::info!(
                "XWayland: completing deferred map id={} wl={:?}",
                wid,
                wl_surface.id()
            );
            self.complete_x11_map(&_window, wl_surface);
        }
    }
}

#[cfg(feature = "smithay_android")]
impl XwmHandler for AndroidSeatRuntime {
    fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
        if self.x11_wm.is_none() {
            log::error!(
                "XWayland: xwm_state() with x11_wm=None (teardown race) — panicking into catch_unwind recovery"
            );
        }
        self.x11_wm.as_mut().expect(
            "xwm_state() called before x11_wm was initialized — call activate_passive_xwayland() first"
        )
    }

    fn new_window(&mut self, _xwm: XwmId, window: X11Surface) {
        log::debug!("XWayland: new_window id={}", window.window_id());
        let window_type = window.window_type();
        let (sw, sh) = self.usable_screen_size();

        let (fx, fy, fw, fh) = match window_type {
            Some(WmWindowType::Dialog) => {
                let d_w = (sw as f32 * 0.5) as i32;
                let d_h = (sh as f32 * 0.4) as i32;
                ((sw - d_w) / 2, (sh - d_h) / 2, d_w, d_h)
            }
            Some(WmWindowType::Dock) => {
                let d_w = sw;
                let d_h = (sh as f32 * 0.08) as i32;
                (0, self.reserved_top(), d_w, d_h)
            }
            Some(WmWindowType::Splash) => {
                let s_w = (sw as f32 * 0.5) as i32;
                let s_h = (sh as f32 * 0.4) as i32;
                ((sw - s_w) / 2, (sh - s_h) / 2, s_w, s_h)
            }
            _ => {
                // labwc behavior: never invent a size. Echo the client's
                // own size at our cascade position (unblocks
                // configure-waiting clients without forcing dimensions).
                // Zero size: configure nothing here; the map path applies
                // the 640x480 fallback (labwc VIEW_FALLBACK_W/H).
                let geo = window.geometry();
                if geo.size.w <= 0 || geo.size.h <= 0 {
                    return;
                }
                let offset_count = self.wl_to_window.len() as i32;
                let cascade = 30;
                let base_x = (sw - geo.size.w) / 2;
                let base_y = self.reserved_top() + 40;
                let fx = base_x + (offset_count % 10) * cascade;
                let fy = base_y + (offset_count % 10) * cascade;
                (fx.max(0), fy.max(self.reserved_top()), geo.size.w, geo.size.h)
            }
        };
        // Same upper clamp as the map path: never suggest bigger than the
        // usable zone (an oversized client size is clipped, never stretched).
        let cw = fw.min(sw).max(100);
        let ch = fh.min(sh).max(100);
        let rect = smithay::utils::Rectangle::new(
            (fx.max(0), fy.max(self.reserved_top())).into(),
            (cw, ch).into(),
        );
        let _ = window.configure(rect);
    }

    fn new_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if !self.unmanaged_surfaces.contains(&wl) {
                self.unmanaged_surfaces.push(wl);
            }
        }
        // Record client geometry for unmanaged positioning (gap #1).
        let geo = window.geometry();
        self.x11_unmanaged_geo.insert(window.window_id(), geo);
        // Dummy size (w<=1||h<=1) or zero position: incomplete geometry.
        // Latch the live pointer position once (menu opens at the click).
        // Never recomputed on hover (no chasing); cleared on real geometry
        // (nonzero position via configure) / unmap / destroy.
        if (geo.size.w <= 1
            || geo.size.h <= 1
            || (geo.loc.x == 0 && geo.loc.y == 0))
            && !self.x11_unmanaged_anchor.contains_key(&window.window_id())
        {
            let p = self.pointer.current_location();
            let (uw, uh) = self.usable_screen_size();
            let top = self.reserved_top();
            self.x11_unmanaged_anchor.insert(
                window.window_id(),
                (
                    (p.x as i32).clamp(0, (uw - 1).max(0)),
                    (p.y as i32).clamp(top, (top + uh - 1).max(top)),
                ),
            );
        }
        log::debug!("XWayland: new_override_redirect_window id={} wl={:?} geo={}x{}+{}+{}",
            window.window_id(), window.wl_surface().map(|s| s.id()),
            geo.size.w, geo.size.h, geo.loc.x, geo.loc.y);
    }

    fn map_window_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let wl = window.wl_surface();
        let window_id = window.window_id();
        let title = window.title();
        let class = window.class();
        let window_type = window.window_type();
        let transient_parent = window.is_transient_for();
        let _skip_focus = matches!(window_type, Some(WmWindowType::Tooltip | WmWindowType::Notification | WmWindowType::PopupMenu | WmWindowType::DropdownMenu | WmWindowType::Menu));
        let _ = window.set_mapped(true);
        log::info!("XWayland: map_window_request granted id={} type={:?} transient={:?} wl={:?} class={:?} title={:?}", window_id, window_type, transient_parent, wl.as_ref().map(|s| s.id()), class, title);

        // Churn hardening: an unmap/map cycle (or re-map) can hand us a NEW
        // wl_surface for the same X window id while the old key still sits
        // in wl_to_window. Drop the stale records first, or the new window
        // inherits a dead mapping (focus/manipulate hit the stale key and
        // taps fall through to the window behind).
        if let Some(wl) = wl.clone() {
            if let Some(old_wl) = self.x11_window_to_surface.get(&window_id).cloned() {
                if old_wl != wl {
                    log::info!(
                        "XWayland: map_window_request id={} wl churn old={:?} new={:?}, dropping stale",
                        window_id,
                        old_wl.id(),
                        wl.id()
                    );
                    if let Some(old_window) = self.wl_to_window.remove(&old_wl) {
                        self.space
                            .unmap_elem(&WindowElement(old_window));
                    }
                    self.minimized.remove(&old_wl);
                    self.maximize_restore.remove(&old_wl);
                    self.fullscreen_restore.remove(&old_wl);
                    self.evict_texture(&old_wl);
                    if let Some(ft) = self.foreign_toplevel_handles.remove(&old_wl) {
                        self.foreign_toplevel_list_state.remove_toplevel(&ft);
                    }
                    self.wlr_toplevel_closed(&old_wl);
                }
            }
        }

        if let Some(wl) = wl {
            self.pending_x11_maps.remove(&window_id);
            self.complete_x11_map(&window, wl);
        } else {
            // Surface not created yet (Xwayland associates it
            // asynchronously). Record pending — surface_associated will
            // complete the mapping when it arrives. Without this the
            // window stays mapped in X but invisible/untargetable here.
            self.pending_x11_maps.insert(window_id);
            log::info!(
                "XWayland: map_window_request id={} deferred, no wl_surface yet",
                window_id
            );
        }
    }

    fn mapped_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if !self.unmanaged_surfaces.contains(&wl) {
                self.unmanaged_surfaces.push(wl.clone());
            }
        }
        let geo = window.geometry();
        self.x11_unmanaged_geo.insert(window.window_id(), geo);
        // Same once-only pointer latch as new_override_redirect_window,
        // extended to zero-position geometries (incomplete initial values).
        if (geo.size.w <= 1
            || geo.size.h <= 1
            || (geo.loc.x == 0 && geo.loc.y == 0))
            && !self.x11_unmanaged_anchor.contains_key(&window.window_id())
        {
            let p = self.pointer.current_location();
            let (uw, uh) = self.usable_screen_size();
            let top = self.reserved_top();
            self.x11_unmanaged_anchor.insert(
                window.window_id(),
                (
                    (p.x as i32).clamp(0, (uw - 1).max(0)),
                    (p.y as i32).clamp(top, (top + uh - 1).max(top)),
                ),
            );
        }
        log::debug!("XWayland: mapped_override_redirect_window id={} wl={:?} geo={}x{}+{}+{}",
            window.window_id(), window.wl_surface().map(|s| s.id()),
            geo.size.w, geo.size.h, geo.loc.x, geo.loc.y);
    }

    fn unmapped_window(&mut self, _xwm: XwmId, window: X11Surface) {
        let wid = window.window_id();
        self.pending_x11_maps.remove(&wid);
        self.x11_pending_pings.remove(&wid);
        if let Some(wl) = window.wl_surface() {
            self.x11_window_to_surface.remove(&wid);
            self.x11_unmanaged_geo.remove(&wid);
            self.x11_unmanaged_anchor.remove(&wid);
            self.unmanaged_surfaces.retain(|s| s != &wl);
            if let Some(x11_window) = self.wl_to_window.remove(&wl) {
                self.space.unmap_elem(&WindowElement(x11_window));
            }
            self.minimized.remove(&wl);
            self.maximize_restore.remove(&wl);
            self.fullscreen_restore.remove(&wl);
            self.evict_texture(&wl);
            // #1: توحيد مع destroyed_window — تفكيك grab على سطح مزال.
            if self.touch_move_grab.as_ref().is_some_and(|g| g.wl == wl)
                || self.pointer_move_grab.as_ref().is_some_and(|g| g.wl == wl)
            {
                self.touch_move_grab = None;
                self.pointer_move_grab = None;
            }
            self.sync_interactive_from_grabs();
            if self.focused_surface.as_ref() == Some(&wl) {
                self.focused_surface = None;
                let candidate = self.choose_focus_candidate();
                let _ = self.apply_focus_candidate("xwayland_unmapped", candidate);
            }
            if let Some(ft) = self.foreign_toplevel_handles.remove(&wl) {
                self.foreign_toplevel_list_state.remove_toplevel(&ft);
            }
            self.wlr_toplevel_closed(&wl);
        }
        self.popups.cleanup();
        log::debug!("XWayland: unmapped_window id={}", window.window_id());
        // Ghost insurance: an unmapped X11 menu leaves its pixels behind
        // until an unrelated frame; repaint immediately.
        self.render_all();
        crate::android::backend::wayland::engine_timing::note_commit();
    }

    fn destroyed_window(&mut self, _xwm: XwmId, window: X11Surface) {
        let wid = window.window_id();
        self.pending_x11_maps.remove(&wid);
        self.x11_pending_pings.remove(&wid);
        if let Some(wl) = window.wl_surface() {
            self.x11_window_to_surface.remove(&wid);
            self.x11_unmanaged_geo.remove(&wid);
            self.x11_unmanaged_anchor.remove(&wid);
            self.unmanaged_surfaces.retain(|s| s != &wl);
            if let Some(x11_window) = self.wl_to_window.remove(&wl) {
                self.space.unmap_elem(&WindowElement(x11_window));
            }
            self.minimized.remove(&wl);
            self.maximize_restore.remove(&wl);
            self.fullscreen_restore.remove(&wl);
            self.evict_texture(&wl);
            if self.popup_grab_surface.as_ref() == Some(&wl) {
                self.popup_grab_active = false;
                self.popup_grab_surface = None;
            }
            // #1: تفكيك grab على سطح مدمر (نظير unmapped أعلاه).
            if self.touch_move_grab.as_ref().is_some_and(|g| g.wl == wl)
                || self.pointer_move_grab.as_ref().is_some_and(|g| g.wl == wl)
            {
                self.touch_move_grab = None;
                self.pointer_move_grab = None;
            }
            self.sync_interactive_from_grabs();
            if self.focused_surface.as_ref() == Some(&wl) {
                self.focused_surface = None;
                let candidate = self.choose_focus_candidate();
                let _ = self.apply_focus_candidate("xwayland_destroyed", candidate);
            }
            if let Some(ft) = self.foreign_toplevel_handles.remove(&wl) {
                self.foreign_toplevel_list_state.remove_toplevel(&ft);
            }
            self.wlr_toplevel_closed(&wl);
        }
        self.popups.cleanup();
        log::debug!("XWayland: destroyed_window id={}", window.window_id());
        // Ghost insurance: same as unmapped_window above.
        self.render_all();
        crate::android::backend::wayland::engine_timing::note_commit();
    }

    fn configure_request(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _reorder: Option<Reorder>,
    ) {
        let (sw, sh) = self.usable_screen_size();
        // Zero-geometry fallback is 640x480 (labwc VIEW_FALLBACK_W/H),
        // matching the map path; never a screen fraction.
        let cur = window.geometry();
        let (mut fw, mut fh) = (
            w.map(|v| v as i32).unwrap_or_else(|| {
                if cur.size.w > 0 {
                    cur.size.w
                } else {
                    640
                }
            }),
            h.map(|v| v as i32).unwrap_or_else(|| {
                if cur.size.h > 0 {
                    cur.size.h
                } else {
                    480
                }
            }),
        );

        let min_size = window.min_size();
        let max_size = window.max_size();
        let base_size = window.base_size();

        if let Some(min) = min_size {
            fw = fw.max(min.w);
            fh = fh.max(min.h);
        }
        if let Some(max) = max_size {
            if max.w > 0 {
                fw = fw.min(max.w);
            }
            if max.h > 0 {
                fh = fh.min(max.h);
            }
        }
        if let Some(base) = base_size {
            if fw < base.w {
                fw = base.w;
            }
            if fh < base.h {
                fh = base.h;
            }
        }

        let current_pos = window.wl_surface().and_then(|wl| {
            self.wl_to_window.get(&wl)
                .and_then(|w| self.space.element_location(&WindowElement(w.clone())))
        });
        let (fx, fy) = if let Some(pos) = current_pos {
            (pos.x, pos.y)
        } else {
            (x.unwrap_or((sw - fw) / 2), y.unwrap_or(self.reserved_top() + 40))
        };
        // Upper clamp to the usable zone (client min/max honored above;
        // without this a rogue request maps off-screen). Y floor keeps
        // SSD bar room for decorated windows (P2).
        let cw = fw.min(sw).max(100);
        let ch = fh.min(sh).max(100);
        let floor_y = window
            .wl_surface()
            .map(|w| self.client_top_floor(&w))
            .unwrap_or_else(|| self.reserved_top());
        let rect = smithay::utils::Rectangle::new(
            (fx.max(0), fy.max(floor_y)).into(),
            (cw, ch).into(),
        );
        let _ = window.configure(rect);
        // (4) Client-driven resize away from usable clears a stale maximized
        // flag — same flag-reality sync as interactive resize paths.
        // X maximized state is unset too (HashMap-only clearing would
        // split-brain EWMH state vs compositor truth).
        if cw != sw || ch != sh {
            if let Some(wl) = window.wl_surface() {
                if self.maximize_restore.remove(&wl).is_some() {
                    log::debug!(
                        "MaximizeFlag: cleared by client configure to {}x{} (usable {}x{})",
                        cw, ch, sw, sh
                    );
                    let _ = window.set_maximized(false);
                }
            }
        }
    }

    fn configure_notify(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        geometry: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
        _above: Option<smithay::xwayland::xwm::X11Window>,
    ) {
        log::debug!("XWayland: configure_notify id={} wl={:?} geometry={}x{}+{}+{}",
            window.window_id(), window.wl_surface().map(|s| s.id()),
            geometry.size.w, geometry.size.h,
            geometry.loc.x, geometry.loc.y);
        // Keep unmanaged geometry fresh: override-redirect menus move
        // client-side (gap #1 positioning source). Managed windows resolve
        // elsewhere; only track override-redirect here. Real geometry always
        // supersedes a latched pointer anchor.
        if window.is_override_redirect() {
            self.x11_unmanaged_geo.insert(window.window_id(), geometry);
            // Only real nonzero-position geometry supersedes the latch;
            // zero-position updates keep it (initial value, not a place).
            if geometry.size.w > 1 && geometry.size.h > 1 && (geometry.loc.x != 0 || geometry.loc.y != 0) {
                self.x11_unmanaged_anchor.remove(&window.window_id());
            }
        }
    }

    fn resize_request(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        _button: u32,
        resize_edge: ResizeEdge,
    ) {
        // X11 frame/moveresize request: arm the shared engine instead of
        // ignoring (frameless windows have no other drag handle).
        let (l, r, t, b) = match resize_edge {
            ResizeEdge::Top => (false, false, true, false),
            ResizeEdge::Bottom => (false, false, false, true),
            ResizeEdge::Left => (true, false, false, false),
            ResizeEdge::Right => (false, true, false, false),
            ResizeEdge::TopLeft => (true, false, true, false),
            ResizeEdge::TopRight => (false, true, true, false),
            ResizeEdge::BottomLeft => (true, false, false, true),
            ResizeEdge::BottomRight => (false, true, false, true),
        };
        log::info!("SmithayRuntime: X11 resize_request id={} edge={:?}", window.window_id(), resize_edge);
        if let Some(wl) = window.wl_surface() {
            self.arm_protocol_manipulate(wl, l, r, t, b);
        }
    }

    fn move_request(&mut self, _xwm: XwmId, window: X11Surface, _button: u32) {
        log::info!("SmithayRuntime: X11 move_request id={}", window.window_id());
        if let Some(wl) = window.wl_surface() {
            self.arm_protocol_manipulate(wl, false, false, false, false);
        }
    }

    fn maximize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        // Unified path (configure + move + restore record + tasklist resend).
        if let Some(wl) = window.wl_surface() {
            self.set_maximized(wl, true);
        } else {
            let (w, h) = self.usable_screen_size();
            let rect = smithay::utils::Rectangle::new((0, self.reserved_top()).into(), (w, h).into());
            let _ = window.configure(rect);
            let _ = window.set_maximized(true);
        }
    }

    fn unmaximize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        // Unified path: restores the pre-maximize position.
        if let Some(wl) = window.wl_surface() {
            self.set_maximized(wl, false);
        } else {
            let _ = window.set_maximized(false);
        }
    }

    fn fullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if !self.fullscreen_restore.contains_key(&wl) {
                let geom = window.geometry();
                if geom.size.w > 0 && geom.size.h > 0 {
                    self.fullscreen_restore.insert(wl.clone(), geom);
                }
            }
        }
        // Logical usable rect (parity with maximize_request): the old code
        // passed the physical mode size as logical, overshooting by the
        // scale factor at != 1.0.
        let (w, h) = self.usable_screen_size();
        let rect = smithay::utils::Rectangle::new((0, self.reserved_top()).into(), (w, h).into());
        let _ = window.configure(rect);
        let _ = window.set_fullscreen(true);
        if let Some(wl) = window.wl_surface() {
            self.wlr_resend_states(&wl);
        }
    }

    fn unfullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if let Some(saved) = self.fullscreen_restore.remove(&wl) {
                let _ = window.configure(saved);
            }
        }
        let _ = window.set_fullscreen(false);
        if let Some(wl) = window.wl_surface() {
            self.wlr_resend_states(&wl);
        }
    }

    fn active_window_request(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        _timestamp: u32,
        currently_active_window: Option<X11Surface>,
    ) {
        if let Some(old_x11) = currently_active_window {
            let _ = old_x11.set_activated(false);
        }
        if let Some(wl) = window.wl_surface() {
            let old_focused = self.focused_surface.clone();
            if old_focused.as_ref() != Some(&wl) {
                if let Some(old_surface) = &old_focused {
                    if let Some(old_w) = self.wl_to_window.get(old_surface) {
                        old_w.set_activated(false);
                    }
                }
            }
            self.focused_surface = Some(wl.clone());
            if let Some(x11_window) = self.wl_to_window.get(&wl) {
                x11_window.set_activated(true);
            }
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, Some(wl), SERIAL_COUNTER.next_serial());
            }
            log::debug!("XWayland: active_window_request id={}", window.window_id());
        }
    }

    fn allow_selection_access(
        &mut self,
        _xwm: XwmId,
        _selection: smithay::wayland::selection::SelectionTarget,
    ) -> bool {
        true
    }

    fn send_selection(
        &mut self,
        _xwm: XwmId,
        selection: smithay::wayland::selection::SelectionTarget,
        mime_type: String,
        fd: std::os::unix::io::OwnedFd,
    ) {
        match selection {
            SelectionTarget::Clipboard => {
                let _ = request_data_device_client_selection::<AndroidSeatRuntime>(
                    &self.seat, mime_type, fd,
                );
            }
            SelectionTarget::Primary => {}
        }
    }

    fn new_selection(
        &mut self,
        _xwm: XwmId,
        selection: smithay::wayland::selection::SelectionTarget,
        _mime_types: Vec<String>,
    ) {
        if selection != SelectionTarget::Clipboard {
            return;
        }
        // Admission check BEFORE pipe2/send_selection: a rejected selection
        // must not leave the X writer with a pipe nobody reads.
        if CLIPBOARD_READERS.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            >= MAX_CLIPBOARD_READERS
        {
            CLIPBOARD_READERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            log::warn!("X11 clipboard: too many outstanding reads — dropping selection");
            return;
        }
        let (read_fd, write_fd) = match nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC) {
            Ok(fds) => fds,
            Err(e) => {
                CLIPBOARD_READERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                log::warn!("X11 clipboard: failed to create pipe: {}", e);
                return;
            }
        };
        if self.x11_wm.as_mut().map_or(true, |wm| {
            wm.send_selection(selection, "text/plain;charset=utf-8".into(), write_fd).is_err()
        }) {
            CLIPBOARD_READERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            log::warn!("X11 clipboard: xwm.send_selection failed");
            return;
        }
        let clipboard = self.clipboard_text.clone();
        let dh = self.display_handle.clone();
        let seat = self.seat.clone();
        std::thread::spawn(move || {
            struct Dec;
            impl Drop for Dec {
                fn drop(&mut self) {
                    CLIPBOARD_READERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _dec = Dec;
            use std::os::fd::{FromRawFd, IntoRawFd};
            // Inner blocking reader + 5s publish timeout: a hung X client
            // that never closes its fd can't stall this thread forever.
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut file = unsafe { std::fs::File::from_raw_fd(read_fd.into_raw_fd()) };
                let mut buf = String::new();
                let text = file
                    .by_ref()
                    .take(MAX_CLIPBOARD_BYTES)
                    .read_to_string(&mut buf)
                    .ok()
                    .map(|_| buf.trim_end_matches('\0').to_string())
                    .filter(|t| !t.is_empty());
                let _ = tx.send(text);
            });
            let text = match rx.recv_timeout(std::time::Duration::from_secs(
                CLIPBOARD_READ_TIMEOUT_SECS,
            )) {
                Ok(t) => t,
                Err(_) => {
                    log::warn!("X11 clipboard: selection read timed out");
                    return;
                }
            };
            if let Some(text) = text {
                log::debug!("X11 clipboard: X11 client set selection len={}", text.len());
                if let Ok(mut guard) = clipboard.lock() {
                    *guard = text.clone();
                }
                let mime_types = vec![
                    "text/plain;charset=utf-8".to_string(),
                    "text/plain".to_string(),
                ];
                set_data_device_selection::<AndroidSeatRuntime>(
                    &dh, &seat, mime_types, text.clone(),
                );
                crate::android::bridge_clipboard::set_clipboard_text(&text);
                crate::android::command_channel::send_command(
                    crate::android::command_channel::JniCommand::WaylandClipboardToAndroid { text },
                );
            }
        });
    }

    fn cleared_selection(
        &mut self,
        _xwm: XwmId,
        _selection: smithay::wayland::selection::SelectionTarget,
    ) {
        // B7: propagate the clear like the Wayland None path (B6) instead of
        // logging only — otherwise a ghost paste survives the X owner exit.
        log::debug!("X11 clipboard: selection cleared");
        if let Ok(mut guard) = self.clipboard_text.lock() {
            guard.clear();
        }
        crate::android::bridge_clipboard::set_clipboard_text("");
        crate::android::command_channel::send_command(
            crate::android::command_channel::JniCommand::WaylandClipboardToAndroid {
                text: String::new(),
            },
        );
    }

    fn disconnected(&mut self, _xwm: XwmId) {
        // FT-2: full teardown per surface (mirrors destroyed_window), not
        // just unmap — otherwise toplevel handles leak (ghost tasklist
        // entries), GL textures leak, and wid->wl mappings go stale.
        // Converge on the unified helper so all paths stay in sync.
        let count = self
            .wl_to_window
            .keys()
            .filter(|wl| {
                self.wl_to_window
                    .get(*wl)
                    .map(|w| w.x11_surface().is_some())
                    .unwrap_or(false)
            })
            .count();
        self.drop_all_x11_windows("xwm_disconnected");
        // drop_all already re-elected a live focus candidate; do NOT blank
        // it here (focus would stay None until the next map event).
        log::warn!(
            "XWayland: X11 WM disconnected, cleaned up {} surfaces",
            count
        );
    }

    fn property_notify(&mut self, _xwm: XwmId, window: X11Surface, property: smithay::xwayland::xwm::WmWindowProperty) {
        let wid = window.window_id();
        match property {
            WmWindowProperty::Title => {
                let new_title = window.title();
                log::debug!("XWayland: property_notify id={} title=\"{}\"", wid, new_title);
                if let Some(wl) = window.wl_surface() {
                    if let Some(ft) = self.foreign_toplevel_handles.get(&wl) {
                        ft.send_title(&new_title);
                        ft.send_done();
                    }
                    self.wlr_toplevel_title(&wl, &new_title);
                }
            }
            WmWindowProperty::Class => {
                let new_class = window.class();
                log::debug!("XWayland: property_notify id={} class=\"{}\"", wid, new_class);
                if let Some(wl) = window.wl_surface() {
                    // Never send an in-place app_id update: libxfce4windowing
                    // regroups synchronously and can free the old application
                    // under live tasklist buttons (SIGSEGV). Re-announce
                    // instead (remove + fresh add on both feeds).
                    let app_id =
                        if new_class.is_empty() { "x11".to_string() } else { new_class };
                    self.reannounce_x11_app_id(&wl, app_id);
                }
            }
            _ => {
                log::debug!("XWayland: property_notify id={} property={:?} (ignored)", wid, property);
            }
        }
        let _ = (window, property);
    }

    fn minimize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            self.toggle_minimize(wl.clone());
        }
    }

    fn unminimize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if self.minimized.contains_key(&wl) {
                self.toggle_minimize(wl.clone());
            }
        }
    }

    fn above_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if let Some(x11_window) = self.wl_to_window.get(&wl) {
                let loc = self.space.element_location(&WindowElement(x11_window.clone()));
                self.space.relocate_element(&WindowElement(x11_window.clone()), loc.unwrap_or(smithay::utils::Point::from((0, self.reserved_top()))));
            }
        }
        log::debug!("XWayland: above_request id={}", window.window_id());
    }

    fn below_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(wl) = window.wl_surface() {
            if let Some(x11_window) = self.wl_to_window.get(&wl) {
                if let Some(loc) = self.space.element_location(&WindowElement(x11_window.clone())) {
                    self.space.relocate_element(&WindowElement(x11_window.clone()), (loc.x, self.reserved_top() + 1000));
                }
            }
        }
        log::debug!("XWayland: below_request id={}", window.window_id());
    }

    fn unabove_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_above(false);
        log::debug!("XWayland: unabove_request id={}", window.window_id());
    }

    fn unbelow_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_below(false);
        log::debug!("XWayland: unbelow_request id={}", window.window_id());
    }

    fn ping_acked(&mut self, _xwm: XwmId, window: X11Surface, _timestamp: u32) {
        let wid = window.window_id();
        self.x11_pending_pings.remove(&wid);
        log::debug!("XWayland: ping_acked id={}", wid);
    }

    fn sync_request_timeout(&mut self, _xwm: XwmId, window: X11Surface) {
        log::warn!("XWayland: sync timeout id={}", window.window_id());
    }

    fn demands_attention_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_demands_attention(true);
        log::info!("XWayland: demands_attention id={}", window.window_id());
    }

    fn undemands_attention_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_demands_attention(false);
        log::debug!("XWayland: undemands_attention id={}", window.window_id());
    }

    fn stick_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_sticky(true);
        log::debug!("XWayland: stick_request id={}", window.window_id());
    }

    fn unstick_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_sticky(false);
        log::debug!("XWayland: unstick_request id={}", window.window_id());
    }

    fn shade_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_shaded(true);
        log::debug!("XWayland: shade_request id={}", window.window_id());
    }

    fn unshade_request(&mut self, _xwm: XwmId, window: X11Surface) {
        let _ = window.set_shaded(false);
        log::debug!("XWayland: unshade_request id={}", window.window_id());
    }

    fn show_desktop_request(&mut self, _xwm: XwmId) {
        log::info!("XWayland: show_desktop_request");
        let surfaces: Vec<_> = self.wl_to_window.keys().cloned().collect();
        let mut hidden = Vec::new();
        for wl in &surfaces {
            if let Some(window) = self.wl_to_window.get(wl) {
                if let Some(x11) = window.x11_surface() {
                    if !x11.is_hidden() && !self.minimized.contains_key(wl) {
                        if let Some(loc) = self.space.element_location(&WindowElement(window.clone())) {
                            self.minimized.insert(wl.clone(), loc);
                        }
                        let _ = x11.set_hidden(true);
                        self.space.unmap_elem(&WindowElement(window.clone()));
                        hidden.push(wl.clone());
                    }
                }
            }
        }
        for wl in &hidden {
            self.wlr_resend_states(wl);
        }
        self.render_all();
    }

    fn unshow_desktop_request(&mut self, _xwm: XwmId) {
        log::info!("XWayland: unshow_desktop_request");
        let minimized: Vec<_> = self.minimized.keys().cloned().collect();
        for wl in &minimized {
            if let Some(pos) = self.minimized.remove(wl) {
                if let Some(window) = self.wl_to_window.get(wl) {
                    if let Some(x11) = window.x11_surface() {
                        let _ = x11.set_hidden(false);
                    }
                    self.space.map_element(WindowElement(window.clone()), pos, false);
                }
            }
            self.wlr_resend_states(wl);
        }
        self.render_all();
    }

    fn randr_screen_change_size(&mut self, _xwm: XwmId, new_size: (u16, u16)) {
        // labwc parity: XRandR NEVER drives Wayland output size. labwc has no
        // RandR sizing handler at all; size authority flows only from
        // wlr-output-management / the host. Xwayland merely echoes our own
        // state back here (divided/multiplied/identical), and acting on it
        // double-applies scale and collapses the output (killed xfce4-panel).
        // Log only.
        log::info!(
            "XRandR: screen size report {}x{} ignored (output authority is wlr-output-management/host)",
            new_size.0, new_size.1
        );
    }
}
