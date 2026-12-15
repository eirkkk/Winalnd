#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::{AndroidSeatRuntime, WinlandInputMode};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::server::WaylandClientState;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::shell::WindowElement;
#[cfg(feature = "smithay_android")]
use smithay::backend::renderer::utils::on_commit_buffer_handler;
#[cfg(feature = "smithay_android")]
use smithay::desktop::space::SpaceElement;
#[cfg(feature = "smithay_android")]
use smithay::desktop::utils::send_frames_surface_tree;
#[cfg(feature = "smithay_android")]
use smithay::desktop::{PopupKind, Window};
#[cfg(feature = "smithay_android")]
use smithay::input::dnd::{DndGrabHandler, DnDGrab, DndTarget, GrabType, Source};
#[cfg(feature = "smithay_android")]
use smithay::input::pointer::CursorImageStatus;
#[cfg(feature = "smithay_android")]
use smithay::input::pointer::{Focus, PointerHandle};
#[cfg(feature = "smithay_android")]
use smithay::input::{Seat, SeatHandler, SeatState};
#[cfg(feature = "smithay_android")]
use smithay::output::{Mode as OutputMode, Output};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_buffer;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_seat;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::{Client, Resource};
#[cfg(feature = "smithay_android")]
use smithay::utils::{Logical, Point, Rectangle, Serial, SERIAL_COUNTER};
#[cfg(feature = "smithay_android")]
use smithay::wayland::buffer::BufferHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::compositor::{CompositorClientState, CompositorHandler, CompositorState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::foreign_toplevel_list::{
    ForeignToplevelListHandler, ForeignToplevelListState,
};
#[cfg(feature = "smithay_android")]
use smithay::wayland::fractional_scale::FractionalScaleHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::idle_inhibit::IdleInhibitHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::input_method::{InputMethodHandler, PopupSurface as InputMethodPopup};
#[cfg(feature = "smithay_android")]
use smithay::wayland::output::OutputHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::pointer_constraints::PointerConstraintsHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::data_device::{
    set_data_device_focus, DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler,
};
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState,
};
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::wlr_data_control::{DataControlHandler, DataControlState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::wlr_layer::{LayerSurface, WlrLayerShellHandler, WlrLayerShellState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};
#[cfg(feature = "smithay_android")]
use smithay::wayland::shm::{ShmHandler, ShmState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::tablet_manager::TabletSeatHandler;
#[cfg(feature = "smithay_android")]
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};
#[cfg(feature = "smithay_android")]
use smithay::xwayland::XWaylandClientData;
#[cfg(feature = "smithay_android")]
// تم إزالة FALLBACK_CLIENT_COMPOSITOR_STATE لأنه كان يسبب مشكلة

// ── STG=place helper (DIAG-ONLY, wip-popup-diag): raw vs final loc ──
// Zero behavior: logs only. Takes the positioner BY VALUE (Copy) so it
// can be called from inside with_pending_state closures without a
// re-entrant borrow (which would panic at runtime).
#[cfg(feature = "smithay_android")]
fn stg_place_line(
    ps: &PopupSurface,
    policy: &'static str,
    raw: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    final_geo: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    p: PositionerState,
) {
    crate::android::backend::wayland::seat::AndroidSeatRuntime::stg_emit(
        format!("place:{:?}", ps.wl_surface().id()),
        format!(
            "id={:?} policy={} raw=({},{}) final=({},{})+{}x{} anchor=({},{})+{}x{} gravity={:?} off=({},{}) adjust={:#x}",
            ps.wl_surface().id(),
            policy,
            raw.loc.x, raw.loc.y,
            final_geo.loc.x, final_geo.loc.y, final_geo.size.w, final_geo.size.h,
            p.anchor_rect.loc.x, p.anchor_rect.loc.y,
            p.anchor_rect.size.w, p.anchor_rect.size.h,
            p.gravity, p.offset.x, p.offset.y,
            p.constraint_adjustment.bits()
        ),
        format!(
            "PopupDiag: STG=place frame={} id={:?} policy={} raw=({},{}) final=({},{})+{}x{} anchor=({},{})+{}x{} gravity={:?} off=({},{}) adjust={:#x}",
            crate::android::backend::wayland::seat::AndroidSeatRuntime::stg_frame(),
            ps.wl_surface().id(),
            policy,
            raw.loc.x, raw.loc.y,
            final_geo.loc.x, final_geo.loc.y, final_geo.size.w, final_geo.size.h,
            p.anchor_rect.loc.x, p.anchor_rect.loc.y,
            p.anchor_rect.size.w, p.anchor_rect.size.h,
            p.gravity, p.offset.x, p.offset.y,
            p.constraint_adjustment.bits()
        ),
    );
}

// ── Smithay handler trait implementations ─────────────────────────────────────
#[cfg(feature = "smithay_android")]
impl SeatHandler for AndroidSeatRuntime {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        // C4: suppress client cursor changes during move/resize grab —
        // the grab glyph owns the cursor until release.
        if self.pointer_move_grab.is_some() || self.touch_move_grab.is_some() {
            log::debug!("CursorImg: suppressed during grab");
            return;
        }
        // CursorImg: single diagnostic line (zero behavior) — pinpoints
        // Hidden-senders vs reset paths for the invisible-cursor symptom.
        log::debug!(
            "CursorImg: recv={} mode={:?}",
            match &image {
                CursorImageStatus::Hidden => "Hidden",
                CursorImageStatus::Named(_) => "Named",
                CursorImageStatus::Surface(_) => "Surface",
            },
            self.current_input_mode,
        );
        match &image {
            CursorImageStatus::Hidden => self.last_cursor_mode = "hidden".to_string(),
            CursorImageStatus::Named(icon) => self.last_cursor_mode = format!("named:{:?}", icon),
            CursorImageStatus::Surface(_) => self.last_cursor_mode = "surface".to_string(),
        }
        self.cursor_status = match image {
            CursorImageStatus::Hidden => None,
            other => {
                // Touch mode: never show the cursor — it would distract
                // from the touch-scroll / tap gesture experience.
                if self.current_input_mode == WinlandInputMode::Touch {
                    None
                } else {
                    Some(other)
                }
            }
        };
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|s| self.display_handle.get_client(s.id()).ok());
        set_data_device_focus(&self.display_handle, seat, client);

        if focused.is_none() {
            // labwc parity: fall back to the default arrow (not invisible)
            // outside Touch mode; Touch stays deliberately cursorless.
            // Explicit client Hidden is still honored at send time.
            // C5: never clobber a live client Surface cursor — fallback
            // only when status is None.
            if self.cursor_status.is_some() {
                return;
            }
            if self.current_input_mode == WinlandInputMode::Touch {
                self.cursor_status = None;
            } else {
                self.cursor_status = Some(CursorImageStatus::default_named());
            }
            self.last_cursor_mode = "fallback:named:Default".to_string();
        }
    }
}

#[cfg(feature = "smithay_android")]
impl OutputHandler for AndroidSeatRuntime {
    fn output_bound(&mut self, output: Output, _wl_output: WlOutput) {
        // Intentionally NO change_current_state here. smithay already emits
        // the full initial burst (geometry/mode/scale/done + xdg-output
        // position/size) synchronously on bind. Re-emitting the unchanged
        // current mode+transform shocked half-initialized GTK GdkMonitors
        // (xfce4-display-settings startup SEGV) — the same storm class as
        // the update_output_mode gating. New state flows through
        // update_output_mode / broadcast_output_state only.
        log::debug!(
            "SmithayRuntime: output_bound (initial burst by smithay) {:?}",
            output.name(),
        );
    }
}

#[cfg(feature = "smithay_android")]
impl IdleInhibitHandler for AndroidSeatRuntime {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.insert(surface.clone());
        log::debug!(
            "IdleInhibit: inhibit added (total={}) surface={:?}",
            self.idle_inhibitors.len(),
            surface.id()
        );
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.remove(&surface);
        log::debug!(
            "IdleInhibit: inhibit removed (total={}) surface={:?}",
            self.idle_inhibitors.len(),
            surface.id()
        );
    }
}

#[cfg(feature = "smithay_android")]
impl InputMethodHandler for AndroidSeatRuntime {
    fn new_popup(&mut self, surface: InputMethodPopup) {
        let wl = surface.wl_surface().clone();
        if !self.unmanaged_surfaces.contains(&wl) {
            self.unmanaged_surfaces.push(wl);
        }
        log::debug!("InputMethod: new popup surface registered");
    }

    fn dismiss_popup(&mut self, surface: InputMethodPopup) {
        let wl = surface.wl_surface();
        self.unmanaged_surfaces.retain(|s| s != wl && !self.wl_to_window.contains_key(s));
        if self.focused_surface.as_ref() == Some(wl) {
            self.focused_surface = None;
        }
        log::debug!("InputMethod: popup dismissed");
    }

    fn popup_repositioned(&mut self, _surface: InputMethodPopup) {
        log::debug!("InputMethod: popup repositioned");
    }

    fn parent_geometry(
        &self,
        parent: &WlSurface,
    ) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
        if let Some(window) = self.wl_to_window.get(parent) {
            let elem = WindowElement(window.clone());
            let loc = self.space.element_location(&elem);
            let bbox = elem.bbox();
            if let Some(loc) = loc {
                return smithay::utils::Rectangle::new(
                    (loc.x, loc.y).into(),
                    (bbox.size.w, bbox.size.h).into(),
                );
            }
        }
        let mode = self.output.current_mode().unwrap_or(OutputMode {
            size: (1080, 1920).into(),
            refresh: 60000,
        });
        smithay::utils::Rectangle::new((0, 0).into(), (mode.size.w, mode.size.h).into())
    }
}

#[cfg(feature = "smithay_android")]
impl DataDeviceHandler for AndroidSeatRuntime {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device_state
    }
}

#[cfg(feature = "smithay_android")]
impl DndGrabHandler for AndroidSeatRuntime {
    // DIAG-ONLY (monitoring): the default bodies are no-ops; these log the
    // terminal DnD event with the live state read INSIDE the callback
    // (focus / pressed / touches / last input), so a mid-hold abort names
    // its context instead of vanishing silently. Zero behavior change.
    fn dropped(
        &mut self,
        _target: Option<DndTarget<'_, Self>>,
        validated: bool,
        seat: Seat<Self>,
        location: Point<f64, Logical>,
    ) {
        let _ = seat;
        log::debug!("DndDiag: DROPPED {}", self.dnd_state_line(validated, location));
        self.dnd_icon = None;
    }

    fn cancelled(&mut self, seat: Seat<Self>, location: Point<f64, Logical>) {
        let _ = seat;
        log::debug!("DndDiag: CANCELLED {}", self.dnd_state_line(false, location));
        self.dnd_icon = None;
    }
}

#[cfg(feature = "smithay_android")]
impl WaylandDndGrabHandler for AndroidSeatRuntime {
    // DnD start (anvil pattern, guarded): install a real DnDGrab instead
    // of the default source.cancel(). Guards replace anvil's unwraps — a
    // panic in the compositor is worse than a declined drag. Focus::Keep
    // holds focus on the drag origin while target enter/motion arrive.
    // DIAG linesride along (DndDiag already armed for first appearance).
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        type_: GrabType,
    ) {
        match type_ {
            GrabType::Pointer => {
                let Some(pointer) = seat.get_pointer() else {
                    log::debug!("DndDiag: dnd_requested pointer without pointer handle — declining");
                    source.cancel();
                    return;
                };
                let Some(start_data) = pointer.grab_start_data() else {
                    log::debug!("DndDiag: dnd_requested pointer without grab-start data — declining");
                    source.cancel();
                    return;
                };
                log::debug!("DndDiag: dnd_requested installing pointer grab");
                // Track the icon for the render-only pass (anvil pattern);
                // evict any fallback unmanaged entry so it draws exactly once.
                self.dnd_icon = icon.clone().map(|s| (s, (0, 0).into()));
                if let Some((ref icon_wl, _)) = self.dnd_icon {
                    let icon_wl = icon_wl.clone();
                    self.unmanaged_surfaces.retain(|s| s != &icon_wl);
                }
                pointer.set_grab(
                    self,
                    DnDGrab::new_pointer(&self.display_handle, start_data, source, seat),
                    serial,
                    Focus::Keep,
                );
            }
            GrabType::Touch => {
                let Some(touch) = seat.get_touch() else {
                    log::debug!("DndDiag: dnd_requested touch without touch handle — declining");
                    source.cancel();
                    return;
                };
                let Some(start_data) = touch.grab_start_data() else {
                    log::debug!("DndDiag: dnd_requested touch without grab-start data — declining");
                    source.cancel();
                    return;
                };
                log::debug!("DndDiag: dnd_requested installing touch grab");
                self.dnd_icon = icon.clone().map(|s| (s, (0, 0).into()));
                if let Some((ref icon_wl, _)) = self.dnd_icon {
                    let icon_wl = icon_wl.clone();
                    self.unmanaged_surfaces.retain(|s| s != &icon_wl);
                }
                touch.set_grab(
                    self,
                    DnDGrab::new_touch(&self.display_handle, start_data, source, seat),
                    serial,
                );
            }
        }
    }
}

