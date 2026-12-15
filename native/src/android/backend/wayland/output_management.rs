#[cfg(feature = "smithay_android")]
use crossbeam_channel::{Receiver, Sender};

#[cfg(feature = "smithay_android")]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::backend::GlobalId;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_output::Transform as WlTransform;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::WEnum;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New};

#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::AndroidSeatRuntime;

// ── State ────────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
pub(crate) struct OutputManagementState {
    #[allow(dead_code)]
    global: Option<GlobalId>,
    /// Serial of the last broadcast head state (bind sends done(1)).
    serial: u32,
    /// Bound manager clients for live re-broadcast after apply.
    clients: Vec<BoundOutputClient>,
    /// Live configuration objects (niri ClientData.confs pattern, WLR-17):
    /// cancelled() after every broadcast so stale snapshots re-read.
    pending_configs: Vec<ZwlrOutputConfigurationV1>,
}

#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone)]
struct BoundOutputClient {
    manager: ZwlrOutputManagerV1,
    head: ZwlrOutputHeadV1,
    mode: ZwlrOutputModeV1,
}

#[cfg(feature = "smithay_android")]
impl OutputManagementState {
    pub fn new() -> Self {
        Self {
            global: None,
            serial: 1,
            clients: Vec::new(),
            pending_configs: Vec::new(),
        }
    }

    pub fn create_global<D>(display: &DisplayHandle) -> Self
    where
        D: smithay::reexports::wayland_server::GlobalDispatch<
                ZwlrOutputManagerV1,
                smithay::wayland::GlobalData,
            > + 'static,
    {
        let global =
            display.create_global::<D, ZwlrOutputManagerV1, _>(4, smithay::wayland::GlobalData);
        Self {
            global: Some(global),
            serial: 1,
            clients: Vec::new(),
            pending_configs: Vec::new(),
        }
    }

    /// Re-broadcast current head state (mode/scale/position) to every bound
    /// manager client with a fresh done(serial). Called from
    /// update_output_mode after apply so settings UIs observe the change
    /// (cosmic `update()` / niri `notify_changes` pattern, single-output).
    pub fn broadcast_output_state(state: &mut AndroidSeatRuntime) {
        use smithay::reexports::wayland_server::Resource;
        let current_mode = state.output.current_mode().unwrap_or(smithay::output::Mode {
            size: (1080, 2308).into(),
            refresh: 60000,
        });
        let scale_val = state.output.current_scale().fractional_scale();
        let location = state.output.current_location();
        let transform = state.output.current_transform();
        let pp = state.output.physical_properties();
        let name = state.output.name();
        state.output_management_state.serial =
            state.output_management_state.serial.wrapping_add(1);
        let serial = state.output_management_state.serial;
        state.output_management_state.clients.retain(|c| {
            c.manager.is_alive() && c.head.is_alive() && c.mode.is_alive()
        });
        for c in &state.output_management_state.clients {
            // Same field set as the bind replay above: strict clients
            // (settings UIs) re-read the whole head on every done.
            c.head.name(name.clone());
            c.head.description(format!("{} {}", pp.make, pp.model));
            if pp.size.w > 0 && pp.size.h > 0 {
                c.head.physical_size(pp.size.w, pp.size.h);
            }
            c.head.enabled(1);
            // WLR-8: make/model/serial only when non-empty (wlroots sends
            // them solely if present; v2+ events).
            let head_v2 = c.head.version() >= 2;
            if head_v2 && !pp.make.is_empty() {
                c.head.make(pp.make.clone());
            }
            if head_v2 && !pp.model.is_empty() {
                c.head.model(pp.model.clone());
            }
            if head_v2 && !pp.serial_number.is_empty() {
                c.head.serial_number(pp.serial_number.clone());
            }
            c.mode.size(current_mode.size.w, current_mode.size.h);
            c.mode.refresh(current_mode.refresh);
            c.mode.preferred();
            c.head.scale(scale_val);
            c.head.position(location.x, location.y);
            c.head.transform(transform.into());
            c.head.current_mode(&c.mode);
            c.manager.done(serial);
        }
        // WLR-17 (niri notify_changes pattern): the new done() voids every
        // snapshot taken before it — cancel pending configurations so their
        // owners re-read instead of applying stale state.
        state.output_management_state.pending_configs.retain(|c| {
            if c.is_alive() {
                c.cancelled();
            }
            false
        });
        log::info!(
            "SmithayRuntime: wlr-output-management broadcast {}x{} scale={:.2} serial={} to {} clients",
            current_mode.size.w,
            current_mode.size.h,
            scale_val,
            serial,
            state.output_management_state.clients.len(),
        );
    }
}

