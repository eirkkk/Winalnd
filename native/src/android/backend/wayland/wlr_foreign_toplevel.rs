//! Legacy `zwlr_foreign_toplevel_manager_v1` (advertised v3) server-side.
//!
//! The compositor already speaks `ext_foreign_toplevel_list_v1`, but classic
//! taskbars/docks/panels (xfce4-panel tasklist, waybar & friends) only bind
//! the wlr protocol and warn "Your compositor does not support the
//! wlr_foreign_toplevel_manager_v1 protocol" without it. This mirrors the
//! ext lifecycle hooks (creation, title/app_id changes, destruction) so both
//! protocols stay in sync. Only v1 handle events are emitted, so one burst
//! shape fits every version.
//! Delegates are wired via `delegate_dispatch2!` in `runtime_state.rs`.

#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_handle_v1::{
    self, State as WlrState, ZwlrForeignToplevelHandleV1,
};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::backend::GlobalId;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource, Weak};
#[cfg(feature = "smithay_android")]
use smithay::utils::SERIAL_COUNTER;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::shell::WindowElement;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;

#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::AndroidSeatRuntime;

// ── State ────────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
struct BoundManager {
    handle: Weak<ZwlrForeignToplevelManagerV1>,
    client: Client,
    version: u32,
}

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
pub(crate) struct WlrForeignToplevelState {
    #[allow(dead_code)]
    global: Option<GlobalId>,
    managers: Vec<BoundManager>,
}

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
pub(crate) struct WlrToplevelEntry {
    instances: Vec<Weak<ZwlrForeignToplevelHandleV1>>,
    pub(crate) title: String,
    pub(crate) app_id: String,
}

#[cfg(feature = "smithay_android")]
impl WlrForeignToplevelState {
    pub fn create_global<D>(display: &DisplayHandle) -> Self
    where
        D: smithay::reexports::wayland_server::GlobalDispatch<
                ZwlrForeignToplevelManagerV1,
                smithay::wayland::GlobalData,
            > + 'static,
    {
        let global =
            display.create_global::<D, ZwlrForeignToplevelManagerV1, _>(3, smithay::wayland::GlobalData);
        Self {
            global: Some(global),
            managers: Vec::new(),
        }
    }

    /// Live state snapshot for one toplevel: minimized wins outright;
    /// otherwise maximized/fullscreen are read from the COMMITTED (acked)
    /// state (#6: pending leaks un-acked configures to tasklists as false
    /// maximized/active flashes), falling back to pending only when the
    /// client never acked anything yet. X11 flags and real keyboard focus
    /// as before.
    /// Previously this always sent Maximized+Activated, so tasklists showed
    /// every window maximized-active and fullscreen never appeared.
    fn current_states(rt: &AndroidSeatRuntime, wl: &WlSurface    ) -> Vec<WlrState> {
        if rt.minimized.contains_key(wl) {
            return vec![WlrState::Minimized];
        }
        let mut maximized = false;
        let mut fullscreen = false;
        if let Some(window) = rt.wl_to_window.get(wl) {
            if let Some(toplevel) = window.toplevel() {
                let committed = toplevel.with_committed_state(|s| {
                    s.map(|st| {
                        (
                            st.states.contains(xdg_toplevel::State::Maximized),
                            st.states.contains(xdg_toplevel::State::Fullscreen),
                        )
                    })
                });
                let (mx, fs) = committed.unwrap_or_else(|| {
                    toplevel.with_pending_state(|s| {
                        (
                            s.states.contains(xdg_toplevel::State::Maximized),
                            s.states.contains(xdg_toplevel::State::Fullscreen),
                        )
                    })
                });
                maximized |= mx;
                fullscreen |= fs;
            }
            if let Some(x11) = window.x11_surface() {
                maximized |= x11.is_maximized();
                fullscreen |= x11.is_fullscreen();
            }
        }
        let mut states = Vec::with_capacity(3);
        if maximized {
            states.push(WlrState::Maximized);
        }
        if fullscreen {
            states.push(WlrState::Fullscreen);
        }
        if rt.focused_surface.as_ref() == Some(wl) {
            states.push(WlrState::Activated);
        }
        states
    }