#[cfg(feature = "smithay_android")]
impl CompositorHandler for AndroidSeatRuntime {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(state) = client.get_data::<WaylandClientState>() {
            &state.compositor_state
        } else if let Some(state) = client.get_data::<XWaylandClientData>() {
            &state.compositor_state
        } else {
            // This path should never be reached: Wayland clients get WaylandClientState
            // from insert_client, XWayland clients get XWaylandClientData from Smithay.
            // The FALLBACK static is safe because it holds default (scale=1.0).
            log::warn!("SmithayRuntime: Client has neither WaylandClientState nor XWaylandClientData, using default fallback");
            static FALLBACK: std::sync::OnceLock<CompositorClientState> =
                std::sync::OnceLock::new();
            FALLBACK.get_or_init(CompositorClientState::default)
        }
    }

    /// Third icon-clear path (dropped/cancelled are the other two): the
    /// client may destroy the icon surface mid-drag. Without this, a stale
    /// handle would render one more frame (or linger if no terminal event
    /// ever arrives).
    fn destroyed(&mut self, surface: &WlSurface) {
        if self
            .dnd_icon
            .as_ref()
            .map(|(s, _)| s == surface)
            .unwrap_or(false)
        {
            log::debug!("DndDiag: icon surface destroyed mid-drag — clearing");
            self.dnd_icon = None;
        }
        // A destroyed popup carries no future: drop its freeze + guard so
        // a recycled surface id can never inherit a stale imposition.
        if self.settled_popups.remove(surface) {
            log::debug!("PopupDiag: UNFREEZE id={:?} reason=destroyed", surface.id());
        }
        self.popup_reconstrained.remove(surface);
        self.popup_imposed.remove(surface);
    }

    fn commit(&mut self, surface: &WlSurface) {
        // DnD icon hotspot accumulation (anvil pattern): attach()/offset
        // buffer_delta rides here. take() is consume-once safe — core moves
        // pending→current before this handler runs (compositor/mod.rs steps
        // 2→4), and nothing else in our tree touches buffer_delta.
        if let Some((icon, off)) = self.dnd_icon.clone() {
            if &icon == surface {
                let delta = smithay::wayland::compositor::with_states(surface, |states| {
                    states
                        .cached_state
                        .get::<smithay::wayland::compositor::SurfaceAttributes>()
                        .current()
                        .buffer_delta
                        .take()
                });
                if let Some(d) = delta {
                    self.dnd_icon = Some((icon, (off.x + d.x, off.y + d.y).into()));
                }
            }
        }
        self.prune_dead_surfaces();
        // Freshness tracking for recreate-coalescing (Chrome-style zombies).
        self.last_commit
            .insert(surface.clone(), std::time::Instant::now());
        // Texture-cache generation: every commit gets a fresh key so the
        // next render re-uploads exactly once, then rebinds for free.
        self.commit_seq_next = self.commit_seq_next.wrapping_add(1).max(1);
        self.commit_seq
            .insert(surface.clone(), self.commit_seq_next);
        // Freeze triage (Phase 1, TEMPORARY): throttled per-surface commit
        // counter so logcat proves whether a frozen window still commits.
        let n = self.commit_diag.get(surface).copied().unwrap_or(0) + 1;
        self.commit_diag.insert(surface.clone(), n);
        if n % 120 == 1 {
            log::debug!("CommitDiag surf={:?} n={}", surface.id(), n);
        }

        // P0 damage snapshot: this commit's rects in BUFFER pixels
        // (Surface × buffer_scale, Buffer as-is) for partial uploads.
        // Overwritten per commit, consumed once by the next uploading
        // render. Clone (few rects); nothing else in our tree reads it.
        let dmg: Vec<(i32, i32, i32, i32)> =
            smithay::wayland::compositor::with_states(surface, |states| {
                let mut attrs = states.cached_state.get::<
                    smithay::wayland::compositor::SurfaceAttributes,
                >();
                let cur = attrs.current();
                let scale = cur.buffer_scale.max(1);
                cur.damage
                    .iter()
                    .map(|d| match d {
                        smithay::wayland::compositor::Damage::Surface(r) => (
                            r.loc.x * scale,
                            r.loc.y * scale,
                            r.size.w * scale,
                            r.size.h * scale,
                        ),
                        smithay::wayland::compositor::Damage::Buffer(r) => {
                            (r.loc.x, r.loc.y, r.size.w, r.size.h)
                        }
                    })
                    .collect()
            });
        if !dmg.is_empty() {
            self.surface_damage.insert(surface.clone(), dmg);
        }

        // Smithay contract: the buffer handler must run FIRST in the commit
        // callback — it feeds RendererSurfaceState.surface_view, which
        // Window::on_commit / bbox_from_surface_tree reads. Running it late
        // left Window::bbox() one commit behind; after a resize drag ends
        // and the client goes quiet, that lag FROZE with bbox smaller than
        // the drawn surface (measured live: 13x9px), and element_under
        // (which pre-filters by the absolute bbox) then dropped all
        // presses on the new right/bottom edges — corners swallowed whole
        // until a reconfigure cycle (maximize/restore) forced fresh commits.
        // Snapshot the raw-buffer presence first: update_buffer() consumes
        // the buffer (take), so the X11 log below must use this.
        let had_buffer = smithay::wayland::compositor::with_states(surface, |states| {
            let mut attrs = states
                .cached_state
                .get::<smithay::wayland::compositor::SurfaceAttributes>();
            attrs.current().buffer.is_some()
        });
        // ── STG=commit + STG=geom (DIAG-ONLY, wip-popup-diag) ──
        // Zero behavior: reads only. Buffer probing (dims/format) runs
        // for popups + toplevels only (the staged subjects); everything
        // else logs buf=? with no probing cost. Change-gated.
        {
            use crate::android::backend::wayland::seat::AndroidSeatRuntime;
            use smithay::wayland::compositor::{with_states, SurfaceAttributes};
            let (kind, gx, gy, gw, gh, committed, pending) = if let Some(w) =
                self.wl_to_window.get(surface)
            {
                let g = w.geometry();
                let toplevel = w.toplevel();
                let committed = toplevel.as_ref().and_then(|t| {
                    t.with_committed_state(|s| s.and_then(|st| st.size.map(|z| (z.w, z.h))))
                });
                let pending = toplevel.as_ref().map(|t| {
                    t.with_pending_state(|st| {
                        st.size
                            .map(|z| (z.w, z.h))
                            .unwrap_or((-1, -1))
                    })
                });
                (
                    "window",
                    g.loc.x,
                    g.loc.y,
                    g.size.w,
                    g.size.h,
                    committed,
                    pending,
                )
            } else if let Some(k) = self.popups.find_popup(surface) {
                let g = k.geometry();
                let (committed, pending) = match &k {
                    smithay::desktop::PopupKind::Xdg(ps) => (
                        ps.with_committed_state(|s| {
                            s.map(|st| (st.geometry.size.w, st.geometry.size.h))
                        }),
                        ps.with_pending_state(|st| {
                            let z = st.geometry.size;
                            (z.w, z.h)
                        }),
                    ),
                    _ => (None, (-1, -1)),
                };
                (
                    "popup",
                    g.loc.x,
                    g.loc.y,
                    g.size.w,
                    g.size.h,
                    committed,
                    Some(pending),
                )
            } else {
                ("other", 0, 0, -1, -1, None, None)
            };
            let probe = kind == "window" || kind == "popup";
            let (bscale, opaque_n, damage_n, vp_dst) = with_states(surface, |states| {
                let mut attrs = states.cached_state.get::<SurfaceAttributes>();
                let cur = attrs.current();
                let vp = states
                    .cached_state
                    .get::<smithay::wayland::viewporter::ViewportCachedState>()
                    .current()
                    .size()
                    .map(|s| (s.w, s.h));
                (
                    cur.buffer_scale.max(1),
                    cur.opaque_region
                        .as_ref()
                        .map(|r| r.rects.len() as i32)
                        .unwrap_or(-1),
                    cur.damage.len() as i32,
                    vp,
                )
            });
            // Buffer dims + format: SHM probe only, popups+toplevels only.
            let (bw, bh, fmt, alpha) = if probe {
                if let Some(buffer) = Self::get_surface_buffer(surface) {
                    if buffer
                        .data::<smithay::wayland::shm::ShmBufferUserData>()
                        .is_some()
                    {
                        let mut out = (-1, -1, "dmabuf?", false);
                        let _ = smithay::wayland::shm::with_buffer_contents(
                            &buffer,
                            |_, _, info| {
                                out = (
                                    info.width as i32,
                                    info.height as i32,
                                    match info.format {
                                        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888 => {
                                            "Argb8888"
                                        }
                                        _ => "opaque-fmt",
                                    },
                                    matches!(
                                        info.format,
                                        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
                                    ),
                                );
                            },
                        );
                        out
                    } else {
                        (-2, -2, "dmabuf", false)
                    }
                } else {
                    (0, 0, "nobuf", false)
                }
            } else {
                (-1, -1, "skip", false)
            };
            let frame = AndroidSeatRuntime::stg_frame();
            AndroidSeatRuntime::stg_emit(
                format!("commit:{:?}", surface.id()),
                format!(
                    "id={:?} kind={} buf={}x{} bscale={} vp={:?} fmt={} alpha={} damage={} opaque_reg={}",
                    surface.id(), kind, bw, bh, bscale, vp_dst, fmt, alpha,
                    damage_n, opaque_n
                ),
                format!(
                    "PopupDiag: STG=commit frame={} id={:?} kind={} buf={}x{} bscale={} vp={:?} fmt={} alpha={} damage={} opaque_reg={}",
                    frame, surface.id(), kind, bw, bh, bscale, vp_dst, fmt, alpha,
                    damage_n, opaque_n
                ),
            );
            // shadow = buf - geo (only when both known).
            let (shw, shh) = if bw > 0 && gw > 0 {
                (bw - gw, bh - gh)
            } else {
                (-1, -1)
            };
            AndroidSeatRuntime::stg_emit(
                format!("geom:{:?}", surface.id()),
                format!(
                    "id={:?} kind={} geo=({},{})+{}x{} content=({},{}) shadow={}x{} committed={:?} pending={:?}",
                    surface.id(), kind, gx, gy, gw, gh, gx, gy, shw, shh,
                    committed, pending
                ),
                format!(
                    "PopupDiag: STG=geom frame={} id={:?} kind={} geo=({},{})+{}x{} content=({},{}) shadow={}x{} committed={:?} pending={:?}",
                    frame, surface.id(), kind, gx, gy, gw, gh, gx, gy, shw, shh,
                    committed, pending
                ),
            );
        }
        on_commit_buffer_handler::<Self>(surface);

        self.popups.commit(surface);

        // P7: flush a stashed reposition once the popup has committed state.
        if let Some((positioner, token)) = self.pending_reposition.remove(surface) {
            let live = self
                .popups
                .find_popup(surface)
                .and_then(|kind| match kind {
                    smithay::desktop::PopupKind::Xdg(ps) if ps.alive() => Some(ps),
                    _ => None,
                });
            if let Some(popup) = live {
                if popup.with_committed_state(|s| s.is_some()) {
                    self.apply_popup_positioner(&popup, positioner);
                    popup.send_repositioned(token);
                    log::info!("SmithayRuntime: stashed reposition flushed token={}", token);
                } else {
                    // Still no ack (spurious commit): keep waiting.
                    self.pending_reposition.insert(surface.clone(), (positioner, token));
                }
            }
            // Dead/untracked popup: entry already removed — stale token dies.
        }

        // Commit-time popup guard: constrain what the client actually
        // committed (render/hit read committed state, not our pending clamp).
        self.reconstrain_committed_popup(surface);

        let is_x11 = self
            .wl_to_window
            .get(surface)
            .and_then(|w| w.x11_surface())
            .is_some();
        let is_new_unmanaged = if let Some(window) = self.wl_to_window.get(surface) {
            window.on_commit();
            // Snapshot owned handles first so the map borrow ends here;
            // everything below needs &mut self.
            let toplevel = window.toplevel().cloned();
            let elem = WindowElement(window.clone());
            // xdg #1+#5: apply an armed relocate once the client acks a
            // serial >= the arming configure — the commit-driven move.
            if let Some((target, armed)) = self.relocate_pending.get(surface).copied() {
                let acked = toplevel.as_ref().and_then(|t| {
                    t.with_cached_state(|s| {
                        s.last_acked.as_ref().map(|c| (c.serial, c.state.states.contains(xdg_toplevel::State::Maximized)))
                    })
                });
                // MAXPOS probe (no behavior change): committed size + last
                // acked serial at decision time.
                let committed_sz = toplevel.as_ref().and_then(|t| {
                    t.with_committed_state(|s| {
                        s.as_ref().and_then(|st| st.size.map(|z| (z.w, z.h)))
                    })
                });
                let acked_serial =
                    acked.as_ref().map(|(s, _)| u32::from(*s));
                if let Some((serial, acked_max)) = acked {
                    if serial >= armed {
                        self.relocate_pending.remove(surface);
                        if !acked_max {
                            // Unmaximize landed: restore record consumed.
                            self.maximize_restore.remove(surface);
                        }
                        self.space.relocate_element(&elem, target);
                        log::info!(
                            "SmithayRuntime: relocate applied on ack id={:?} serial={} max={}",
                            surface.id(), u32::from(serial), acked_max
                        );
                        log::debug!(
                            "MAXPOS relocate applied id={:?} target={:?} committed={:?} acked_serial={}",
                            surface.id(), target, committed_sz, u32::from(serial)
                        );
                    } else {
                        log::debug!(
                            "MAXPOS relocate skipped id={:?} target={:?} committed={:?} acked_serial={:?} armed={} reason=serial-stale",
                            surface.id(), target, committed_sz, acked_serial, u32::from(armed)
                        );
                    }
                } else {
                    log::debug!(
                        "MAXPOS relocate skipped id={:?} target={:?} committed={:?} acked_serial={:?} armed={} reason=no-ack-yet",
                        surface.id(), target, committed_sz, acked_serial, u32::from(armed)
                    );
                }
            }
            // xdg #3: apply early max/fullscreen requests remembered by the
            // #4 guard, now that committed state exists. Re-entering the
            // request fns is safe: the guard passes this time.
            if let Some((want_max, want_full)) = self.pending_early_state.remove(surface) {
                if let Some(t) = toplevel {
                    if t.with_committed_state(|s| s.is_some()) {
                        if want_full {
                            self.fullscreen_request(t.clone(), None);
                        }
                        if want_max {
                            self.maximize_request(t);
                        }
                        log::info!(
                            "SmithayRuntime: early state applied id={:?} max={} full={}",
                            surface.id(), want_max, want_full
                        );
                    } else {
                        // No ack yet (spurious commit): keep waiting.
                        self.pending_early_state.insert(surface.clone(), (want_max, want_full));
                    }
                }
            }
            // Auto-fit: a floating window that outgrew the usable area
            // after placement (client resize, e.g. games) maximizes once.
            // User-resize grabs already clamp to the output, so this only
            // fires on client-initiated growth; a manual unmaximize opts
            // out permanently via auto_maximized. Skipped while locked.
            // (Fresh map snapshot, not `window` above: its borrow spans
            // &mut calls below and must have ended.)
            // Settle check FIRST, independent of sizes: committed OR
            // pending Maximized/Fullscreen means already maximizing (the
            // ack/configure is in flight) — re-firing per commit looped
            // forever with fresh serials.
            if !self.session_locked {
                if let Some(t) = self
                    .wl_to_window
                    .get(surface)
                    .and_then(|w| w.toplevel().cloned())
                {
                    // Settled (already maximizing): committed OR pending
                    // Maximized/Fullscreen. Pending covers the in-flight
                    // configure before its ack lands; without this the
                    // buffer check below re-fires every commit forever.
                    let settled = t.with_committed_state(|s| {
                        s.as_ref()
                            .map(|st| {
                                st.states.contains(xdg_toplevel::State::Maximized)
                                    || st.states.contains(xdg_toplevel::State::Fullscreen)
                            })
                            .unwrap_or(false)
                    }) || t.with_pending_state(|s| {
                        s.states.contains(xdg_toplevel::State::Maximized)
                            || s.states.contains(xdg_toplevel::State::Fullscreen)
                    });
                    if settled {
                        // Already maximizing (acked or in flight): skip the
                        // size checks below entirely (this arm is not a loop;
                        // there is nothing to `continue`).
                    } else {
                        let committed = t.with_committed_state(|s| {
                            s.as_ref().and_then(|st| st.size.map(|z| (z.w, z.h)))
                        });
                    // Live buffer size: ground truth of drawn overflow.
                    // Committed xdg size may lag or stay None while the
                    // client already draws bigger (games responding to
                    // bounds-only configures).
                    let buf_dims =
                        crate::android::backend::wayland::seat::AndroidSeatRuntime::buffer_dims(
                            surface,
                        );
                    let (uw, uh) = self.usable_screen_size();
                    let committed_over = committed
                        .map(|(w, h)| Self::substantial_overflow(w, h, uw, uh))
                        .unwrap_or(false);
                    let buffer_over = buf_dims
                        .map(|(w, h)| {
                            w > 0 && h > 0 && Self::substantial_overflow(w, h, uw, uh)
                        })
                        .unwrap_or(false);
                    let over = committed_over || buffer_over;
                    if over {
                        let opted = self.auto_maximized.contains(surface);
                        log::info!(
                            "SmithayRuntime: AUTOFIT-EVAL id={:?} committed={:?} buf={:?} usable={}x{} opted={}",
                            surface.id(), committed, buf_dims, uw, uh, opted
                        );
                        if !opted {
                            log::info!(
                                "SmithayRuntime: auto-fit maximize id={:?} (outgrew usable)",
                                surface.id()
                            );
                            self.maximize_request(t);
                        }
                    }
                    }
                }
            }
            false
        } else if !self.unmanaged_surfaces.contains(surface) {
            // XDG popups render via the popup passes (space/layer loops from
            // PopupManager::popups_for_surface). Pushing them here too draws
            // a ghost duplicate at the fallback origin. IME popups keep the
            // legacy unmanaged path (no popup-tree rendering covers them).
            // DnD icon likewise: render-only via the dedicated icon pass at
            // pointer+offset (never the (0,top) fallback, never hit-test).
            let is_xdg_popup = matches!(
                self.popups.find_popup(surface),
                Some(smithay::desktop::PopupKind::Xdg(_))
            );
            let is_dnd_icon = self
                .dnd_icon
                .as_ref()
                .map(|(s, _)| s == surface)
                .unwrap_or(false);
            if is_xdg_popup || is_dnd_icon {
                false
            } else {
                self.unmanaged_surfaces.push(surface.clone());
                true
            }
        } else {
            false
        };

        if is_x11 {
            // had_buffer was snapshotted at the top of commit(), before
            // on_commit_buffer_handler consumed the raw buffer.
            log::info!(
                "XWayland commit: surface={:?} has_buffer={}",
                surface.id(),
                had_buffer,
            );
        }

        if is_new_unmanaged {
            // Layer-shell path via Smithay LayerMap (niri pattern):
            // map_layer on creation, arrange() before any configure, and
            // initial configure only if none was sent yet. arrange() itself
            // sends follow-up configures when size changes.
            let wlr_layer = self
                .layer_shell_state
                .layer_surfaces()
                .find(|l| l.wl_surface() == surface);
            if let Some(wlr) = wlr_layer {
                use smithay::desktop::{layer_map_for_output, LayerSurface as DesktopLayerSurface};
                use smithay::wayland::compositor::with_states;
                use smithay::wayland::shell::wlr_layer::LayerSurfaceData;

                // Ensure a Desktop handle exists (normally created in
                // new_layer_surface where the namespace is known).
                if !self.desktop_layers.contains_key(surface) {
                    log::warn!(
                        "SmithayRuntime: layer commit without desktop handle, creating with empty namespace id={:?}",
                        surface.id()
                    );
                    self.desktop_layers.insert(
                        surface.clone(),
                        DesktopLayerSurface::new(wlr.clone(), String::new()),
                    );
                }
                // map_layer is idempotent; arrange() recomputes zone/geometry.
                {
                    let output = self.output.clone();
                    let mut map = layer_map_for_output(&output);
                    if let Some(handle) = self.desktop_layers.get(surface) {
                        let _ = map.map_layer(handle);
                    }
                    map.arrange();
                }
                // Initial configure handshake (vendored arrange() never
                // configures before the first commit).
                let initial_sent = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<LayerSurfaceData>()
                        .map(|d| d.lock().unwrap().initial_configure_sent)
                        .unwrap_or(true)
                });
                if !initial_sent {
                    wlr.send_configure();
                }
                if let Some(geo) = self.layer_geometry_for_wl(surface) {
                    log::info!(
                        "SmithayRuntime: layer-surface arranged {:?} id={:?}",
                        geo,
                        surface.id(),
                    );
                }

                // Panels/launchers asking for keyboard focus get it when
                // nothing else holds focus (exclusive/on-demand only).
                use smithay::wayland::shell::wlr_layer::KeyboardInteractivity;
                let kbd = wlr.with_cached_state(|cached| cached.keyboard_interactivity);
                if matches!(
                    kbd,
                    KeyboardInteractivity::Exclusive | KeyboardInteractivity::OnDemand
                ) && self.focused_surface.is_none()
                {
                    if let Some(keyboard) = self.keyboard.clone() {
                        keyboard.set_focus(
                            self,
                            Some(surface.clone()),
                            SERIAL_COUNTER.next_serial(),
                        );
                        log::info!(
                            "SmithayRuntime: layer-surface took keyboard focus ({:?})",
                            kbd
                        );
                    }
                }
            }
        } else if self.desktop_layers.contains_key(surface) {
            // Follow-up commits for mapped layers: re-arrange so zone and
            // geometry track exclusive-zone / size changes.
            use smithay::desktop::layer_map_for_output;
            let output = self.output.clone();
            layer_map_for_output(&output).arrange();
        }

        // التركيز التلقائي فقط إذا كان السطح من نوع toplevel وليس layer أو unmanaged من نوع آخر
        let is_toplevel = self.wl_to_window.contains_key(surface);
        let is_layer = self
            .layer_shell_state
            .layer_surfaces()
            .any(|l| l.wl_surface() == surface);
        if self.focused_surface.is_none() && !self.session_locked && surface.is_alive() && is_toplevel && !is_layer {
            self.focused_surface = Some(surface.clone());
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, Some(surface.clone()), SERIAL_COUNTER.next_serial());
            }
            log::info!(
                "SmithayRuntime: auto-focused first committed toplevel surface id={:?}",
                surface.id()
            );
        }

        // Buffer handler now runs at the top of commit() (see above):
        // surface_view / bbox are fresh by the time we reach this point.

        // Deferred placement for floating windows (see new_toplevel).
        self.initial_placement_step(surface);

        // WinSpace unified diagnostic (measurement only, no behavior
        // change): `open` = first commit carrying real content;
        // `post_first_resize` = first commit after a resize configure
        // was sent (flag armed in apply_*_manipulate, consumed here).
        // All fields are read synchronously inside emit_winspace, so one
        // line is one instant across every source.
        if self.wl_to_window.contains_key(surface) {
            if self.winspace_armed.remove(surface) {
                if self.resize_sync_logged.insert(surface.clone()) {
                    self.emit_winspace("post_first_resize", surface);
                } else {
                    log::debug!(
                        "WinSpace: post_first_resize suppressed (already logged) wl={:?}",
                        surface.id()
                    );
                }
            } else if self.winspace_open_logged.insert(surface.clone()) {
                // Unconditional first commit per surface: gating `open` on
                // non-empty bbox permanently lost single-commit windows
                // (bbox lags one commit behind in this tree) with no trace.
                self.emit_winspace("open", surface);
            }
        }

        send_frames_surface_tree(
            surface,
            &self.output,
            std::time::Duration::ZERO,
            None,
            |_, _| Some(self.output.clone()),
        );

        // No direct render_all() here: the paced compositor loop renders
        // within ~1 frame anyway. Rendering synchronously per commit
        // duplicated the loop's full render and stalled protocol dispatch.
        // Signal the loop instead (idle frame-skip counter).
        crate::android::backend::wayland::engine_timing::note_commit();

        self.sync_text_input_to_android();
    }
}