// ── Channel messages ─────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
enum HeadAction {
    SetCustomMode(i32, i32, i32),
    SetPosition(i32, i32),
    SetTransform(i32),
    SetScale(f64),
    SetAdaptiveSync(bool),
}

// ── User data types ──────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
struct MgrUserData;

#[cfg(feature = "smithay_android")]
struct HeadUserData;

#[cfg(feature = "smithay_android")]
struct ModeUserData {
    width: i32,
    height: i32,
    refresh: i32,
}

#[cfg(feature = "smithay_android")]
struct ConfigUserData {
    head_tx: Sender<HeadAction>,
    head_rx: Receiver<HeadAction>,
    /// Serial this configuration was created with (WLR-16): re-validated in
    /// Apply/Test because a broadcast between create and apply voids it.
    serial: u32,
    /// Set by DisableHead (WLR-2). Interior mutability: Dispatch gives &self.
    disabled: AtomicBool,
    /// Count of enable_head calls (WLR-10): >1 on a single-output config is
    /// a duplicate — warned, not a fatal post_error (safer for XFCE).
    enable_count: AtomicUsize,
}

/// Drop a finished configuration object from the pending list (WLR-17).
#[cfg(feature = "smithay_android")]
fn forget_config(state: &mut AndroidSeatRuntime, resource: &ZwlrOutputConfigurationV1) {
    use smithay::reexports::wayland_server::Resource;
    let id = resource.id();
    state
        .output_management_state
        .pending_configs
        .retain(|c| c.is_alive() && c.id() != id);
}

#[cfg(feature = "smithay_android")]
struct ConfigHeadUserData {
    tx: Sender<HeadAction>,
}

// ── Manager global binding ───────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::GlobalDispatch2<ZwlrOutputManagerV1, AndroidSeatRuntime>
    for smithay::wayland::GlobalData
{
    fn bind(
        &self,
        state: &mut AndroidSeatRuntime,
        handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrOutputManagerV1>,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        log::info!("SmithayRuntime: wlr-output-management manager bound");

        let output = &state.output;
        let current_mode = output.current_mode().unwrap_or(smithay::output::Mode {
            size: (1080, 1920).into(),
            refresh: 60000,
        });
        let pp = output.physical_properties();
        let location = output.current_location();
        let scale_val = output.current_scale().fractional_scale();
        let transform = output.current_transform();

        // Version clamp: head v4 / mode v3 are the maxima; a client bound
        // at a lower manager version must receive objects at its own
        // version, otherwise it sees events it never negotiated (server-side
        // protocol error). The manager is initialized first so its bound
        // version can be read back.
        let manager = data_init.init(resource, MgrUserData);
        let manager_version = {
            use smithay::reexports::wayland_server::Resource;
            manager.version()
        };
        let head_version = manager_version.min(4);
        let mode_version = manager_version.min(3);
        let head = match client
            .create_resource::<ZwlrOutputHeadV1, HeadUserData, AndroidSeatRuntime>(
                handle,
                head_version,
                HeadUserData,
            ) {
            Ok(h) => h,
            Err(e) => {
                log::error!("SmithayRuntime: failed to create head resource: {:?}", e);
                return;
            }
        };

        let mode = match client
            .create_resource::<ZwlrOutputModeV1, ModeUserData, AndroidSeatRuntime>(
                handle,
                mode_version,
                ModeUserData {
                    width: current_mode.size.w,
                    height: current_mode.size.h,
                    refresh: current_mode.refresh,
                },
            ) {
            Ok(m) => m,
            Err(e) => {
                log::error!("SmithayRuntime: failed to create mode resource: {:?}", e);
                return;
            }
        };

        manager.head(&head);
        head.mode(&mode);

        mode.size(current_mode.size.w, current_mode.size.h);
        mode.refresh(current_mode.refresh);
        mode.preferred();

        head.name(output.name().to_string());
        head.description(format!("{} {}", pp.make, pp.model));
        {
            let w = pp.size.w;
            let h = pp.size.h;
            if w > 0 && h > 0 {
                head.physical_size(w, h);
            }
        }
        head.enabled(1);
        head.current_mode(&mode);
        head.position(location.x, location.y);
        head.transform(transform.into());
        head.scale(scale_val);
        // WLR-8: only when non-empty (wlroots sends make/model/serial solely
        // if present; v2+ events — never send to a v1 head).
        let head_v2 = {
            use smithay::reexports::wayland_server::Resource;
            head.version() >= 2
        };
        if head_v2 && !pp.make.is_empty() {
            head.make(pp.make.clone());
        }
        if head_v2 && !pp.model.is_empty() {
            head.model(pp.model.clone());
        }
        if head_v2 && !pp.serial_number.is_empty() {
            head.serial_number(pp.serial_number.clone());
        }

        let serial = state.output_management_state.serial;
        manager.done(serial);
        // Remember the triple for live re-broadcast after apply.
        state.output_management_state.clients.push(BoundOutputClient {
            manager: manager.clone(),
            head: head.clone(),
            mode: mode.clone(),
        });

        log::info!(
            "SmithayRuntime: wlr-output-management head '{}' {}x{} scale={:.1}",
            output.name(),
            current_mode.size.w,
            current_mode.size.h,
            scale_val,
        );
    }
}