    /// State payload without the trailing `done` (v1 events only).
    fn send_state(
        handle: &ZwlrForeignToplevelHandleV1,
        title: &str,
        app_id: &str,
        states: Vec<WlrState>,
    ) {
        handle.title(title.to_string());
        handle.app_id(app_id.to_string());
        let bytes: Vec<u8> = states
            .iter()
            .flat_map(|s| (*s as u32).to_ne_bytes())
            .collect();
        handle.state(bytes);
    }

    /// Initial `title + app_id + state + done` burst (v1 events only).
    fn send_burst(
        handle: &ZwlrForeignToplevelHandleV1,
        title: &str,
        app_id: &str,
        states: Vec<WlrState>,
    ) {
        Self::send_state(handle, title, app_id, states);
        handle.done();
    }

    /// Create one handle object on `client` and announce it via `manager`.
    /// Emits `output_enter` for every wl_output of the client before the
    /// trailing `done` (niri foreign_toplevel pattern): taskbars need the
    /// output association, otherwise entries dangle and dispose paths
    /// crash on stale objects (seen in xfce4-panel tasklist).
    fn announce(
        manager: &ZwlrForeignToplevelManagerV1,
        client: &Client,
        handle: &DisplayHandle,
        version: u32,
        output: &smithay::output::Output,
        wl: WlSurface,
        title: &str,
        app_id: &str,
        states: Vec<WlrState>,
    ) -> Option<ZwlrForeignToplevelHandleV1> {
        let obj = match client.create_resource::<
            ZwlrForeignToplevelHandleV1,
            WlrHandleUserData,
            AndroidSeatRuntime,
        >(handle, version, WlrHandleUserData { wl }) {
            Ok(obj) => obj,
            Err(e) => {
                log::error!("SmithayRuntime: wlr-foreign-toplevel handle create failed: {:?}", e);
                return None;
            }
        };
        manager.toplevel(&obj);
        Self::send_state(&obj, title, app_id, states);
        for wl_out in output.client_outputs(client) {
            obj.output_enter(&wl_out);
        }
        obj.done();
        Some(obj)
    }
}

// ── User data ────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
struct ManagerUserData;

#[cfg(feature = "smithay_android")]
struct WlrHandleUserData {
    wl: WlSurface,
}

// ── Runtime helpers (called from the xdg/x11 lifecycle hooks) ───────────────

#[cfg(feature = "smithay_android")]
impl AndroidSeatRuntime {
    /// Mirror of the ext `new_toplevel` hook: register + announce to managers.
    pub(crate) fn wlr_toplevel_created(&mut self, wl: &WlSurface, title: &str, app_id: &str) {
        let dh = self.display_handle.clone();
        // Exactly-once announce per live surface. A live entry means the
        // client already tracks this toplevel; re-announcing would fork a
        // second handle lifecycle and later produce duplicate
        // output_leave+closed storms for one object — the tasklist then
        // dispatches to a destroyed handle and segfaults (observed as
        // triple leave+closed bursts in WAYLAND_DEBUG).
        if let Some(existing) = self.wlr_toplevel_handles.get(wl) {
            if existing.instances.iter().any(|w| w.upgrade().is_ok()) {
                log::debug!(
                    "SmithayRuntime: wlr-foreign-toplevel duplicate announce suppressed wl={:?}",
                    wl.id(),
                );
                return;
            }
            // All previous instances dead: fall through, retire + replace.
        }
        if !wl.is_alive() {
            log::debug!(
                "SmithayRuntime: wlr-foreign-toplevel skipping announce for dead surface wl={:?}",
                wl.id(),
            );
            return;
        }
        // A surface can be re-registered without a close in between
        // (unmap/remap churn). Retiring stale instances FIRST with an
        // explicit `closed` keeps taskbars from accumulating ghost
        // entries that later crash dispose paths (xfce4-panel tasklist).
        if let Some(old) = self.wlr_toplevel_handles.remove(wl) {
            for weak in old.instances {
                if let Ok(obj) = weak.upgrade() {
                    // Mirror wlr_toplevel_closed: balance the output_enter
                    // burst from announce() before closed(), otherwise the
                    // client sees leave-without-enter / closed-without-leave.
                    if let Some(client) = obj.client() {
                        for wl_out in self.output.client_outputs(&client) {
                            obj.output_leave(&wl_out);
                        }
                    }
                    obj.closed();
                }
            }
            log::info!(
                "SmithayRuntime: wlr-foreign-toplevel retired stale handles for re-created surface"
            );
        }
        let mut managers = std::mem::take(&mut self.wlr_foreign_toplevel_state.managers);
        let mut entry = WlrToplevelEntry {
            instances: Vec::new(),
            title: title.to_string(),
            app_id: app_id.to_string(),
        };
        for bound in managers.drain(..) {
            let manager = match bound.handle.upgrade() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if let Some(obj) = WlrForeignToplevelState::announce(
                &manager,
                &bound.client,
                &dh,
                bound.version,
                &self.output,
                wl.clone(),
                title,
                app_id,
                WlrForeignToplevelState::current_states(self, &wl),
            ) {
                entry.instances.push(obj.downgrade());
            }
            self.wlr_foreign_toplevel_state.managers.push(bound);
        }
        self.wlr_toplevel_handles.insert(wl.clone(), entry);
        log::info!(
            "SmithayRuntime: wlr-foreign-toplevel created '{}' ({}) wl={:?} handles={}",
            title,
            app_id,
            wl.id(),
            self.wlr_toplevel_handles.len(),
        );
    }