#[cfg(feature = "smithay_android")]
impl XdgShellHandler for AndroidSeatRuntime {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let wl_surface = surface.wl_surface().clone();

        let (title, app_id) = smithay::wayland::compositor::with_states(&wl_surface, |states| {
            let data = states.data_map.get::<XdgToplevelSurfaceData>();
            let guard = data.and_then(|d| d.lock().ok());
            let title = guard
                .as_ref()
                .and_then(|g| g.title.clone())
                .unwrap_or_else(|| "Window".to_string());
            let app_id = guard
                .as_ref()
                .and_then(|g| g.app_id.clone())
                .unwrap_or_else(|| "unknown".to_string());
            (title, app_id)
        });

        // Chrome-recreate coalescing: a newcomer whose app_id matches a
        // surface silent for >3s retires that zombie (frozen buffer that
        // would otherwise render on top). Live duplicates keep working.
        {
            let now = std::time::Instant::now();
            let zombie: Option<WlSurface> = self
                .wl_to_window
                .keys()
                .filter(|wl| *wl != &wl_surface)
                .find(|wl| {
                    let same_app =
                        smithay::wayland::compositor::with_states(wl, |states| {
                            states
                                .data_map
                                .get::<XdgToplevelSurfaceData>()
                                .and_then(|d| d.lock().ok())
                                .and_then(|g| g.app_id.clone())
                        })
                        .map(|a| a == app_id)
                        .unwrap_or(false);
                    same_app
                        && self
                            .last_commit
                            .get(*wl)
                            .map(|t| now.duration_since(*t).as_secs() > 3)
                            .unwrap_or(false)
                })
                .map(|wl| (*wl).clone());
            if let Some(old) = zombie {
                log::info!(
                    "SmithayRuntime: coalescing silent duplicate app_id={} id={:?}",
                    app_id,
                    old.id()
                );
                if let Some(toplevel) = self
                    .wl_to_window
                    .get(&old)
                    .and_then(|window| window.toplevel())
                    .cloned()
                {
                    self.toplevel_destroyed(toplevel);
                }
            }
        }