// ── Manager dispatch ─────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrOutputManagerV1, AndroidSeatRuntime> for MgrUserData {
    fn request(
        &self,
        _state: &mut AndroidSeatRuntime,
        _client: &Client,
        _resource: &ZwlrOutputManagerV1,
        request: zwlr_output_manager_v1::Request,
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                // Stale serials must be cancelled (cosmic wlr.rs:83-97 pattern)
                // so the client re-reads current state instead of applying
                // against an outdated snapshot.
                if serial != _state.output_management_state.serial {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management create_configuration with stale serial={} (current={}), cancelling",
                        serial,
                        _state.output_management_state.serial,
                    );
                    let (chtx, chrx) = crossbeam_channel::unbounded();
                    let conf: ZwlrOutputConfigurationV1 = data_init.init(id, ConfigUserData {
                        head_tx: chtx,
                        head_rx: chrx,
                        serial,
                        disabled: AtomicBool::new(false),
                        enable_count: AtomicUsize::new(0),
                    });
                    conf.cancelled();
                    return;
                }
                log::info!(
                    "SmithayRuntime: wlr-output-management create_configuration serial={}",
                    serial
                );
                let (head_tx, head_rx) = crossbeam_channel::unbounded();
                let conf: ZwlrOutputConfigurationV1 = data_init.init(id, ConfigUserData {
                    head_tx,
                    head_rx,
                    serial,
                    disabled: AtomicBool::new(false),
                    enable_count: AtomicUsize::new(0),
                });
                // Tracked for post-broadcast cancelled() (WLR-17, niri pattern).
                _state.output_management_state.pending_configs.push(conf);
            }
            zwlr_output_manager_v1::Request::Stop => {
                // WLR-9: manager finished — client must not wait. Drop it so
                // no further broadcast targets a dead manager.
                log::info!("SmithayRuntime: wlr-output-management stop");
                _resource.finished();
                {
                    use smithay::reexports::wayland_server::Resource;
                    let id = _resource.id();
                    _state.output_management_state.clients.retain(|c| {
                        c.manager.is_alive() && c.manager.id() != id
                    });
                }
            }
            _ => {}
        }
    }
}

// ── Head dispatch ────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrOutputHeadV1, AndroidSeatRuntime> for HeadUserData {
    fn request(
        &self,
        _state: &mut AndroidSeatRuntime,
        _client: &Client,
        _resource: &ZwlrOutputHeadV1,
        request: zwlr_output_head_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_output_head_v1::Request::Release => {}
            _ => {}
        }
    }
}

// ── Mode dispatch ────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrOutputModeV1, AndroidSeatRuntime> for ModeUserData {
    fn request(
        &self,
        _state: &mut AndroidSeatRuntime,
        _client: &Client,
        _resource: &ZwlrOutputModeV1,
        request: zwlr_output_mode_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_output_mode_v1::Request::Release => {}
            _ => {}
        }
    }
}