    /// Mirror of the ext removal hook: send `output_leave` + `closed` + drop the entry.
    pub(crate) fn wlr_toplevel_closed(&mut self, wl: &WlSurface) {
        if let Some(entry) = self.wlr_toplevel_handles.remove(wl) {
            for weak in entry.instances {
                if let Ok(obj) = weak.upgrade() {
                    // Balance the output_enter burst from announce(): the
                    // protocol guarantees leave only follows a prior enter.
                    if let Some(client) = obj.client() {
                        for wl_out in self.output.client_outputs(&client) {
                            obj.output_leave(&wl_out);
                        }
                    }
                    obj.closed();
                }
            }
            log::info!(
                "SmithayRuntime: wlr-foreign-toplevel closed wl={:?} handles={} title='{}'",
                wl.id(),
                self.wlr_toplevel_handles.len(),
                entry.title,
            );
        }
    }

    fn wlr_resend(&mut self, wl: &WlSurface, title: Option<&str>, app_id: Option<&str>) {
        let Some(entry) = self.wlr_toplevel_handles.get_mut(wl) else {
            return;
        };
        if title.is_some() || app_id.is_some() {
            log::info!(
                "SmithayRuntime: wlr-foreign-toplevel resend wl={:?} title={:?} app_id={:?}",
                wl.id(),
                title,
                app_id,
            );
        }
        if let Some(t) = title {
            entry.title = t.to_string();
        }
        if let Some(a) = app_id {
            entry.app_id = a.to_string();
        }
        let mut alive = Vec::with_capacity(entry.instances.len());
        for weak in entry.instances.drain(..) {
            match weak.upgrade() {
                Ok(obj) => {
                    if title.is_some() {
                        obj.title(entry.title.clone());
                    }
                    if app_id.is_some() {
                        obj.app_id(entry.app_id.clone());
                    }
                    obj.done();
                    alive.push(weak);
                }
                Err(_) => {}
            }
        }
        entry.instances = alive;
    }

    /// Mirror of the ext `title_changed` hook.
    /// (Title changes never regroup windows, so in-place resend is safe.
    /// app_id changes regroup synchronously and MUST go through
    /// reannounce_xdg_app_id / reannounce_x11_app_id instead — the
    /// in-place helper was removed to make that misuse unrepresentable.)
    pub(crate) fn wlr_toplevel_title(&mut self, wl: &WlSurface, title: &str) {
        self.wlr_resend(wl, Some(title), None);
    }

    /// Re-announce state (minimized/maximized/fullscreen/activated) for one
    /// toplevel to all its bound managers. Called after every transition
    /// that taskbars track: minimize/restore, maximize, fullscreen, focus.
    pub(crate) fn wlr_resend_states(&mut self, wl: &WlSurface) {
        let states = WlrForeignToplevelState::current_states(self, wl);
        let Some(entry) = self.wlr_toplevel_handles.get_mut(wl) else {
            return;
        };
        let mut alive = Vec::with_capacity(entry.instances.len());
        for weak in entry.instances.drain(..) {
            match weak.upgrade() {
                Ok(obj) => {
                    WlrForeignToplevelState::send_burst(
                        &obj,
                        &entry.title,
                        &entry.app_id,
                        states.clone(),
                    );
                    alive.push(weak);
                }
                Err(_) => {}
            }
        }
        entry.instances = alive;
    }