        // Focus policy: a new toplevel takes keyboard focus only when there is
        // no live focused surface, no active popup grab, and the session is
        // not locked. Otherwise it maps in the background (no Activated) so
        // two windows never carry Activated simultaneously and a client can
        // never steal focus over the lock screen.
        let take_focus = !self.session_locked
            && !self.popup_grab_active
            && self
                .focused_surface
                .as_ref()
                .map(|wl| !wl.is_alive() || !self.wl_to_window.contains_key(wl))
                .unwrap_or(true);
        // Only force a state the client itself requested. Otherwise send an
        // initial configure with NO size so the client picks its natural
        // size; placement happens on first sized commit (labwc-style).
        let (req_max, req_full) = surface.with_pending_state(|state| {
            (
                state.states.contains(xdg_toplevel::State::Maximized),
                state.states.contains(xdg_toplevel::State::Fullscreen),
            )
        });
        let (uw, uh) = self.usable_screen_size();
        if req_full || req_max {
            surface.with_pending_state(|state| {
                if take_focus {
                    state.states.set(xdg_toplevel::State::Activated);
                }
                if req_full {
                    state.states.set(xdg_toplevel::State::Fullscreen);
                }
                if req_max {
                    state.states.set(xdg_toplevel::State::Maximized);
                }
                state.size = Some((uw, uh).into());
                state.bounds = Some((uw, uh).into());
            });
        } else {
            surface.with_pending_state(|state| {
                if take_focus {
                    state.states.set(xdg_toplevel::State::Activated);
                }
                state.size = None;
                state.bounds = Some((uw, uh).into());
            });
        }
        surface.send_configure();

        let window = Window::new_wayland_window(surface);
        let elem = WindowElement(window.clone());

        // xdg #2 (corrected scope): map only when we already have a real
        // size (requested max/full). Floating windows map on first sized
        // commit via initial_placement_step -> place_floating_window, so no
        // zero-size flash ever renders. The initial configure above is still
        // sent (a buffer before any configure is a fatal UnconfiguredBuffer).
        if req_full || req_max {
            let pos = Point::<i32, Logical>::from((0, self.reserved_top()));
            self.space.map_element(elem, pos, true);
        }
        self.wl_to_window.insert(wl_surface.clone(), window);
        if !req_full && !req_max {
            self.initial_placement.insert(wl_surface.clone(), 0);
        }

        self.wlr_toplevel_created(&wl_surface, &title, &app_id);
        log::info!("SmithayRuntime: xdg toplevel configured id={:?} app_id={} title={} windows={}", wl_surface.id(), app_id, title, self.wl_to_window.len());
        // Exactly-once guard (mirrors wlr_toplevel_created + x11.rs
        // complete_x11_map): a remap/deferred-commit second creation for the
        // same wl must retire the old ext handle first, otherwise the old
        // handle leaks (no destroyed event) and the tasklist keeps a ghost.
        if let Some(old) = self.foreign_toplevel_handles.remove(&wl_surface) {
            self.foreign_toplevel_list_state.remove_toplevel(&old);
        }
        let ft_handle = self
            .foreign_toplevel_list_state
            .new_toplevel::<Self>(title, app_id);
        ft_handle.send_done();
        self.foreign_toplevel_handles
            .insert(wl_surface.clone(), ft_handle);

        self.focused_surface = if take_focus {
            Some(wl_surface.clone())
        } else {
            self.focused_surface.clone()
        };
        // A previous focus initialization may predate this client's wl_pointer
        // binding. Re-synchronize once on the next Trackpad/key event.
        if take_focus {
            self.trackpad_pointer_initialized = false;

            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, Some(wl_surface.clone()), SERIAL_COUNTER.next_serial());
            }
        }
        // Advertise the current output scale to the new surface immediately
        // (niri send_scale_transform pattern); update_output_mode fans out
        // later changes to all surfaces.
        self.push_preferred_scale_to_surface(&wl_surface);
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        let _wl_surface = surface.wl_surface().clone();
        let popup_geo = positioner.get_geometry();

        // Same-parent pre-dismiss: a fresh menu replaces live siblings so
        // duplicates can never pile up. Ancestors of a nested submenu are
        // kept (walked via the recorded parent chain).
        if let Some(parent_wl) = surface.get_parent_surface() {
            let mut ancestors: Vec<WlSurface> = vec![parent_wl.clone()];
            let mut cur = self.popup_parents.get(&parent_wl).cloned();
            // P8: no depth cap — the chain itself is the cycle detector.
            // Each step must add a distinct surface (finite map, entries
            // written once per popup and cleaned on destroy); a repeat is
            // a client-built parent cycle, truncated with a warn.
            while let Some(p) = cur {
                if ancestors.contains(&p) {
                    log::warn!("SmithayRuntime: popup parent cycle detected, truncating chain");
                    break;
                }
                ancestors.push(p.clone());
                cur = self.popup_parents.get(&p).cloned();
            }
            let siblings: Vec<WlSurface> =
                smithay::desktop::PopupManager::popups_for_surface(&parent_wl)
                    .map(|(popup, _)| popup.wl_surface().clone())
                    .collect();
            for child in siblings {
                if !ancestors.contains(&child) {
                    self.dismiss_popup(&child);
                }
            }
        }

        if let Err(e) = self.popups.track_popup(PopupKind::from(surface.clone())) {
            log::warn!("SmithayRuntime: failed to track popup: {:?}", e);
        }

        // Unconstrain into the usable area before the first configure.
        // Protocol flip→slide→resize (wlr_xdg_positioner.c:340-518) when the
        // client sets constraint_adjustment; legacy unconditional slide
        // otherwise (clients with empty adjustment rely on it).
        let ((px, py), via) = self.popup_parent_origin(&surface);
        // DIAG-ONLY: parent kind + resolving branch + positioner inputs +
        // chain comparison (level-2 breakdown shows as via=fallback or a
        // chain-vs-live mismatch). No behavior change.
        {
            let parent_kind = surface
                .get_parent_surface()
                .map(|p| {
                    if self.wl_to_window.contains_key(&p) {
                        "window"
                    } else if self.desktop_layers.contains_key(&p) {
                        "layer"
                    } else if self.popups.find_popup(&p).is_some() {
                        "popup"
                    } else {
                        "unknown"
                    }
                })
                .unwrap_or("none");
            let chain = surface
                .get_parent_surface()
                .and_then(|p| self.popup_chain_origin(&p))
                .map(|(x, y)| format!("{},{}", x, y))
                .unwrap_or_else(|| "-".to_string());
            let pos_geo = positioner.get_geometry();
            log::debug!(
                "PopupDiag: new_popup id={:?} parent_kind={} via={} origin={},{} chain={} anchor_rect={:?} offset={:?} gravity={:?} edges={:?} adjust={:#x} parent_size={:?} pending_geo={:?}",
                surface.wl_surface().id(),
                parent_kind,
                via,
                px,
                py,
                chain,
                positioner.anchor_rect,
                positioner.offset,
                positioner.gravity,
                positioner.anchor_edges,
                positioner.constraint_adjustment.bits(),
                positioner.parent_size,
                pos_geo,
            );
            // ANCHOR-EDGE (diag-only, zero behavior): parent content size
            // vs the anchor's right edge vs the raw client loc — decides
            // whether the child anchors to anchor.x or anchor.x+width on
            // flip. Reads only (same find_popup call as parent_kind above).
            {
                let (pgw, pgh) = surface
                    .get_parent_surface()
                    .and_then(|p| self.popups.find_popup(&p))
                    .map(|k| {
                        let s = k.geometry().size;
                        (s.w, s.h)
                    })
                    .unwrap_or((-1, -1));
                let aright =
                    positioner.anchor_rect.loc.x + positioner.anchor_rect.size.w;
                log::debug!(
                    "PopupDiag: anchor_edge id={:?} parent_kind={} parent_geo={}x{} anchor_right={} loc_x={} expect_right={}",
                    surface.wl_surface().id(),
                    parent_kind,
                    pgw,
                    pgh,
                    aright,
                    pos_geo.loc.x,
                    aright + positioner.offset.x,
                );
            }
            // STG=origin (DIAG-ONLY): surface origin vs geometry origin of
            // the parent frame, with the resolving branch + chain. Reads only.
            {
                let (ccx, ccy) = self.popup_direct_parent_content(&surface);
                let pid = surface
                    .get_parent_surface()
                    .map(|p| format!("{:?}", p.id()))
                    .unwrap_or_else(|| "-".to_string());
                crate::android::backend::wayland::seat::AndroidSeatRuntime::stg_emit(
                    format!("origin:{:?}", surface.wl_surface().id()),
                    format!(
                        "id={:?} parent={} kind={} via={} surf_org=({},{}) cc=({},{}) geom_org=({},{}) chain={}",
                        surface.wl_surface().id(),
                        pid,
                        parent_kind,
                        via,
                        px,
                        py,
                        ccx,
                        ccy,
                        px + ccx,
                        py + ccy,
                        chain
                    ),
                    format!(
                        "PopupDiag: STG=origin frame={} id={:?} parent={} kind={} via={} surf_org=({},{}) cc=({},{}) geom_org=({},{}) chain={}",
                        crate::android::backend::wayland::seat::AndroidSeatRuntime::stg_frame(),
                        surface.wl_surface().id(),
                        pid,
                        parent_kind,
                        via,
                        px,
                        py,
                        ccx,
                        ccy,
                        px + ccx,
                        py + ccy,
                        chain
                    ),
                );
            }
            // GMEASURE (info level: visible under the usual WinlandNative:I
            // capture): separates G (parent shadow margin) from Pg (popup
            // content offset) once per popup. If highlight error == G, phase
            // 2 subtracts G at the three parent-origin points; the remainder
            // (if any) is Pg/shadow and gets its own line afterwards.
            {
                let (gx, gy) = surface
                    .get_parent_surface()
                    .and_then(|p| self.wl_to_window.get(&p))
                    .map(|w| {
                        let g = w.geometry().loc;
                        (g.x, g.y)
                    })
                    .unwrap_or((0, 0));
                log::info!(
                    "PopupDiag: GMEASURE id={:?} parent_kind={} via={} G=({},{}) off=({},{}) Pg_pending=({},{}) anchor_rect=({},{})+{}x{}",
                    surface.wl_surface().id(),
                    parent_kind,
                    via,
                    gx,
                    gy,
                    positioner.offset.x,
                    positioner.offset.y,
                    pos_geo.loc.x,
                    pos_geo.loc.y,
                    positioner.anchor_rect.loc.x,
                    positioner.anchor_rect.loc.y,
                    positioner.anchor_rect.size.w,
                    positioner.anchor_rect.size.h,
                );
            }
        }
        surface.with_pending_state(|state| {
            // STG=place raw baseline (DIAG-ONLY): pure recompute of the raw
            // client loc (the DIAG-block binding is scoped to that block).
            let raw = positioner.get_geometry();
            let geo = if positioner.constraint_adjustment.is_empty() {
                let mut geo = positioner.get_geometry();
                self.slide_pending_popup_geo(px, py, &mut geo);
                geo
            } else {
                // Target = usable area in parent-relative coords.
                let (uw, uh) = self.usable_screen_size();
                let top = self.reserved_top();
                let target = Rectangle::new((-px, top - py).into(), (uw, uh).into());
                positioner.get_unconstrained_geometry(target)
            };
            // STG=place (DIAG-ONLY): raw client loc vs final pending loc.
            stg_place_line(&surface, "new_popup", raw, geo, positioner);
            state.geometry = geo;
            state.positioner = positioner;
        });

        // Remember the parent chain for nested-submenu detection.
        if let Some(parent) = surface.get_parent_surface() {
            self.popup_parents
                .insert(surface.wl_surface().clone(), parent);
        }

        let _ = surface.send_configure();
        self.push_preferred_scale_to_surface(&_wl_surface);

        // لا نمنح التركيز التلقائي للpopups
        log::debug!(
            "SmithayRuntime: new xdg_popup size=({}x{}) id={:?}",
            popup_geo.size.w,
            popup_geo.size.h,
            _wl_surface.id(),
        );
    }

    fn grab(&mut self, surface: PopupSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        let wl_surface = surface.wl_surface().clone();
        // Validate the grab: only the focused surface (or its popup child)
        // may take the exclusive menu grab. The serial is client-supplied
        // and forgeable, so focus state — not the serial value — decides.
        let focused_serial_ok = self
            .focused_surface
            .as_ref()
            .map(|f| f == &wl_surface || self.popup_reaches(&wl_surface, f))
            .unwrap_or(false);
        if self.session_locked || !focused_serial_ok {
            log::warn!(
                "SmithayRuntime: xdg_popup grab rejected (locked={} focused_ok={} serial={:?})",
                self.session_locked,
                focused_serial_ok,
                u32::from(serial)
            );
            return;
        }
        // Single active menu: a fresh top-level menu closes every other
        // live popup first (stale menus otherwise pile up next to it).
        // Nested submenus (parent chain reaches the old grab) are kept.
        if let Some(old) = self.popup_grab_surface.clone() {
            if old != wl_surface && !self.popup_reaches(&wl_surface, &old) {
                self.dismiss_all_popups_except(Some(&wl_surface));
            }
        }
        self.popup_grab_active = true;
        self.popup_grab_surface = Some(wl_surface);
        log::debug!("SmithayRuntime: xdg_popup grab activated");
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        let wl = surface.wl_surface().clone();
        self.popup_parents.remove(&wl);
        // Drop any children pointing at the destroyed popup.
        self.popup_parents.retain(|_, p| p != &wl);
        // Never leave a dead popup surface in the unmanaged render list.
        self.unmanaged_surfaces.retain(|s| s != &wl);
        if self.popup_grab_surface.as_ref() == Some(&wl) {
            self.popup_grab_active = false;
            self.popup_grab_surface = None;
        }
        // Ghost insurance: client-initiated destroy never passes through
        // dismiss_popup, so schedule the repaint here or the dead pixels
        // linger until an unrelated frame.
        self.render_all();
        crate::android::backend::wayland::engine_timing::note_commit();
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        if !surface.alive() {
            return;
        }
        let wl = surface.wl_surface().clone();
        // P7: repositioned is only meaningful after the client acked a
        // configure. A reposition racing the initial handshake is stashed
        // and sent from commit() once committed state exists.
        let has_committed = surface.with_committed_state(|s| s.is_some());
        if !has_committed {
            log::debug!("SmithayRuntime: reposition stashed (no committed state yet)");
            self.pending_reposition.insert(wl, (positioner, token));
            return;
        }
        self.apply_popup_positioner(&surface, positioner);
        surface.send_repositioned(token);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        // G4 guard (labwc xdg.c:527,545 parity): drop state requests from
        // clients that never acked a configure — no committed state exists
        // yet, so any configure we send now races the initial handshake.
        // xdg #3: remember it instead of losing it; commit() applies it
        // once the first acked configure exists.
        if !surface.with_committed_state(|s| s.is_some()) {
            log::warn!("SmithayRuntime: maximize_request deferred (no acked configure yet)");
            let wl = surface.wl_surface().clone();
            self.pending_early_state.entry(wl).or_insert((false, false)).0 = true;
            return;
        }
        // Unified path (configure + move + restore record + tasklist resend).
        self.set_maximized(surface.wl_surface().clone(), true);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if !surface.with_committed_state(|s| s.is_some()) {
            log::warn!("SmithayRuntime: unmaximize_request cancels pending early maximize");
            let wl = surface.wl_surface().clone();
            // Cancel-out: max then unmax before ack means "no early maximize".
            if let Some(flags) = self.pending_early_state.get_mut(&wl) {
                flags.0 = false;
                if !flags.1 {
                    self.pending_early_state.remove(&wl);
                }
            }
            return;
        }
        // Unified path: unsets Maximized, restores pre-maximize position.
        // Manual unmaximize opts out of auto-fit permanently (user intent
        // wins over client growth).
        self.auto_maximized.insert(surface.wl_surface().clone());
        self.set_maximized(surface.wl_surface().clone(), false);
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if !surface.with_committed_state(|s| s.is_some()) {
            log::warn!("SmithayRuntime: minimize_request dropped (no acked configure yet)");
            return;
        }
        // Minimize button (titlebar/_NET_WM_STATE_HIDDEN): unmap the window
        // but keep it listed so taskbars (foreign-toplevel) can restore it
        // via Activate. Previously a silent no-op — windows looked dead.
        let wl = surface.wl_surface().clone();
        self.toggle_minimize(wl);
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
        // G4 guard: same as maximize_request — no acked configure yet.
        // xdg #3: remembered, applied at first ack (see commit()).
        if !surface.with_committed_state(|s| s.is_some()) {
            log::warn!("SmithayRuntime: fullscreen_request deferred (no acked configure yet)");
            let wl = surface.wl_surface().clone();
            self.pending_early_state.entry(wl).or_insert((false, false)).1 = true;
            return;
        }
        // استخدام المساحة القابلة للاستخدام بدلاً من حجم الشاشة الخام
        let (w, h) = self.usable_screen_size();
        let wl = surface.wl_surface().clone();
        // Activated follows the focus policy: never over the lock screen,
        // never stolen from a live focused window.
        let may_activate = !self.session_locked
            && self
                .focused_surface
                .as_ref()
                .map(|f| f == &wl || !f.is_alive())
                .unwrap_or(true);
        surface.with_pending_state(|state| {
            if may_activate {
                state.states.set(xdg_toplevel::State::Activated);
            }
            state.states.set(xdg_toplevel::State::Fullscreen);
            state.size = Some((w, h).into());
            state.bounds = Some((w, h).into());
        });
        surface.send_configure();
        self.wlr_resend_states(&wl);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if !surface.with_committed_state(|s| s.is_some()) {
            log::warn!("SmithayRuntime: unfullscreen_request cancels pending early fullscreen");
            let wl = surface.wl_surface().clone();
            if let Some(flags) = self.pending_early_state.get_mut(&wl) {
                flags.1 = false;
                if !flags.0 {
                    self.pending_early_state.remove(&wl);
                }
            }
            return;
        }
        surface.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Fullscreen);
            state.states.set(xdg_toplevel::State::Activated);
        });
        surface.send_configure();
        let wl = surface.wl_surface().clone();
        self.wlr_resend_states(&wl);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // CSD titlebar drag (GTK headerbar press): arm the shared
        // pointer-manipulate engine as a move. Previously a silent no-op.
        let wl = surface.wl_surface().clone();
        log::info!("SmithayRuntime: xdg move_request wl={:?}", wl.id());
        self.arm_protocol_manipulate(wl, false, false, false, false);
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        // CSD edge/corner drag: translate protocol edges to grab flags.
        // Previously a silent no-op.
        let (l, r, t, b) = match edges {
            xdg_toplevel::ResizeEdge::Top => (false, false, true, false),
            xdg_toplevel::ResizeEdge::Bottom => (false, false, false, true),
            xdg_toplevel::ResizeEdge::Left => (true, false, false, false),
            xdg_toplevel::ResizeEdge::Right => (false, true, false, false),
            xdg_toplevel::ResizeEdge::TopLeft => (true, false, true, false),
            xdg_toplevel::ResizeEdge::TopRight => (false, true, true, false),
            xdg_toplevel::ResizeEdge::BottomLeft => (true, false, false, true),
            xdg_toplevel::ResizeEdge::BottomRight => (false, true, false, true),
            _ => (false, false, false, false),
        };
        let wl = surface.wl_surface().clone();
        log::info!("SmithayRuntime: xdg resize_request wl={:?} edges={:?}", wl.id(), edges);
        self.arm_protocol_manipulate(wl, l, r, t, b);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let wl = surface.wl_surface().clone();
        self.last_commit.remove(&wl);
        self.evict_texture(&wl);

        if let Some(window) = self.wl_to_window.remove(&wl) {
            self.space.unmap_elem(&WindowElement(window));
        }

        // #1: مكافئ interactive_cancel (view.c:2523) — grab على سطح ميت
        // يبقى مسلحًا للأبد ويقمع كل focus مستقبلي عبر has_active_grab.
        if self.touch_move_grab.as_ref().is_some_and(|g| g.wl == wl)
            || self.pointer_move_grab.as_ref().is_some_and(|g| g.wl == wl)
        {
            log::debug!("GrabCancel: destroyed wl={:?} disarming move/resize grab", wl.id());
            self.touch_move_grab = None;
            self.pointer_move_grab = None;
        }
        self.sync_interactive_from_grabs();

        self.popups.cleanup();

        if let Some(handle) = self.foreign_toplevel_handles.remove(&wl) {
            self.foreign_toplevel_list_state.remove_toplevel(&handle);
        }
        self.wlr_toplevel_closed(&wl);

        self.minimized.remove(&wl);
        self.maximize_restore.remove(&wl);

        if self.popup_grab_surface.as_ref() == Some(&wl) {
            self.popup_grab_active = false;
            self.popup_grab_surface = None;
        }

        self.prune_dead_surfaces();

        // #2: refocus بعد prune (لا قبلها) — prune الصامتة كانت تُبطل
        // إعادة التركيز. يقابل cursor_update_focus آخر شيء عند labwc.
        if self.focused_surface.as_ref() == Some(&wl) {
            self.focused_surface = None;
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
            }
            let candidate = self.choose_focus_candidate();
            let _ = self.apply_focus_candidate("toplevel_destroyed", candidate);
        } else if self.focused_surface.is_none() {
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
            }
        }
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        let wl = surface.wl_surface().clone();
        let title = smithay::wayland::compositor::with_states(&wl, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|g| g.title.clone())
                .unwrap_or_else(|| "Window".to_string())
        });
        if let Some(handle) = self.foreign_toplevel_handles.get(&wl) {
            handle.send_title(&title);
            handle.send_done();
        }
        self.wlr_toplevel_title(&wl, &title);
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        let wl = surface.wl_surface().clone();
        let app_id = smithay::wayland::compositor::with_states(&wl, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|g| g.app_id.clone())
                .unwrap_or_else(|| "unknown".to_string())
        });
        self.reannounce_xdg_app_id(&wl, app_id);
    }
}