// ── Configuration dispatch ───────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrOutputConfigurationV1, AndroidSeatRuntime> for ConfigUserData {
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        _client: &Client,
        resource: &ZwlrOutputConfigurationV1,
        request: zwlr_output_configuration_v1::Request,
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_output_configuration_v1::Request::EnableHead { id, head: _ } => {
                log::info!("SmithayRuntime: wlr-output-management enable_head");
                // WLR-10: duplicate enable_head on a single-output config is
                // silently tolerated (warn only) — post_error would kill XFCE.
                let n = self.enable_count.fetch_add(1, Ordering::Relaxed) + 1;
                if n > 1 {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management duplicate enable_head #{} (tolerated)",
                        n
                    );
                }
                data_init.init(
                    id,
                    ConfigHeadUserData {
                        tx: self.head_tx.clone(),
                    },
                );
            }
            zwlr_output_configuration_v1::Request::DisableHead { .. } => {
                // WLR-2: tracked, not dropped. Single physical output can
                // never go dark, so Apply with this set answers failed().
                log::info!("SmithayRuntime: wlr-output-management disable_head");
                self.disabled.store(true, Ordering::Relaxed);
            }
            zwlr_output_configuration_v1::Request::Apply => {
                log::info!("SmithayRuntime: wlr-output-management apply");

                // WLR-16: a broadcast between create and apply voids the
                // snapshot — re-validate here (wlroots config_validate_serial
                // pattern), not just at creation.
                if self.serial != state.output_management_state.serial {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management apply with stale serial={} (current={}), cancelling",
                        self.serial,
                        state.output_management_state.serial,
                    );
                    forget_config(state, resource);
                    resource.cancelled();
                    return;
                }
                // WLR-2: single output cannot be disabled.
                if self.disabled.load(Ordering::Relaxed) {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management apply disables the only head, failed()"
                    );
                    forget_config(state, resource);
                    resource.failed();
                    return;
                }

                let mut new_mode: Option<(i32, i32, i32)> = None;
                let mut new_scale: Option<f64> = None;
                let mut new_position: Option<(i32, i32)> = None;

                for action in self.head_rx.try_iter() {
                    match action {
                        HeadAction::SetCustomMode(w, h, refresh) => {
                            log::info!("  -> set_custom_mode {}x{}@{}", w, h, refresh);
                            new_mode = Some((w, h, refresh));
                        }
                        HeadAction::SetPosition(x, y) => {
                            log::info!("  -> set_position {},{}", x, y);
                            new_position = Some((x, y));
                        }
                        HeadAction::SetTransform(t) => {
                            log::info!("  -> set_transform {} (ignored, fixed Normal)", t);
                        }
                        HeadAction::SetScale(s) => {
                            log::info!("  -> set_scale {}", s);
                            new_scale = Some(s);
                        }
                        HeadAction::SetAdaptiveSync(enabled) => {
                            log::info!("  -> set_adaptive_sync {} (ignored)", enabled);
                        }
                    }
                }

                // Determine effective resolution: use new if provided, otherwise current
                let (w, h, req_refresh) = match new_mode {
                    Some((w, h, refresh)) => (w, h, refresh),
                    None => {
                        let current = state.output.current_mode().unwrap_or(smithay::output::Mode {
                            size: (1080, 2296).into(),
                            refresh: 60000,
                        });
                        (current.size.w, current.size.h, current.refresh)
                    }
                };

                log::info!(
                    "  -> applying mode {}x{} scale={:?} position={:?}",
                    w, h, new_scale, new_position,
                );

                // WLR-1/WLR-14: validate BEFORE touching state. An impossible
                // request must failed(), never succeeded() + poisoned pending.
                // Bounds shared with Test via valid_mode/valid_scale (P2-3).
                if !valid_mode(w, h, req_refresh) {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management apply invalid mode {}x{}@{}, failed()",
                        w, h, req_refresh
                    );
                    forget_config(state, resource);
                    resource.failed();
                    return;
                }
                if let Some(s) = new_scale {
                    if !valid_scale(s) {
                        log::warn!(
                            "SmithayRuntime: wlr-output-management apply invalid scale {}, failed()",
                            s
                        );
                        forget_config(state, resource);
                        resource.failed();
                        return;
                    }
                }

                // Forget BEFORE update_output_mode broadcasts: the broadcast
                // cancels every pending config (WLR-17), and this one is
                // already being applied — it must not receive cancelled().
                forget_config(state, resource);
                let (_, _, changed) = state.update_output_mode(w, h, new_scale);
                // WLR-15: no-op Apply still promised succeeded() below, and
                // done-waiting dialogs (XFCE modal, no test ever sent) stall
                // without a fresh done. update_output_mode deliberately
                // emits nothing on no-op (storm guard), so broadcast here:
                // identical state, new serial — the client re-reads, finds
                // no delta, and does NOT re-apply (no cancelled flag set).
                if !changed {
                    OutputManagementState::broadcast_output_state(state);
                }
                // Guest-driven resize: queue the new viewport for the compositor
                // loop's backend_state (same value host paths assign directly).
                // Values are validated positive above, so compositor-side
                // poisoning (G-3) is impossible from this path.
                state.pending_backend_surface_size = Some((w, h));
                // TODO: apply position (state.space.map_output) when multi-output is supported

                resource.succeeded();
            }
            zwlr_output_configuration_v1::Request::Test => {
                log::info!("SmithayRuntime: wlr-output-management test");

                // WLR-16: same stale-serial guard as Apply.
                if self.serial != state.output_management_state.serial {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management test with stale serial={} (current={}), cancelling",
                        self.serial,
                        state.output_management_state.serial,
                    );
                    forget_config(state, resource);
                    resource.cancelled();
                    return;
                }
                if self.disabled.load(Ordering::Relaxed) {
                    log::warn!(
                        "SmithayRuntime: wlr-output-management test disables the only head, failed()"
                    );
                    forget_config(state, resource);
                    resource.failed();
                    return;
                }

                // Collect first: `try_iter` drains the channel, and a bare
                // drain here would leave a subsequent Apply on the same
                // configuration object with nothing to apply. Validate the
                // collected actions, then re-queue them untouched.
                // WLR-4 (deliberate deviation, do NOT "fix"): wlroots/niri
                // finalize the config on test (AlreadyUsed on later apply),
                // but test-then-apply on one object is friendlier to settings
                // UIs, so we re-queue instead of consuming.
                let actions: Vec<HeadAction> = self.head_rx.try_iter().collect();
                let mut valid = true;
                for action in &actions {
                    match action {
                        HeadAction::SetCustomMode(w, h, refresh) => {
                            // Bounds shared with Apply via valid_mode (P2-3).
                            if !valid_mode(*w, *h, *refresh) {
                                log::warn!("  -> test FAILED: invalid mode {}x{}@{}", w, h, refresh);
                                valid = false;
                            } else {
                                log::info!("  -> test set_custom_mode {}x{}@{} (valid)", w, h, refresh);
                            }
                        }
                        HeadAction::SetPosition(x, y) => {
                            log::info!("  -> test set_position {},{} (valid)", x, y);
                        }
                        HeadAction::SetTransform(t) => {
                            log::info!("  -> test set_transform {} (valid, ignored)", t);
                        }
                        HeadAction::SetScale(s) => {
                            // Bounds shared with Apply via valid_scale (P2-3).
                            if !valid_scale(*s) {
                                log::warn!("  -> test FAILED: invalid scale {}", s);
                                valid = false;
                            } else {
                                log::info!("  -> test set_scale {} (valid)", s);
                            }
                        }
                        HeadAction::SetAdaptiveSync(enabled) => {
                            log::info!("  -> test set_adaptive_sync {} (ignored)", enabled);
                        }
                    }
                }

                if valid {
                    forget_config(state, resource);
                    resource.succeeded();
                } else {
                    forget_config(state, resource);
                    resource.failed();
                }
                // Re-queue untouched: test must not consume what a later
                // Apply on the same configuration object needs.
                // Deliberately NOT re-tracked: succeeded()/failed() above is
                // already terminal, and a later broadcast would otherwise
                // deliver a second terminal (cancelled) on a completed
                // object — a protocol violation. Staleness before a later
                // Apply is still caught by Apply's own WLR-16 serial check.
                for action in actions {
                    let _ = self.head_tx.send(action);
                }
            }
            zwlr_output_configuration_v1::Request::Destroy => {
                forget_config(state, resource);
            }
            _ => {}
        }
    }
}