    /// Tasklist-driven maximize/unmaximize for xdg + X11, then state resend.
    /// Delegates to the unified set_maximized path (configure + move +
    /// restore record) so tasklist actions match client requests exactly.
    fn wlr_set_maximized(&mut self, wl: &WlSurface, maximized: bool) {
        self.set_maximized(wl.clone(), maximized);
    }

    /// Tasklist-driven fullscreen on/off for xdg + X11, then state resend.
    /// Also the touch safety-exit path (corner-tap on fullscreen windows).
    pub(crate) fn wlr_set_fullscreen(&mut self, wl: &WlSurface, fullscreen: bool) {
        let (w, h) = self.usable_screen_size();
        if let Some(window) = self.wl_to_window.get(wl) {
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|s| {
                    s.states.set(xdg_toplevel::State::Activated);
                    if fullscreen {
                        s.states.set(xdg_toplevel::State::Fullscreen);
                        s.size = Some((w, h).into());
                        s.bounds = Some((w, h).into());
                    } else {
                        s.states.unset(xdg_toplevel::State::Fullscreen);
                    }
                });
                toplevel.send_configure();
            }
            if let Some(x11) = window.x11_surface() {
                if fullscreen {
                    if !self.fullscreen_restore.contains_key(wl) {
                        let geom = x11.geometry();
                        if geom.size.w > 0 && geom.size.h > 0 {
                            self.fullscreen_restore.insert(wl.clone(), geom);
                        }
                    }
                    let mode = self.output.current_mode().unwrap_or(smithay::output::Mode {
                        size: (1080, 1920).into(),
                        refresh: 60000,
                    });
                    let rect = smithay::utils::Rectangle::new(
                        (0, 0).into(),
                        (mode.size.w, mode.size.h).into(),
                    );
                    let _ = x11.configure(rect);
                    let _ = x11.set_fullscreen(true);
                } else {
                    if let Some(saved) = self.fullscreen_restore.remove(wl) {
                        let _ = x11.configure(saved);
                    }
                    let _ = x11.set_fullscreen(false);
                }
            }
        }
        self.wlr_resend_states(wl);
        self.render_all();
    }
}

// ── Manager global binding ───────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::GlobalDispatch2<ZwlrForeignToplevelManagerV1, AndroidSeatRuntime>
    for smithay::wayland::GlobalData
{
    fn bind(
        &self,
        state: &mut AndroidSeatRuntime,
        handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrForeignToplevelManagerV1>,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        log::info!("SmithayRuntime: wlr-foreign-toplevel manager bound");
        let manager = data_init.init(resource, ManagerUserData);
        let version = manager.version();
        // Announce every LIVE existing toplevel to the new manager.
        // Dead surfaces (died without toplevel_destroyed, e.g. X11
        // disconnect race) must not be re-announced to late joiners.
        let existing: Vec<(WlSurface, String, String)> = state
            .wlr_toplevel_handles
            .iter()
            .filter(|(wl, _)| wl.is_alive() && state.wl_to_window.contains_key(*wl))
            .map(|(wl, e)| (wl.clone(), e.title.clone(), e.app_id.clone()))
            .collect();
        for (wl, title, app_id) in existing {
            let states = WlrForeignToplevelState::current_states(state, &wl);
            if let Some(obj) = WlrForeignToplevelState::announce(
                &manager,
                client,
                handle,
                version,
                &state.output,
                wl.clone(),
                &title,
                &app_id,
                states,
            ) {
                if let Some(entry) = state.wlr_toplevel_handles.get_mut(&wl) {
                    entry.instances.push(obj.downgrade());
                }
            }
        }
        state
            .wlr_foreign_toplevel_state
            .managers
            .push(BoundManager {
                handle: manager.downgrade(),
                client: client.clone(),
                version,
            });
        state.wlr_foreign_toplevel_state.managers.retain(|m| {
            m.handle
                .upgrade()
                .map(|_| true)
                .unwrap_or(false)
        });
    }
}