// ── Floating placement + popup clamping (labwc policy, adapted) ─────────────

#[cfg(feature = "smithay_android")]
impl AndroidSeatRuntime {
    /// Shared geometry writer for reposition (live path + stashed path).
    /// Inherent (not a trait method): called from commit() as well.
    pub(crate) fn apply_popup_positioner(&mut self, surface: &PopupSurface, positioner: PositionerState) {
        let ((px, py), _) = self.popup_parent_origin(surface);
        // Explicit client reposition intent: unfreeze so the fresh evaluation
        // below (not a stale imposed value) decides. Without this, frozen
        // cascade/submenu repositions would stick at the old spot.
        if self.settled_popups.remove(surface.wl_surface()) {
            log::debug!(
                "PopupDiag: UNFREEZE id={:?} reason=reposition",
                surface.wl_surface().id()
            );
        }
        self.popup_imposed.remove(surface.wl_surface());
        surface.with_pending_state(|state| {
            let geo = if positioner.constraint_adjustment.is_empty() {
                let mut geo = positioner.get_geometry();
                self.slide_pending_popup_geo(px, py, &mut geo);
                geo
            } else {
                let (uw, uh) = self.usable_screen_size();
                let top = self.reserved_top();
                let target = Rectangle::new((-px, top - py).into(), (uw, uh).into());
                positioner.get_unconstrained_geometry(target)
            };
            state.geometry = geo;
            state.positioner = positioner;
        });
    }

    /// Back-compat shim: dead-surface sweep now uses prune_desktop_layers()
    /// in seat.rs (unmaps + retains alive handles).
    pub(crate) fn prune_layer_layout(&mut self) {
        self.prune_desktop_layers();
    }

    /// xdg twin of `reannounce_x11_app_id` (seat.rs): an in-place app_id
    /// update makes libxfce4windowing regroup the window synchronously,
    /// unrefing the old XfwApplication (disposing it when empty) while
    /// tasklist buttons still reference it -> XFW_IS_APPLICATION cascade
    /// (child_destroyed + get_name/get_class_id + set_button_geometry +
    /// icon_changed) -> SIGSEGV. New windows commonly map as "unknown"
    /// and set their real app_id a commit later, so this path is hot.
    /// Identity change is therefore expressed as remove + fresh announce
    /// on BOTH feeds — the exact path every open/close already exercises
    /// safely. Unknown or unchanged identities are no-ops.
    pub(crate) fn reannounce_xdg_app_id(&mut self, wl: &WlSurface, app_id: String) {
        if !self.wl_to_window.contains_key(wl) {
            return;
        }
        let current = self
            .wlr_toplevel_handles
            .get(wl)
            .map(|e| (e.app_id.clone(), e.title.clone()));
        let Some((old_app, title)) = current else {
            return;
        };
        if old_app == app_id {
            return;
        }
        log::info!(
            "SmithayRuntime: xdg identity change wl={:?} '{}' -> '{}', re-announcing taskbar handles",
            wl.id(),
            old_app,
            app_id,
        );
        if let Some(ft) = self.foreign_toplevel_handles.remove(wl) {
            self.foreign_toplevel_list_state.remove_toplevel(&ft);
        }
        self.wlr_toplevel_closed(wl);
        self.wlr_toplevel_created(wl, &title, &app_id);
        let ft = self
            .foreign_toplevel_list_state
            .new_toplevel::<Self>(title, app_id.as_str());
        ft.send_done();
        self.foreign_toplevel_handles.insert(wl.clone(), ft);
    }

    /// True when `ancestor` appears in `child`'s popup parent chain.
    fn popup_reaches(&self, child: &WlSurface, ancestor: &WlSurface) -> bool {
        let mut visited: Vec<WlSurface> = Vec::new();
        let mut current = self.popup_parents.get(child);
        // P8: same cycle detector as new_popup — distinct-surface chain in
        // a finite map always terminates; repeats break with false.
        while let Some(parent) = current {
            if parent == ancestor {
                return true;
            }
            if visited.contains(parent) {
                log::warn!("SmithayRuntime: popup parent cycle in popup_reaches");
                return false;
            }
            visited.push(parent.clone());
            current = self.popup_parents.get(parent);
        }
        false
    }