// ── Shared validation (P2-3): ONE rule for Test and Apply so they can
// never drift again. Bounds: modes 1..=8192px (absurd sizes fail in EGL
// only — reject early instead), refresh >= 0 (0 = "unspecified" per spec
// xml:566-577), scale finite in (0, 5].
#[cfg(feature = "smithay_android")]
const MAX_OUTPUT_DIM: i32 = 8192;
#[cfg(feature = "smithay_android")]
const MAX_OUTPUT_SCALE: f64 = 5.0;

#[cfg(feature = "smithay_android")]
fn valid_mode(w: i32, h: i32, refresh: i32) -> bool {
    (1..=MAX_OUTPUT_DIM).contains(&w)
        && (1..=MAX_OUTPUT_DIM).contains(&h)
        && refresh >= 0
}

#[cfg(feature = "smithay_android")]
fn valid_scale(s: f64) -> bool {
    s.is_finite() && s > 0.0 && s <= MAX_OUTPUT_SCALE
}

// ── Head configuration dispatch ──────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl smithay::wayland::Dispatch2<ZwlrOutputConfigurationHeadV1, AndroidSeatRuntime>
    for ConfigHeadUserData
{
    fn request(
        &self,
        state: &mut AndroidSeatRuntime,
        _client: &Client,
        _resource: &ZwlrOutputConfigurationHeadV1,
        request: zwlr_output_configuration_head_v1::Request,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, AndroidSeatRuntime>,
    ) {
        match request {
            zwlr_output_configuration_head_v1::Request::SetMode { mode } => {
                // WLR-12: single advertised mode object. The bind-time
                // ModeUserData snapshot goes stale after any resize, and the
                // old (1080,2308) fallback could apply a size nobody asked
                // for — so resolve against the LIVE mode. Membership check
                // (INVALID_MODE) is deliberately skipped: silent coercion is
                // safer for XFCE than post_error killing the client.
                use smithay::reexports::wayland_server::Resource;
                let live = state.output.current_mode().map(|m| {
                    (m.size.w, m.size.h, m.refresh)
                });
                let (w, h, refresh) = mode
                    .data::<ModeUserData>()
                    .map(|d| {
                        // Trust the snapshot only while it matches live;
                        // otherwise the client is re-applying a dead object.
                        match live {
                            Some((lw, lh, _)) if d.width == lw && d.height == lh => {
                                (d.width, d.height, d.refresh)
                            }
                            Some((lw, lh, lr)) => {
                                log::warn!(
                                    "SmithayRuntime: wlr-output-management set_mode refers to stale {}x{}@{}, using live {}x{}@{}",
                                    d.width, d.height, d.refresh, lw, lh, lr
                                );
                                (lw, lh, lr)
                            }
                            None => (d.width, d.height, d.refresh),
                        }
                    })
                    .or(live)
                    .unwrap_or((1080, 2308, 60000));
                log::info!(
                    "SmithayRuntime: wlr-output-management set_mode {}x{}@{}",
                    w,
                    h,
                    refresh
                );
                let _ = self.tx.send(HeadAction::SetCustomMode(w, h, refresh));
            }
            zwlr_output_configuration_head_v1::Request::SetCustomMode {
                width,
                height,
                refresh,
            } => {
                log::info!(
                    "SmithayRuntime: wlr-output-management set_custom_mode {}x{}@{}",
                    width,
                    height,
                    refresh
                );
                let _ = self
                    .tx
                    .send(HeadAction::SetCustomMode(width, height, refresh));
            }
            zwlr_output_configuration_head_v1::Request::SetPosition { x, y } => {
                log::info!(
                    "SmithayRuntime: wlr-output-management set_position {},{}",
                    x,
                    y
                );
                let _ = self.tx.send(HeadAction::SetPosition(x, y));
            }
            zwlr_output_configuration_head_v1::Request::SetTransform { transform } => {
                let val: i32 = match transform {
                    WEnum::Value(t) => match t {
                        WlTransform::Normal => 0,
                        WlTransform::_90 => 1,
                        WlTransform::_180 => 2,
                        WlTransform::_270 => 3,
                        WlTransform::Flipped => 4,
                        WlTransform::Flipped90 => 5,
                        WlTransform::Flipped180 => 6,
                        WlTransform::Flipped270 => 7,
                        _ => 0,
                    },
                    WEnum::Unknown(v) => v as i32,
                };
                log::info!(
                    "SmithayRuntime: wlr-output-management set_transform {}",
                    val
                );
                let _ = self.tx.send(HeadAction::SetTransform(val));
            }
            zwlr_output_configuration_head_v1::Request::SetScale { scale } => {
                log::info!("SmithayRuntime: wlr-output-management set_scale {}", scale);
                let _ = self.tx.send(HeadAction::SetScale(scale));
            }
            zwlr_output_configuration_head_v1::Request::SetAdaptiveSync { state } => {
                // P3-7 (documented): fixed-rate panel — the value is logged
                // but always coerced to false (labwc applies it; we cannot
                // promise VRR). succeeded() on such a request therefore
                // means "mode+scale applied, sync mode unchanged".
                log::info!(
                    "SmithayRuntime: wlr-output-management set_adaptive_sync {:?} (coerced to off: fixed-rate panel)",
                    state
                );
                let _ = self.tx.send(HeadAction::SetAdaptiveSync(false));
            }
            _ => {}
        }
    }
}

// ── Delegate ──────────────────────────────────────────────────────────────────
// NOTE: delegate_dispatch2! is already called in runtime_state.rs