// ── Manager dispatch ─────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrForeignToplevelManagerV1, AndroidSeatRuntime>
    for ManagerUserData
{
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        _client: &Client,
        resource: &ZwlrForeignToplevelManagerV1,
        request: zwlr_foreign_toplevel_manager_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_foreign_toplevel_manager_v1::Request::Stop => {
                // Protocol: after Stop the compositor sends `finished`,
                // destroys the object, and emits nothing further on it.
                resource.finished();
                state
                    .wlr_foreign_toplevel_state
                    .managers
                    .retain(|bound| match bound.handle.upgrade() {
                        Ok(m) => &m != resource,
                        Err(_) => false,
                    });
                log::info!("SmithayRuntime: wlr-foreign-toplevel stop -> finished");
            }
            _ => {}
        }
    }
}

// ── Handle dispatch ──────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrForeignToplevelHandleV1, AndroidSeatRuntime>
    for WlrHandleUserData
{
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        _client: &Client,
        resource: &ZwlrForeignToplevelHandleV1,
        request: zwlr_foreign_toplevel_handle_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        let wl = self.wl.clone();
        match request {
            zwlr_foreign_toplevel_handle_v1::Request::Destroy => {
                for entry in state.wlr_toplevel_handles.values_mut() {
                    entry.instances.retain(|weak| match weak.upgrade() {
                        Ok(other) => &other != resource,
                        Err(_) => false,
                    });
                }
            }
            zwlr_foreign_toplevel_handle_v1::Request::Close => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel close requested");
                state.close_surface(wl);
            }
            zwlr_foreign_toplevel_handle_v1::Request::Activate { .. } => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel activate requested");
                // Taskbar click on a minimized entry restores it first.
                if state.minimized.contains_key(&wl) {
                    state.toggle_minimize(wl.clone());
                }
                let old = state.focused_surface.clone();
                // Raise above siblings so the click visibly focuses.
                if let Some(window) = state.wl_to_window.get(&wl) {
                    state
                        .space
                        .raise_element(&WindowElement(window.clone()), true);
                    window.set_activated(true);
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.send_configure();
                    }
                }
                state.focused_surface = Some(wl.clone());
                if let Some(keyboard) = state.keyboard.clone() {
                    keyboard.set_focus(state, Some(wl.clone()), SERIAL_COUNTER.next_serial());
                }
                if let Some(o) = old {
                    if o != wl {
                        state.wlr_resend_states(&o);
                    }
                }
                state.wlr_resend_states(&wl);
                state.render_all();
            }
            zwlr_foreign_toplevel_handle_v1::Request::SetMaximized => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel set_maximized requested");
                state.wlr_set_maximized(&wl, true);
            }
            zwlr_foreign_toplevel_handle_v1::Request::UnsetMaximized => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel unset_maximized requested");
                state.wlr_set_maximized(&wl, false);
            }
            zwlr_foreign_toplevel_handle_v1::Request::SetMinimized => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel set_minimized requested");
                if !state.minimized.contains_key(&wl) {
                    state.toggle_minimize(wl.clone());
                }
            }
            zwlr_foreign_toplevel_handle_v1::Request::UnsetMinimized => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel unset_minimized requested");
                if state.minimized.contains_key(&wl) {
                    state.toggle_minimize(wl.clone());
                }
            }
            zwlr_foreign_toplevel_handle_v1::Request::SetFullscreen { .. } => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel set_fullscreen requested");
                state.wlr_set_fullscreen(&wl, true);
            }
            zwlr_foreign_toplevel_handle_v1::Request::UnsetFullscreen => {
                log::info!("SmithayRuntime: wlr-foreign-toplevel unset_fullscreen requested");
                state.wlr_set_fullscreen(&wl, false);
            }
            _ => {
                log::debug!("SmithayRuntime: wlr-foreign-toplevel unhandled request (ignored)");
            }
        }
    }
}

// ── Delegate ──────────────────────────────────────────────────────────────────
// NOTE: delegate_dispatch2! is already called in runtime_state.rs