    /// Positions floating windows once the client commits its natural size.
    /// Falls back to maximized if the client never commits a size.
    fn initial_placement_step(&mut self, surface: &WlSurface) {
        let count = match self.initial_placement.get(surface).copied() {
            Some(c) => c,
            None => return,
        };
        let (w, h) = match self.wl_to_window.get(surface) {
            Some(window) => {
                let s = window.bbox().size;
                (s.w, s.h)
            }
            None => {
                self.initial_placement.remove(surface);
                return;
            }
        };
        if w > 0 && h > 0 {
            self.initial_placement.remove(surface);
            self.place_floating_window(surface, w, h);
        } else if count > 120 {
            self.initial_placement.remove(surface);
            let (uw, uh) = self.usable_screen_size();
            let may_activate = !self.session_locked
                && self
                    .focused_surface
                    .as_ref()
                    .map(|f| f == surface || !f.is_alive())
                    .unwrap_or(true);
            if let Some(window) = self.wl_to_window.get(surface) {
                // xdg #2: same deferred map as the oversized arm above.
                let top = self.reserved_top();
                self.space.map_element(
                    WindowElement(window.clone()),
                    Point::<i32, Logical>::from((0, top)),
                    false,
                );
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|state| {
                        if may_activate {
                            state.states.set(xdg_toplevel::State::Activated);
                        }
                        state.states.set(xdg_toplevel::State::Maximized);
                        state.size = Some((uw, uh).into());
                    });
                    toplevel.send_configure();
                }
            }
            log::info!("SmithayRuntime: initial placement timeout -> maximized");
        } else {
            self.initial_placement.insert(surface.clone(), count + 1);
        }
    }

    /// Cascade placement constrained to the usable area. Only SUBSTANTIAL
    /// overflow (>1/8th of an axis) maximizes; marginal overflow (shadows,
    /// CSD) cascades floating as before — auto-maximizing those is abnormal.
    fn place_floating_window(&mut self, surface: &WlSurface, w: i32, h: i32) {
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        if Self::substantial_overflow(w, h, uw, uh) {
            let may_activate = !self.session_locked
                && self
                    .focused_surface
                    .as_ref()
                    .map(|f| f == surface || !f.is_alive())
                    .unwrap_or(true);
            if let Some(window) = self.wl_to_window.get(surface) {
                // Maximized leaves room for the SSD bar above the client
                // (P1, mirrors set_maximized): the bar must not land in
                // the panel strip. Record restore geometry for drag-restore.
                let bh = self.ssd_bar_height().clamp(0, uh.saturating_sub(100));
                // xdg #2: deferred map lands here — the element was never
                // mapped at creation, so map before configuring maximized.
                self.space.map_element(
                    WindowElement(window.clone()),
                    Point::<i32, Logical>::from((0, top + bh)),
                    false,
                );
                self.maximize_restore.insert(surface.clone(), (0, top).into());
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|state| {
                        if may_activate {
                            state.states.set(xdg_toplevel::State::Activated);
                        }
                        state.states.set(xdg_toplevel::State::Maximized);
                        state.size = Some((uw, uh - bh).into());
                    });
                    toplevel.send_configure();
                }
            }
            log::info!("SmithayRuntime: floating window fills usable area -> maximized");
            return;
        }
        let n = self.wl_to_window.len() as i32;
        let max_x = (uw - w).max(1);
        let max_y = (uh - h).max(1);
        let x = ((n % 8) * 46) % max_x;
        let y = top + ((n % 8) * 34) % max_y;
        if let Some(window) = self.wl_to_window.get(surface) {
            self.space.map_element(
                WindowElement(window.clone()),
                Point::<i32, Logical>::from((x, y)),
                false,
            );
        }
        // Remember the natural size for unmaximize-on-drag restore.
        self.natural_size.insert(surface.clone(), (w, h));
        log::info!(
            "SmithayRuntime: floating window placed {}x{} at {},{}",
            w,
            h,
            x,
            y
        );
    }

    /// Slide a popup rectangle (absolute output coords) into the usable area.
    fn clamp_popup_rect(&self, px: i32, py: i32, geo: &mut Rectangle<i32, Logical>) {
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        let abs_x = px + geo.loc.x;
        let abs_y = py + geo.loc.y;
        if abs_x < 0 {
            geo.loc.x -= abs_x;
        } else if abs_x + geo.size.w > uw {
            geo.loc.x -= abs_x + geo.size.w - uw;
        }
        if abs_y < top {
            geo.loc.y += top - abs_y;
        } else if abs_y + geo.size.h > top + uh {
            geo.loc.y -= abs_y + geo.size.h - (top + uh);
        }
    }

    /// Unified pending-geometry slide (single source with render + hit +
    /// reconstrain): absolute intent slid whole into the usable area via
    /// slide_popup_into_usable (ml=mt=0 here — pending geometry carries no
    /// shadow-margin concept, exactly like the legacy clamp below).
    /// Oversized falls back to clamp_popup_rect verbatim (legacy).
    fn slide_pending_popup_geo(&self, px: i32, py: i32, geo: &mut Rectangle<i32, Logical>) {
        let ax = px + geo.loc.x;
        let ay = py + geo.loc.y;
        if let Some((nx, ny)) =
            self.slide_popup_into_usable(ax, ay, geo.size.w, geo.size.h, 0, 0)
        {
            geo.loc.x += nx - ax;
            geo.loc.y += ny - ay;
        } else {
            self.clamp_popup_rect(px, py, geo);
        }
    }

    /// Absolute output position of a popup's parent toplevel, if mapped.
    /// Nested submenus (parent itself a popup) resolve via the direct
    /// popup_parents chain (popup_chain_origin) instead of falling back
    /// to (0,top) — otherwise level-2+ submenus constrain against a wrong
    /// origin and overflow (uncapped).
    /// INVARIANT (stack-overflow safety): this function must NEVER call
    /// all_popup_rects — all_popup_rects -> constrained_popup_loc ->
    /// evaluated_popup_loc -> here -> all_popup_rects is unbounded
    /// mutual recursion (tombstone 2026-09-28 22:04, ~85 repeating
    /// frames, SIGSEGV on any level-2 submenu). popup_chain_origin walks
    /// only the parents map + the PopupManager tree (16-level cap + cycle
    /// guard), so it always terminates. Render/hit slide the evaluated
    /// intent afterwards, keeping placement exact.
    /// DIAG-only second value: which branch resolved (no behavior change).
    pub(crate) fn popup_parent_origin(&self, surface: &PopupSurface) -> ((i32, i32), &'static str) {
        let top = self.reserved_top();
        let parent = match surface.get_parent_surface() {
            Some(p) => p,
            None => return ((0, top), "none"),
        };
        if let Some(w) = self.wl_to_window.get(&parent) {
            if let Some(loc) = self.space.element_location(&WindowElement(w.clone())) {
                // element_location IS already the content corner (measured
                // live: menu content lands exactly under its button with
                // raw loc; loc+g overshoots by +G, loc-g undershoots by -G).
                // Window buffer itself still draws at loc-g (Endpoint-S);
                // only this popup origin uses raw loc. Layers (G=0) and the
                // popup-chain root below stay untouched by design.
                return ((loc.x, loc.y), "window");
            }
        }
        if let Some((x, y)) = self.layer_origin_for_wl(&parent) {
            return ((x, y), "layer");
        }
        // Chain walk, NOT all_popup_rects (see INVARIANT above).
        if let Some((cx, cy)) = self.popup_chain_origin(&parent) {
            return ((cx, cy), "popup-chain");
        }
        ((0, top), "fallback")
    }

    /// DIAG-ONLY (monitoring, no behavior change): what origin the
    /// popup_parents CHAIN would yield for `parent`, independent of commit
    /// timing. Walks child->parent links to a window/layer root and sums
    /// per-level popup offsets (same formula as all_popup_rects). Logged
    /// next to the live branch so a level-2 breakdown shows as a mismatch.
    pub(crate) fn popup_chain_origin(&self, parent: &WlSurface) -> Option<(i32, i32)> {
        self.popup_chain_trace(parent).0
    }

    /// DIAG-ONLY chain length for POPM (links==depth): mirrors the
    /// popup_chain_trace walk, read-only, no trace string. L1 (parent is
    /// the root itself) yields 1.
    pub(crate) fn popup_chain_len(&self, parent: &WlSurface) -> usize {
        let mut chain: Vec<WlSurface> = vec![parent.clone()];
        let mut cur = self.popup_parents.get(parent).cloned();
        while let Some(p) = cur {
            if chain.contains(&p) || chain.len() > 16 {
                break;
            }
            chain.push(p.clone());
            cur = self.popup_parents.get(&p).cloned();
        }
        chain.len()
    }

    /// DIAG-ONLY wrapper around the chain walk: returns the resolved origin
    /// plus a human trace of every step (link followed, root resolved or
    /// not, per-level lookup found/missed). A nested submenu that lands in
    /// the corner always fails at exactly one of those steps, so the trace
    /// names it instead of leaving four hypotheses alive.
    pub(crate) fn popup_chain_trace(&self, parent: &WlSurface) -> (Option<(i32, i32)>, String) {
        use smithay::desktop::PopupManager;
        let mut trace = format!("P={:?}", parent.id());
        // Build root-ward chain: [parent, grandparent, ..., root].
        let mut chain: Vec<WlSurface> = vec![parent.clone()];
        let mut cur = self.popup_parents.get(parent).cloned();
        let mut broke = "ok";
        while let Some(p) = cur {
            if chain.contains(&p) {
                broke = "cycle";
                break;
            }
            chain.push(p.clone());
            cur = self.popup_parents.get(&p).cloned();
            if chain.len() > 16 {
                broke = "depth-cap";
                break;
            }
        }
        trace.push_str(&format!(" links={} {}=>", chain.len(), broke));
        if self.popup_parents.get(parent).is_none() {
            trace.push_str("plink=NO");
        }
        let root = match chain.last() {
            Some(r) => r.clone(),
            None => return (None, format!("{} NO-ROOT", trace)),
        };
        trace.push_str(&format!("root={:?}", root.id()));
        // Root origin: window RENDER origin (minus CSD margin G, same as
        // popup_parent_origin:"window") or clamped layer origin (G=0).
        let (mut ox, mut oy) = if let Some(w) = self.wl_to_window.get(&root) {
            match self.space.element_location(&WindowElement(w.clone())) {
                Some(loc) => {
                    let g = w.geometry().loc;
                    trace.push_str(" root_kind=window");
                    (loc.x - g.x, loc.y - g.y)
                }
                None => return (None, format!("{} root_kind=window NO-LOC", trace)),
            }
        } else {
            match self.layer_origin_for_wl(&root) {
                Some(o) => {
                    trace.push_str(" root_kind=layer");
                    o
                }
                None => return (None, format!("{} root_kind=NONE NO-ORIGIN", trace)),
            }
        };
        trace.push_str(&format!(" root_org=({},{})", ox, oy));
        // Walk back down WITHOUT per-parent tree queries: smithay's
        // add_popup inserts every popup into the ROOT surface's tree (by
        // find_popup_root_surface), so a popup's DIRECT parent surface owns
        // an EMPTY tree — querying it misses at every depth >= 3 (field:
        // L0 MISS while the same node renders fine from the layer loop).
        // One collection from the root tree gives root-accumulated locs;
        // each level's direct offset is the difference of two accumulated
        // locs (telescopes exactly), minus that level's content offset.
        // Depth-1 math is bit-identical to the old per-parent query (same
        // root tree, same values).
        use std::collections::HashMap;
        let mut acc: HashMap<WlSurface, (PopupKind, Point<i32, Logical>)> = HashMap::new();
        for (popup, loc) in PopupManager::popups_for_surface(&root) {
            acc.insert(popup.wl_surface().clone(), (popup, loc));
        }
        let acc_of = |wl: &WlSurface| -> Option<(PopupKind, Point<i32, Logical>)> {
            if wl == &root {
                // The root is not a popup; its accumulated loc is (0,0) by
                // construction (iter starts relative_to=(0,0)). Content 0.
                return None;
            }
            acc.get(wl).cloned()
        };
        for i in (0..chain.len().saturating_sub(1)).rev() {
            let child = &chain[i];
            let par = &chain[i + 1];
            trace.push_str(&format!(" L{}={{{:?}", i, child.id()));
            // Accumulated loc of child and parent in the ROOT tree.
            let (ckind, cloc) = match acc_of(child) {
                Some(v) => v,
                None => {
                    trace.push_str(" MISS");
                    return (None, trace);
                }
            };
            let (ploc, pcontent) = if par == &root {
                (Point::<i32, Logical>::from((0, 0)), (0i32, 0i32))
            } else {
                match acc.get(par) {
                    Some((pkind, l)) => {
                        let g = pkind.geometry();
                        (*l, (g.loc.x, g.loc.y))
                    }
                    None => {
                        trace.push_str(" PARENT-MISS");
                        return (None, trace);
                    }
                }
            };
            let geo = ckind.geometry();
            // Telescoping: every popup's content is subtracted once (as a
            // child's geo) and re-added once (as the NEXT link's parent
            // content), so only the target's own content survives — the
            // SURFACE origin the composition expects.
            let (dx, dy) = (
                cloc.x - ploc.x + pcontent.0 - geo.loc.x,
                cloc.y - ploc.y + pcontent.1 - geo.loc.y,
            );
            ox += dx;
            oy += dy;
            trace.push_str(&format!(" ok d=({},{})", dx, dy));
            trace.push('}');
        }
        (Some((ox, oy)), trace)
    }

    /// Drawn content margin of the DIRECT parent — popup parents ONLY.
    /// (0,0) for window/layer roots and unknown parents (their branches
    /// carry their own margins: loc-g, G=0). Render AND hit share this one
    /// value (single authority), so hit==draw by construction. Geometry
    /// never moves under freeze, so this is the DRAWN margin always.
    fn popup_direct_parent_content(&self, ps: &PopupSurface) -> (i32, i32) {
        let pwl = match ps.get_parent_surface() {
            Some(p) => p,
            None => return (0, 0),
        };
        match self.popups.find_popup(&pwl) {
            Some(pkind) => {
                let g = pkind.geometry();
                (g.loc.x, g.loc.y)
            }
            None => (0, 0),
        }
    }

    /// Frame resolution for one popup: (screen origin of its DIRECT
    /// parent, direct-relative tree loc). Direct children return the
    /// caller's origin + the manager loc untouched — the manager loc IS
    /// direct-relative at depth 1 (iter_popups_relative_to((0,0)) plus
    /// PopupKind::location()), so behavior there is bit-identical.
    /// Nested popups (submenu whose direct parent is another popup)
    /// resolve the parent's screen origin via the shared chain helper
    /// and use the committed (direct-relative) loc — the manager loc for
    /// them is accumulated from the layer/window root, and mixing it with
    /// any single origin misplaces them by the full parent position
    /// (field: submenu rendered at x=-6 instead of ~562). A frozen parent
    /// adjustment (constrained minus committed) keeps the child glued to
    /// the parent's DRAWN position, not its raw tree position. Single
    /// authority for render + hit: both call this, then
    /// constrained_popup_loc (whose imposed/evaluated/last_acked sources
    /// are all direct-relative already). No reentrancy: popup_parent_
    /// origin walks maps/manager only, constrained_popup_loc reads maps
    /// only — neither calls back here or into all_popup_rects.
    pub(crate) fn nested_popup_frame(
        &self,
        popup: &PopupKind,
        tree_loc: Point<i32, Logical>,
        parent_wl: &WlSurface,
        parent_origin: (i32, i32),
    ) -> ((i32, i32), Point<i32, Logical>) {
        let ps = match popup {
            PopupKind::Xdg(ps) => ps,
            _ => return (parent_origin, tree_loc),
        };
        let nested = ps
            .get_parent_surface()
            .map(|p| &p != parent_wl)
            .unwrap_or(false);
        if !nested {
            return (parent_origin, tree_loc);
        }
        let ((px, py), _) = self.popup_parent_origin(ps);
        let direct = ps
            .with_committed_state(|s| s.map(|st| st.geometry.loc))
            .unwrap_or(tree_loc);
        // Track the parent's drawn (not raw) position: when the parent is
        // frozen/imposed, its rendered origin differs from the chain by
        // exactly constrained-minus-committed. Unfrozen parents yield ~0.
        let mut origin = (px, py);
        // Composition balance (same helper as the impose path): the
        // child's direct loc is relative to the parent's GEOMETRY origin
        // (xdg) while the chain yields its SURFACE origin — add the
        // direct parent's drawn content ((0,0) for roots, untouched).
        let (ccx, ccy) = self.popup_direct_parent_content(ps);
        origin.0 += ccx;
        origin.1 += ccy;
        if let Some(parent_wl_surface) = ps.get_parent_surface() {
            if let Some(parent_kind) = self.popups.find_popup(&parent_wl_surface) {
                let pcomm = match &parent_kind {
                    PopupKind::Xdg(pps) => {
                        pps.with_committed_state(|s| s.map(|st| st.geometry.loc))
                    }
                    _ => None,
                };
                if let Some(pc) = pcomm {
                    let pcon = self.constrained_popup_loc(&parent_kind, pc);
                    origin.0 += pcon.x - pc.x;
                    origin.1 += pcon.y - pc.y;
                }
            }
        }
        (origin, direct)
    }

    /// Single placement authority for xdg popups: the impose and the
    /// unfrozen render/hit fallback share it, so the first frame is
    /// already final. Parent-relative committed-space rect plus the
    /// policy tag that produced it (IMPOSE log proof). Two policies:
    /// - window parents (in-window combos/menus): popup top = anchor
    ///   bottom ("strictly under the button", user requirement). The
    ///   anchor IS the button rect (field: real 346x36 / 246x36 widget
    ///   boxes on one row; the Xwayland shim synthesizes it faithfully)
    ///   and GTK encodes its whole flip in a negative offset.y
    ///   (field: -263 / -222) with NO Flip flags (adjust=0x33 =
    ///   Slide|Resize only). So: keep offset.x and the gravity-derived
    ///   x verbatim, honor a POSITIVE offset.y (a real client gap), drop
    ///   a negative one (client flip-up) by pinning the top to the
    ///   anchor bottom. The visible box then starts EXACTLY at the
    ///   button's drawn bottom (content offsets cancel: visible =
    ///   draw + loc). Already-downward placements pass through
    ///   untouched; genuine overflow falls to the flip-then-slide
    ///   fallback below (legal flip).
    /// - layer parents (panel menus) and unknown origins: flip-first
    ///   evaluation (upstream GTK/mutter parity — menus flip beside
    ///   their anchor, fully on screen).
    /// Empty-adjustment popups keep the proven raw slide in both cases.
    pub(crate) fn evaluate_popup_placement(
        &self,
        ps: &PopupSurface,
    ) -> (Rectangle<i32, Logical>, &'static str) {
        let positioner = ps.with_pending_state(|st| st.positioner);
        let ((mut px, mut py), via) = self.popup_parent_origin(ps);
        // Composition balance (same helper as the render/hit path): see
        // nested_popup_frame. (0,0) for window/layer roots, so the
        // anchor-bottom and empty-adjustment branches stay bit-identical.
        let (ccx, ccy) = self.popup_direct_parent_content(ps);
        px += ccx;
        py += ccy;
        if positioner.constraint_adjustment.is_empty() {
            let raw = positioner.get_geometry();
            let mut geo = raw;
            self.slide_pending_popup_geo(px, py, &mut geo);
            // STG=place (DIAG-ONLY): raw vs slid.
            stg_place_line(ps, "slide", raw, geo, positioner);
            return (geo, "slide");
        }
        if via == "window" {
            let anchor_bottom =
                positioner.anchor_rect.loc.y + positioner.anchor_rect.size.h;
            let raw = positioner.get_geometry();
            let mut below = raw;
            if below.loc.y < anchor_bottom {
                below.loc.y = anchor_bottom + positioner.offset.y.max(0);
            }
            let content = PopupKind::Xdg(ps.clone()).geometry().loc;
            let (uw, uh) = self.usable_screen_size();
            let top = self.reserved_top();
            let ix = px + below.loc.x - content.x;
            let iy = py + below.loc.y - content.y;
            if ix >= 0 && iy >= top && ix + below.size.w <= uw && iy + below.size.h <= top + uh {
                // STG=place (DIAG-ONLY): raw vs pinned-below.
                stg_place_line(ps, "under-button", raw, below, positioner);
                return (below, "under-button");
            }
        }
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        let target = Rectangle::new((-px, top - py).into(), (uw, uh).into());
        let raw = positioner.get_geometry();
        let geo = positioner.get_unconstrained_geometry(target);
        // STG=place (DIAG-ONLY): raw vs flip/slide/resize result.
        stg_place_line(ps, "flip", raw, geo, positioner);
        (geo, "flip")
    }

    /// Unfrozen render/hit fallback: the shared authority's loc, so the
    /// first frame already shows the final position (no open-jump: the
    /// old raw-slide-vs-imposed-flip split). Render and hit both call
    /// constrained_popup_loc, staying glued by construction.
    pub(crate) fn evaluated_popup_loc(
        &self,
        popup: &PopupKind,
        tree_loc: Point<i32, Logical>,
    ) -> Point<i32, Logical> {
        match popup {
            PopupKind::Xdg(ps) => self.evaluate_popup_placement(ps).0.loc,
            _ => tree_loc,
        }
    }

    /// Commit-time re-constrain for xdg popups: render/hit read COMMITTED
    /// geometry (PopupNode location = committed loc), while our clamp only
    /// writes PENDING. A client that commits unclamped geometry (initial
    /// commit before acking our constrained configure) would otherwise
    /// render off-screen with nothing correcting it.
    /// Enforcement is direct compositor authority on committed state:
    /// non-reactive clients refuse re-configure (NotReactive), so asking
    /// via configure is a dead end — impose instead. No configure is ever
    /// sent here, so storms are impossible by construction; the guard map
    /// only silences repeat logs per distinct geometry.
    fn reconstrain_committed_popup(&mut self, surface: &WlSurface) {
        use smithay::desktop::PopupKind;
        let popup = match self.popups.find_popup(surface) {
            Some(PopupKind::Xdg(ps)) if ps.alive() => ps,
            _ => return,
        };
        let committed = popup.with_committed_state(|s| s.map(|st| st.geometry));
        let Some(cgeo) = committed else { return };
        let ((px, py), via) = self.popup_parent_origin(&popup);
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        let ax = px + cgeo.loc.x;
        let ay = py + cgeo.loc.y;
        // Same content offset the render passes subtract: committed state
        // lives in xdg-geometry space, the screen rect in surface-origin
        // space. Unifying the two frames is what makes the imposed rect
        // land EXACTLY on the first-frame render (zero jump).
        let content = PopupKind::Xdg(popup.clone()).geometry().loc;
        // Window parents (ComboBox "under the button"): decide on
        // evaluated-vs-committed, NOT on-screen-ness — a client flip-up
        // that fits on screen must still be corrected to the anchor
        // bottom. Evaluate once, reuse at the impose below. (Layer
        // parents keep the inside→converge fast path untouched,
        // bit-identical.)
        let window_eval = if via == "window" && !self.settled_popups.contains(surface) {
            Some(self.evaluate_popup_placement(&popup))
        } else {
            None
        };
        if let Some((eval, _)) = &window_eval {
            if *eval == cgeo {
                self.popup_reconstrained.remove(surface);
                return;
            }
        }
        if ax >= 0 && ay >= top && ax + cgeo.size.w <= uw && ay + cgeo.size.h <= top + uh {
            // Inside the usable area. Unfreeze ONLY on true convergence
            // (the client redrew exactly our imposed rect): a raw commit
            // that merely lands inside — e.g. under a transient parent
            // origin — must not clear the freeze, or the menu snaps back
            // to the raw tree loc on the next frame.
            let converged = self
                .popup_imposed
                .get(surface)
                .map(|imp| {
                    imp.loc.x + px == ax && imp.loc.y + py == ay && imp.size == cgeo.size
                })
                .unwrap_or(false);
            if converged {
                self.popup_reconstrained.remove(surface);
                self.popup_imposed.remove(surface);
                self.settled_popups.remove(surface);
                log::debug!("PopupDiag: UNFREEZE id={:?} reason=converged", surface.id());
                return;
            }
            if self.settled_popups.contains(surface) {
                // Frozen on an imposed rect; this commit is merely inside.
                // Hold the freeze (no re-evaluation).
                return;
            }
            // Never imposed and inside: nothing to enforce.
            self.popup_reconstrained.remove(surface);
            return;
        }
        if self.settled_popups.contains(surface) {
            // Freeze-once: already imposed for this popup's lifetime; later
            // (hover-redraw) commits must not re-evaluate, or the menu
            // jumps after opening. Explicit client reposition, true
            // convergence above, destroy, or output-change dismissal
            // clears this.
            return;
        }
        if self.popup_reconstrained.get(surface) == Some(&cgeo) {
            // Stale guard from before an explicit client reposition
            // (apply_popup_positioner unfreezes first): the fresh pending
            // evaluation already decided — drop the guard, stay unfrozen.
            self.popup_reconstrained.remove(surface);
            log::debug!(
                "PopupDiag: guard-drop id={:?} reason=reposition-superseded",
                surface.id()
            );
            return;
        }
        // Shared authority with the render/hit fallback: first frame and
        // impose come from the same evaluation. Window evals were computed
        // once above (and already compared); layer evals compute here.
        let (constrained, policy) = match window_eval {
            Some(v) => v,
            None => self.evaluate_popup_placement(&popup),
        };
        if constrained == cgeo {
            self.popup_reconstrained.remove(surface);
            return;
        }
        let wl = popup.wl_surface().clone();
        smithay::wayland::compositor::with_states(&wl, |states| {
            // Committed side holds only last_acked (no current() accessor on
            // the popup role): constrain the acked configure state in place.
            let mut guard = states
                .cached_state
                .get::<smithay::wayland::shell::xdg::PopupCachedState>();
            if let Some(acked) = guard.current().last_acked.as_mut() {
                acked.state.geometry = constrained;
            }
        });
        log::debug!(
            "PopupDiag: IMPOSE+frozen id={:?} via={} policy={} parent_fallback={} committed=({},{}) size={}x{} -> constrained=({},{}) render_eq=({},{})",
            surface.id(), via, policy, via == "fallback",
            ax, ay, cgeo.size.w, cgeo.size.h,
            px + constrained.loc.x, py + constrained.loc.y,
            px + constrained.loc.x - content.x, py + constrained.loc.y - content.y
        );
        self.popup_reconstrained.insert(surface.clone(), cgeo);
        // Authoritative value for frozen render/hit reads (survives
        // smithay's per-commit last_acked restore — see popup_imposed).
        self.popup_imposed.insert(surface.clone(), constrained);
        // Freeze: no further re-evaluation for this popup's lifetime.
        self.settled_popups.insert(surface.clone());
    }
}

#[cfg(feature = "smithay_android")]
impl XdgDecorationHandler for AndroidSeatRuntime {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        let wl = toplevel.wl_surface().clone();
        let may_activate = !self.session_locked
            && self
                .focused_surface
                .as_ref()
                .map(|f| f == &wl || !f.is_alive())
                .unwrap_or(true);
        toplevel.with_pending_state(|state| {
            if may_activate {
                state.states.set(xdg_toplevel::State::Activated);
            }
            state.decoration_mode = Some(smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode::ClientSide);
        });
        toplevel.send_configure();
    }
    fn request_mode(
        &mut self,
        toplevel: ToplevelSurface,
        mode: smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
    ) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(mode);
        });
        toplevel.send_configure();
    }
    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode::ClientSide);
        });
        toplevel.send_configure();
    }
}

#[cfg(feature = "smithay_android")]
impl WlrLayerShellHandler for AndroidSeatRuntime {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        _output: Option<WlOutput>,
        layer: smithay::wayland::shell::wlr_layer::Layer,
        namespace: String,
    ) {
        use smithay::desktop::{layer_map_for_output, LayerSurface as DesktopLayerSurface};
        // Single-output compositor: map immediately so arrange() tracks the
        // exclusive zone. Initial configure still waits for first commit
        // (see commit()).
        let wl = surface.wl_surface().clone();
        let handle = DesktopLayerSurface::new(surface, namespace);
        {
            let output = self.output.clone();
            let mut map = layer_map_for_output(&output);
            let _ = map.map_layer(&handle);
        }
        self.desktop_layers.insert(wl.clone(), handle);
        self.push_preferred_scale_to_surface(&wl);
        log::debug!(
            "SmithayRuntime: layer_surface created layer={:?} — mapped, configure deferred to first commit",
            layer
        );
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        use smithay::desktop::layer_map_for_output;
        let wl = surface.wl_surface().clone();
        self.evict_texture(&wl);
        if let Some(handle) = self.desktop_layers.remove(&wl) {
            let output = self.output.clone();
            layer_map_for_output(&output).unmap_layer(&handle);
            log::debug!("SmithayRuntime: layer destroyed, unmapped from LayerMap");
        }
    }

    fn new_popup(
        &mut self,
        _parent: LayerSurface,
        popup: smithay::wayland::shell::xdg::PopupSurface,
    ) {
        // Layer-parented popups (panel menus, notification bubbles) take
        // the same tracking/clamp/configure path as xdg popups; without
        // this the compositor dropped the callback and they never got a
        // first configure. The parent origin resolves through the layer
        // fallback in popup_parent_origin().
        let positioner = popup.with_pending_state(|s| s.positioner);
        smithay::wayland::shell::xdg::XdgShellHandler::new_popup(self, popup, positioner);
    }
}

#[cfg(feature = "smithay_android")]
impl BufferHandler for AndroidSeatRuntime {
    fn buffer_destroyed(&mut self, buffer: &wl_buffer::WlBuffer) {
        log::debug!(
            "Buffer destroyed: {:?} — SHM cleanup managed by on_commit_buffer_handler",
            buffer.id()
        );
    }
}

#[cfg(feature = "smithay_android")]
impl ShmHandler for AndroidSeatRuntime {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

#[cfg(feature = "smithay_android")]
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier};

#[cfg(feature = "smithay_android")]
impl DmabufHandler for AndroidSeatRuntime {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: smithay::backend::allocator::dmabuf::Dmabuf,
        notifier: ImportNotifier,
    ) {
        use smithay::backend::allocator::Buffer;
        use smithay::backend::allocator::Fourcc;
        // SHM fallback path only handles single-plane 32bpp linear buffers.
        // Reject multi-plane / tiled / YUV here so clients get a proper
        // failed() instead of silent garbage via the width*4 CPU copy.
        let format = dmabuf.format();
        let is_32bpp = matches!(
            format.code,
            Fourcc::Xbgr8888 | Fourcc::Xrgb8888 | Fourcc::Abgr8888 | Fourcc::Argb8888
        );
        let linear = !dmabuf.has_modifier();
        let single_plane = dmabuf.num_planes() == 1;
        let size = Buffer::size(&dmabuf);
        let dims_ok = size.w > 0
            && size.h > 0
            && (size.w as usize) <= 8192
            && (size.h as usize) <= 8192;
        if !(is_32bpp && linear && single_plane && dims_ok) {
            log::warn!(
                "dmabuf import rejected: fourcc={:?} modifier={:?} planes={} size={}x{}",
                format.code,
                format.modifier,
                dmabuf.num_planes(),
                size.w,
                size.h,
            );
            notifier.failed();
            return;
        }
        let _ = notifier.successful::<Self>();
    }
}

#[cfg(feature = "smithay_android")]
impl FractionalScaleHandler for AndroidSeatRuntime {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        use smithay::wayland::compositor::with_states;
        use smithay::wayland::fractional_scale::with_fractional_scale;
        // نستخدم الشاشة المرتبطة بالسطح، وليس self.output
        // في هذا السياق البسيط، نفترض أن الشاشة الوحيدة هي self.output
        // لكن الأفضل هو استخراج الشاشة من space
        let output = self.space.outputs().next().unwrap_or(&self.output);
        let scale = output.current_scale().fractional_scale();
        with_states(&surface, |states| {
            with_fractional_scale(states, |fs| {
                fs.set_preferred_scale(scale);
            });
        });
        log::debug!(
            "SmithayRuntime: fractional_scale registered for surface id={:?}, preferred={}",
            surface.id(),
            scale,
        );
    }
}

#[cfg(feature = "smithay_android")]
impl TabletSeatHandler for AndroidSeatRuntime {}

#[cfg(feature = "smithay_android")]
impl XdgActivationHandler for AndroidSeatRuntime {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    fn request_activation(
        &mut self,
        _token: XdgActivationToken,
        token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        // Never raise/focus over the lock screen.
        if self.session_locked {
            log::warn!("XdgActivation: rejected while session locked");
            return;
        }
        // Token must have been issued for this surface: a token minted for
        // surface A must not activate surface B (focus stealing).
        if let Some(token_surface) = token_data.surface.as_ref() {
            if *token_surface != surface {
                log::warn!("XdgActivation: token/surface mismatch, ignoring");
                return;
            }
        }
        let token_serial = token_data.serial.map(|(s, _)| s);
        if let Some(ts) = token_serial {
            if let Some(last) = self.last_activation_serial {
                let ts_val: u32 = ts.into();
                let last_val: u32 = last.into();
                // Single wrapping comparison: fresh iff ts == last (replay
                // of the latest is benign) or ts is ahead within half the
                // u32 range. The old two-step check falsely rejected the
                // legitimate forward wrap (last≈MAX, ts≈0).
                let diff = ts_val.wrapping_sub(last_val);
                if ts_val != last_val && diff > (u32::MAX / 2) {
                    log::warn!(
                        "XdgActivation: stale serial ts={:?} last={:?}, ignoring activation for surface {:?}",
                        ts, last, surface.id()
                    );
                    return;
                }
            }
            self.last_activation_serial = Some(ts);
        }

        log::debug!(
            "SmithayRuntime: xdg_activation request for surface id={:?} serial={:?}",
            surface.id(),
            token_serial
        );
        if surface.is_alive() {
            // A launch-feedback activation for a minimized entry restores
            // it first (wlr Activate parity); focusing an invisible surface
            // leaves taskbars and windows disagreeing about visibility.
            if self.minimized.contains_key(&surface) {
                self.toggle_minimize(surface.clone());
            }
            let old = self.focused_surface.clone();
            if let Some(window) = self.wl_to_window.get(&surface) {
                self.space
                    .raise_element(&WindowElement(window.clone()), true);
                window.set_activated(true);
                if let Some(toplevel) = window.toplevel() {
                    toplevel.send_configure();
                }
            }
            self.focused_surface = Some(surface.clone());
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, Some(surface.clone()), SERIAL_COUNTER.next_serial());
            }
            if let Some(o) = old {
                if o != surface {
                    self.wlr_resend_states(&o);
                }
            }
            self.wlr_resend_states(&surface);
            self.render_all();
        }
    }
}

#[cfg(feature = "smithay_android")]
impl PrimarySelectionHandler for AndroidSeatRuntime {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.primary_selection_state
    }
}

// ── Pointer constraints ───────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl PointerConstraintsHandler for AndroidSeatRuntime {
    fn new_constraint(&mut self, surface: &WlSurface, _pointer: &PointerHandle<Self>) {
        log::info!(
            "PointerConstraints: new constraint surface={:?} — enforcement delegated to smithay internals + relative-motion dispatch in input_router",
            surface.id()
        );
    }
    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        _pointer: &PointerHandle<Self>,
        location: Point<f64, Logical>,
    ) {
        log::debug!("PointerConstraints: cursor hint surface={:?} @ ({:.1}, {:.1}) — no physical pointer to warp", surface.id(), location.x, location.y);
        // في نظام حقيقي قد نحتاج إلى تحريك المؤشر، لكن هنا لا يوجد فأر فعلي.
    }
}

// ── Foreign toplevel list ──────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl ForeignToplevelListHandler for AndroidSeatRuntime {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.foreign_toplevel_list_state
    }
}

// ── Data control ────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
impl DataControlHandler for AndroidSeatRuntime {
    fn data_control_state(&mut self) -> &mut DataControlState {
        &mut self.data_control_state
    }
}

// ── Keyboard shortcuts inhibit ──────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState,
    KeyboardShortcutsInhibitor,
};

#[cfg(feature = "smithay_android")]
impl KeyboardShortcutsInhibitHandler for AndroidSeatRuntime {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.keyboard_shortcuts_inhibit_state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        // Only the focused surface may capture compositor-reserved keys.
        // A background client gets an inactive inhibitor (normal input still
        // flows); it becomes eligible once focused.
        let focused = self
            .focused_surface
            .as_ref()
            .map(|f| f == inhibitor.wl_surface())
            .unwrap_or(false);
        if focused && !self.session_locked {
            inhibitor.activate();
            log::info!("KeyboardShortcutsInhibit: activated for focused surface");
        } else {
            log::warn!(
                "KeyboardShortcutsInhibit: held inactive (focused={} locked={})",
                focused,
                self.session_locked
            );
        }
    }
}

// ── Session lock ─────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::session_lock::{
    SessionLockHandler, SessionLockManagerState, SessionLocker, LockSurface,
};

#[cfg(feature = "smithay_android")]
impl SessionLockHandler for AndroidSeatRuntime {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // Single locker only. The confirmation is deliberately NOT sent
        // yet: per protocol flow the compositor confirms once a lock
        // surface exists (see new_surface). A second concurrent request is
        // ignored (v1 has no deny event).
        if self.session_locked || self.pending_lock.is_some() {
            log::warn!("SessionLock: lock request while already locked/pending — ignored");
            return;
        }
        log::info!("SessionLock: lock requested, waiting for lock surface");
        self.pending_lock = Some(confirmation);
    }

    fn unlock(&mut self) {
        log::info!("SessionLock: unlocking screen");
        self.pending_lock = None;
        self.lock_surface = None;
        self.session_locked = false;
        // Re-elect a live focus candidate instead of leaving None: with
        // None the next input has nowhere to go until a new map event.
        let candidate = self.choose_focus_candidate();
        let _ = self.apply_focus_candidate("session_unlock", candidate);
    }

    fn new_surface(&mut self, surface: LockSurface, _output: WlOutput) {
        // Logical units, not physical screen_size: at scale != 1.0 the
        // physical size overshoots/undershoots the output.
        let (w, h) = self.usable_screen_size();
        surface.with_pending_state(|state| {
            state.size = Some((w.max(1) as u32, h.max(1) as u32).into());
        });
        surface.send_configure();
        log::info!("SessionLock: lock surface configured {}x{}", w, h);
        self.lock_surface = Some(surface);
        // Confirm now that content exists; input is gated from here on.
        if let Some(confirmation) = self.pending_lock.take() {
            confirmation.lock();
            self.session_locked = true;
            if let Some(wl) = self
                .lock_surface
                .as_ref()
                .map(|l| l.wl_surface().clone())
            {
                self.focused_surface = Some(wl.clone());
                if let Some(keyboard) = self.keyboard.clone() {
                    keyboard.set_focus(self, Some(wl), SERIAL_COUNTER.next_serial());
                }
            }
        }
    }
}

// ── XDG dialog ───────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::dialog::XdgDialogHandler;

#[cfg(feature = "smithay_android")]
impl XdgDialogHandler for AndroidSeatRuntime {}

// ── XDG toplevel icon ────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::xdg_toplevel_icon::XdgToplevelIconHandler;

#[cfg(feature = "smithay_android")]
impl XdgToplevelIconHandler for AndroidSeatRuntime {}

// ── Image capture ─────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::image_capture_source::{
    ImageCaptureSourceHandler, ImageCaptureSource,
    OutputCaptureSourceHandler, OutputCaptureSourceState,
};
#[cfg(feature = "smithay_android")]
impl ImageCaptureSourceHandler for AndroidSeatRuntime {
    fn source_destroyed(&mut self, _source: ImageCaptureSource) {}
}

#[cfg(feature = "smithay_android")]
impl OutputCaptureSourceHandler for AndroidSeatRuntime {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.output_capture_source_state
    }

    fn output_source_created(&mut self, _source: ImageCaptureSource, _output: &Output) {}
}

// ── Image copy capture ────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
use smithay::wayland::image_copy_capture::{
    ImageCopyCaptureHandler, ImageCopyCaptureState,
    Session, SessionRef, Frame,
    BufferConstraints,
};

#[cfg(feature = "smithay_android")]
impl ImageCopyCaptureHandler for AndroidSeatRuntime {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.image_copy_capture_state
    }

    fn capture_constraints(&mut self, _source: &ImageCaptureSource) -> Option<BufferConstraints> {
        None
    }

    fn new_session(&mut self, _session: Session) {}

    fn frame(&mut self, _session: &SessionRef, _frame: Frame) {}
}
