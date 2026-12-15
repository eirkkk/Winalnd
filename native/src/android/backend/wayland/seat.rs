use crate::android::backend::wayland::engine_timing;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::cursor_theme::{CursorThemeManager, ThemeReady};
#[cfg(feature = "smithay_android")]
use crate::android::backend::smithay_backend::RenderItem;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::output_management::OutputManagementState;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::screencopy::ScreencopyState;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::wlr_foreign_toplevel::{
    WlrForeignToplevelState, WlrToplevelEntry,
};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::shell::WindowElement;
#[cfg(feature = "smithay_android")]
use libc;
#[cfg(feature = "smithay_android")]
use smithay::backend::allocator::{Format, Fourcc, Modifier};
#[cfg(feature = "smithay_android")]
#[allow(unused_imports)]
use smithay::desktop::space::SpaceElement;
#[cfg(feature = "smithay_android")]
use smithay::desktop::{
    layer_map_for_output, LayerSurface as DesktopLayerSurface, PopupKind, PopupManager, Space,
    Window,
};
#[cfg(feature = "smithay_android")]
use smithay::input::keyboard::{ModifiersState, XkbConfig};
#[cfg(feature = "smithay_android")]
use smithay::input::pointer::CursorImageStatus;
#[cfg(feature = "smithay_android")]
use smithay::input::pointer::CursorImageSurfaceData;
#[cfg(feature = "smithay_android")]
use smithay::input::Seat;
#[cfg(feature = "smithay_android")]
use smithay::input::SeatState;
#[cfg(feature = "smithay_android")]
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::{Client, DisplayHandle, Resource};
#[cfg(feature = "smithay_android")]
use smithay::utils::Logical;
#[cfg(feature = "smithay_android")]
use smithay::utils::Point;
#[cfg(feature = "smithay_android")]
use smithay::utils::Size;
#[cfg(feature = "smithay_android")]
use smithay::utils::Transform;
#[cfg(feature = "smithay_android")]
use smithay::utils::{Serial, SERIAL_COUNTER};
#[cfg(feature = "smithay_android")]
use smithay::wayland::compositor::CompositorState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::cursor_shape::CursorShapeManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::ext_workspace::{ExtWorkspaceHandler, ExtWorkspaceManagerState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::foreign_toplevel_list::ForeignToplevelHandle;
#[cfg(feature = "smithay_android")]
use smithay::wayland::foreign_toplevel_list::ForeignToplevelListState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::fractional_scale::FractionalScaleManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::idle_inhibit::IdleInhibitManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::input_method::InputMethodManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::output::OutputManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::pointer_constraints::PointerConstraintsState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::pointer_gestures::PointerGesturesState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::presentation::PresentationState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::relative_pointer::RelativePointerManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::seat::WaylandFocus;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::data_device::DataDeviceState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::wlr_data_control::DataControlState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::wlr_layer::WlrLayerShellState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::XdgShellState;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shm::ShmState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::text_input::{TextInputManagerState, TextInputSeat};
#[cfg(feature = "smithay_android")]
use smithay::wayland::viewporter::ViewporterState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::viewporter::ViewportCachedState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::xdg_activation::XdgActivationState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::commit_timing::CommitTimingManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::content_type::ContentTypeState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::session_lock::SessionLockManagerState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::session_lock::{LockSurface, SessionLocker};
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::dialog::XdgDialogState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::xdg_toplevel_icon::XdgToplevelIconManager;
#[cfg(feature = "smithay_android")]
use smithay::wayland::image_capture_source::{ImageCaptureSourceState, OutputCaptureSourceState};
#[cfg(feature = "smithay_android")]
use smithay::wayland::image_copy_capture::ImageCopyCaptureState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::tearing_control::TearingControlState;
#[cfg(feature = "smithay_android")]
use smithay::wayland::xwayland_shell::XWaylandShellState;
#[cfg(feature = "smithay_android")]
use smithay::xwayland::X11Wm;
#[cfg(feature = "smithay_android")]
use smithay::xwayland::XWaylandClientData;
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::server::WaylandClientState;
#[cfg(feature = "smithay_android")]
use std::collections::{HashMap, HashSet};
#[cfg(feature = "smithay_android")]
use std::sync::atomic::AtomicBool;
#[cfg(feature = "smithay_android")]
use std::sync::Arc;
#[cfg(feature = "smithay_android")]
use std::sync::Mutex;
#[cfg(feature = "smithay_android")]
use xkbcommon::xkb::{Context as XkbContext, Keymap as XkbKeymap};

// ── Helpers ──────────────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WinlandInputMode {
    Touch = 1,
    Trackpad = 2,
    Mouse = 4,
}

#[cfg(feature = "smithay_android")]
impl WinlandInputMode {
    pub(crate) fn from_bits(bits: i32) -> Self {
        match bits {
            1 => WinlandInputMode::Touch,
            2 => WinlandInputMode::Trackpad,
            4 => WinlandInputMode::Mouse,
            _ => {
                log::warn!(
                    "WinlandInputMode: invalid bits {}, defaulting to Touch",
                    bits
                );
                WinlandInputMode::Touch
            }
        }
    }

    pub(crate) fn to_bits(self) -> i32 {
        self as i32
    }
}

#[cfg(feature = "smithay_android")]
impl Default for WinlandInputMode {
    fn default() -> Self {
        WinlandInputMode::Touch
    }
}

/// Which input source owns the active grab. Touch and pointer paths stay
/// distinct (choose_focus_at_point remains the single unified hit-test);
/// this only records who armed the current InteractiveMode.
#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrabSource {
    Touch(i32),
    Pointer,
}

/// Central grab state (labwc input_mode pattern). Wraps the two legacy
/// Option grabs so move/resize can never be armed together. Additive:
/// legacy fields stay until all call sites migrate.
#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum InteractiveMode {
    #[default]
    Passthrough,
    Move,
    Resize,
    Menu,
    Cycle,
}

#[cfg(feature = "smithay_android")]
fn init_stage<T>(name: &str, f: impl FnOnce() -> T) -> T {
    log::info!("SmithayRuntime: init stage={}", name);
    f()
}

#[cfg(feature = "smithay_android")]
fn compute_dpi_scale() -> f64 {
    // Return the cached wl_output.scale set by resolution preset chips.
    // logical_size always equals surface_size, so the scale is purely
    // a UI-density multiplier from the client's perspective.
    crate::android::command_channel::get_scale() as f64
}

// ── AndroidSeatRuntime ───────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
pub(crate) struct DebugKeymap(pub(crate) XkbKeymap);

#[cfg(feature = "smithay_android")]
impl std::fmt::Debug for DebugKeymap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XkbKeymap").finish_non_exhaustive()
    }
}

/// Active touch manipulation of a floating window: titlebar drag moves it,
/// edge/corner drag resizes it (labwc-style interactive move/resize).
#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone)]
pub(crate) struct TouchMoveGrab {
    pub id: i32,
    pub wl: WlSurface,
    /// Finger offset inside the window (logical px) at grab time (move).
    pub dx: f64,
    pub dy: f64,
    /// Finger position at grab time (resize deltas measured from here).
    pub start_fx: f64,
    pub start_fy: f64,
    /// Window geometry at grab time.
    pub orig_x: i32,
    pub orig_y: i32,
    pub orig_w: i32,
    pub orig_h: i32,
    /// Opposite content edge at grab time (orig_x+orig_w / orig_y+orig_h).
    /// left/top resizes recompute position from the clamped size against
    /// this anchor, so L matches what the client can actually commit.
    pub anchor_rx: i32,
    pub anchor_by: i32,
    /// Resize edges (corners set two). All false = titlebar move.
    pub left: bool,
    pub right: bool,
    pub top_edge: bool,
    pub bottom: bool,
}

#[cfg(feature = "smithay_android")]
impl TouchMoveGrab {
    pub fn is_resize(&self) -> bool {
        self.left || self.right || self.top_edge || self.bottom
    }
}

#[cfg(feature = "smithay_android")]
#[derive(Debug)]
#[allow(dead_code)]
pub struct AndroidSeatRuntime {
    pub(crate) compositor_state: CompositorState,
    pub(crate) shm_state: ShmState,
    pub(crate) dmabuf_state: DmabufState,
    pub(crate) dmabuf_global: DmabufGlobal,
    pub(crate) xdg_shell_state: XdgShellState,
    pub(crate) layer_shell_state: WlrLayerShellState,
    pub(crate) _xdg_decoration_state: XdgDecorationState,
    pub(crate) seat_state: SeatState<Self>,
    pub(crate) output_manager_state: OutputManagerState,
    pub(crate) data_device_state: DataDeviceState,
    pub(crate) display_handle: DisplayHandle,
    pub(crate) seat: Seat<Self>,
    pub(crate) output: Output,
    pub(crate) keyboard: Option<smithay::input::keyboard::KeyboardHandle<Self>>,
    pub(crate) pointer: smithay::input::pointer::PointerHandle<Self>,
    pub(crate) touch: smithay::input::touch::TouchHandle<Self>,
    pub(crate) current_input_mode: WinlandInputMode,
    pub(crate) primary_touch_id: Option<i32>,
    pub(crate) injected_events: u64,
    pub(crate) focused_surface: Option<WlSurface>,
    pub(crate) viewporter_state: ViewporterState,
    pub(crate) fractional_scale_state: FractionalScaleManagerState,
    pub(crate) presentation_state: PresentationState,
    pub(crate) cursor_shape_state: CursorShapeManagerState,
    pub(crate) _single_pixel_buffer_state: SinglePixelBufferState,
    pub(crate) xdg_activation_state: XdgActivationState,
    pub(crate) primary_selection_state: PrimarySelectionState,
    pub(crate) relative_pointer_state: RelativePointerManagerState,
    pub(crate) foreign_toplevel_list_state: ForeignToplevelListState,
    pub(crate) virtual_keyboard_state: VirtualKeyboardManagerState,
    pub(crate) data_control_state: DataControlState,
    pub(crate) space: Space<WindowElement>,
    pub(crate) popups: PopupManager,
    pub(crate) wl_to_window: HashMap<WlSurface, Window>,
    pub(crate) unmanaged_surfaces: Vec<WlSurface>,
    /// Desktop LayerSurface handles for LayerMap (single source of truth
    /// for arrange/geometry/zone).
    pub(crate) desktop_layers: HashMap<WlSurface, DesktopLayerSurface>,
    pub(crate) last_seat_dispatch: String,
    pub(crate) last_focus_decision: String,
    pub(crate) cursor_status: Option<CursorImageStatus>,
    pub(crate) last_cursor_mode: String,
    /// Last painted cursor identity (variant + icon/surface + commit gen).
    /// Compared every render; transitions emit one `CursorFlip` debug line
    /// (corner-shape audit signal) — zero behavior change.
    pub(crate) last_cursor_paint_key: String,
    /// Server-side cursor theme (`wayland_cursor` via loopback client).
    /// `None` until the async loader delivers (or when no theme resolves) —
    /// procedural bitmaps stay the fallback until then.
    pub(crate) cursor_theme: Option<CursorThemeManager>,
    /// Loader-thread result channel. Polled (non-blocking) on the render
    /// path; dropped after the first delivery or disconnect.
    pub(crate) cursor_theme_rx:
        Option<crossbeam_channel::Receiver<Option<ThemeReady>>>,
    /// Server-side handle of the loopback theme client (stored at bind;
    /// used for same-thread pixel reads during assembly).
    pub(crate) cursor_theme_client: Option<Client>,
    pub(crate) android_modifiers: ModifiersState,
    pub(crate) text_input_manager_state: TextInputManagerState,
    pub(crate) idle_inhibit_manager_state: IdleInhibitManagerState,
    /// Surfaces currently holding an idle inhibitor. Per-surface accounting
    /// (not a blind counter): destroy of a surface releases its hold, so the
    /// set can never stick >0 after the owners are gone.
    pub(crate) idle_inhibitors: HashSet<WlSurface>,
    pub(crate) input_method_manager_state: InputMethodManagerState,
    pub(crate) swipe_starts: HashMap<i32, (f32, f32, f32, f32)>,
    pub(crate) active_touch_ids: HashSet<i32>,
    /// Fullscreen safety-exit candidates: finger id -> fullscreen window
    /// armed by a corner-zone press (try_begin_touch_manipulate). Fired on
    /// a tap-release in handle_touch_up, cleared on cancel. A tap is the
    /// only exit: fullscreen windows have no bar to press.
    pub(crate) fs_exit_candidate: HashMap<i32, WlSurface>,
    /// Pointer-button (trackpad/mouse, non-Touch modes) window drag.
    /// Touch mode uses touch_move_grab instead; exactly one is ever armed.
    pub(crate) pointer_move_grab: Option<TouchMoveGrab>,
    /// Child popup -> parent surface (for nested-submenu detection).
    pub(crate) popup_parents: HashMap<WlSurface, WlSurface>,
    /// Last constrained popup geometry we sent per surface (commit-time
    /// re-constrain guard): a client that keeps committing unclamped
    /// geometry gets exactly one re-configure per distinct geometry —
    /// never a configure storm. Cleared on convergence/destroy.
    pub(crate) popup_reconstrained:
        HashMap<WlSurface, smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    /// Freeze-once set: popups whose constrained geometry was imposed once
    /// and must not be re-evaluated on later (hover-redraw) commits — the
    /// re-evaluation is what made menus jump after opening. Cleared on
    /// convergence, explicit client reposition, or destroy. Rotation/scale
    /// changes dismiss popups outright, so no freeze can cross eras.
    pub(crate) settled_popups: HashSet<WlSurface>,
    /// Authoritative IMPOSE-constrained popup rect (parent-relative,
    /// committed-geometry space): written once in
    /// reconstrain_committed_popup, read by constrained_popup_loc while
    /// frozen. Lives OUTSIDE xdg cached state on purpose: smithay's
    /// per-commit `pending.last_acked = role.last_acked` restore wipes our
    /// in-place last_acked edit on the very next client commit, which is
    /// what defeated the freeze (render snapped back to the raw tree loc
    /// ~0.4-1.5s after imposing). Cleared with the freeze itself.
    pub(crate) popup_imposed:
        HashMap<WlSurface, smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    /// xdg toplevels waiting for their natural size (initial placement).
    pub(crate) initial_placement: HashMap<WlSurface, u32>,
    /// Last known floating size per surface (restore target on unmaximize).
    pub(crate) natural_size: HashMap<WlSurface, (i32, i32)>,
    /// User opted-out floating surfaces: a manual unmaximize inserts here
    /// and the auto-fit below never re-triggers for them (user intent wins
    /// over client growth). Pruned with the dead.
    pub(crate) auto_maximized: HashSet<WlSurface>,
    /// WinSpace unified diagnostic (measurement only, isolated): last
    /// configure WE sent per surface (size + serial), one-shot open
    /// guard, resize-armed flag consumed at the next commit, and the
    /// post_first_resize once-per-surface guard.
    pub(crate) winspace_sent: HashMap<WlSurface, (i32, i32, u32)>,
    pub(crate) winspace_open_logged: HashSet<WlSurface>,
    pub(crate) winspace_armed: HashSet<WlSurface>,
    pub(crate) resize_sync_logged: HashSet<WlSurface>,
    /// Last commit instant per surface (Chrome-recreate coalescing:
    /// a same-app_id newcomer retires entries silent for >3s).
    pub(crate) last_commit: HashMap<WlSurface, std::time::Instant>,
    /// Freeze triage (Phase 1, TEMPORARY): commit count per surface.
    /// Logged throttled (every 120th) in the commit handler so logcat
    /// proves whether a frozen window still commits.
    pub(crate) commit_diag: HashMap<WlSurface, u64>,
    /// Speed triage (TEMPORARY, Phase 1): CPU-copy sample counter for
    /// the throttled UpCpu log (main window SHM path only).
    pub(crate) up_cpu_n: u64,
    /// Delayed heal-pulse deadline (one-shot, overwrite-debounced): armed
    /// on every output dimension/scale change, fired from server.pump().
    /// Covers rotation-with-constant-scale, where the instant configure
    /// arrives while the client is still mid-rotation and gets latched.
    pub(crate) delayed_probe_at: Option<std::time::Instant>,
    /// Self-perpetuating pulse round (0 = freshly armed by an output
    /// change). Re-armed while non-structural stuck surfaces remain, up
    /// to MAX_PROBE_ROUNDS — slow ackers heal in round 2-3 instead of
    /// needing a manual scale toggle. Reset on every new arm.
    pub(crate) probe_rounds: u32,
    /// Instant of the last JNI resume (set by the ResumeRendering arm):
    /// per-layer commit freshness is judged against it — a layer whose
    /// last commit predates it never sent post-resume pixels, and no
    /// repaint machinery can fix that. Cleared once every layer has
    /// acked, so rotation pulses behave exactly as before. None = no
    /// resume seen (or already settled).
    pub(crate) last_resume_at: Option<std::time::Instant>,
    /// Monotonic commit generation per surface: texture-cache key =
    /// (dense surface id << 32) | seq. Bumped on every commit.
    pub(crate) commit_seq: HashMap<WlSurface, u64>,
    pub(crate) commit_seq_next: u64,
    /// Dense surface ids for cache keys (WlSurface ids aren't numeric).
    pub(crate) tex_surface_id: HashMap<WlSurface, u32>,
    pub(crate) tex_id_next: u32,
    /// Last cache key fully uploaded per surface: re-renders send empty
    /// pixels (no CPU copy) and the GL thread rebinds without re-upload.
    pub(crate) tex_sent_key: HashMap<WlSurface, u64>,
    /// P0 damage: latest commit's damage rects per surface in BUFFER
    /// pixels (Surface damage × buffer_scale, Buffer damage as-is).
    /// Consumed once by the next render that uploads; overwritten per
    /// commit. Bounded: one entry per surface, cleared on evict.
    pub(crate) surface_damage: HashMap<WlSurface, Vec<(i32, i32, i32, i32)>>,
    /// Absolute rects (x, y, w, h, above_parent, root, seq) of window
    /// subsurfaces rendered inside their parent's tree this frame.
    /// Rebuilt every render_all; drives subsurface hit-testing (topmost =
    /// above-subs by seq, then window) and ClipData origins. seq is the
    /// draw order within one window's walk (later = on top).
    pub(crate) subsurface_rects:
        HashMap<WlSurface, (i32, i32, i32, i32, bool, WlSurface, u32)>,
    /// Buffer identity of the last upload per surface (damage sub-updates
    /// are only valid against the same buffer object; a new buffer forces
    /// a full upload since its untouched regions may be garbage).
    pub(crate) surface_upload_buf:
        HashMap<WlSurface, smithay::reexports::wayland_server::backend::ObjectId>,
    /// RenderWatch (measurement only): last rect actually pushed to the
    /// GL thread per surface (x, y, w, h, scale bits, cache key, hit).
    /// Logged only on change — bounded, drag-paced.
    pub(crate) render_watch: HashMap<WlSurface, (i32, i32, i32, i32, u32, u64, bool)>,
    /// LayerWatch (measurement only): last rect pushed per LAYER surface
    /// (x, y, w, h, buf w/h, scale bits, cache key, hit). Same
    /// change-gated drain as render_watch.
    pub(crate) layer_watch: HashMap<WlSurface, (i32, i32, i32, i32, i32, i32, u32, u64, bool, &'static str)>,
    /// DIAG-ONLY (monitoring): last pushed popup quad per popup surface.
    /// Change-gated render_push log (no per-frame flood).
    pub(crate) popup_push_watch: HashMap<WlSurface, (i32, i32, i32, i32)>,
    /// DIAG-ONLY (monitoring): last popup anatomy fingerprint per popup
    /// surface. One line per popup, re-logged ONLY when the anatomy changes
    /// (parent kind, origin source, loc source, or pushed quad) — so a
    /// correct popup stays silent and a wrong one keeps repeating its own
    /// fingerprint every frame it is wrong. Not a flood guard on frames:
    /// it exists so every frame that is WRONG is identifiable in logs.
    pub(crate) popup_anatomy: HashMap<WlSurface, String>,
    
    /// Texture-evict surface ids awaiting GL-thread delivery. Evictions
    /// MUST be lossless (unlike frames, which may drop): a lost Evict
    /// leaks its texture forever and, worse, lets the 256-cap refusal
    /// desync producer belief (marked sent, never inserted) into
    /// permanent skips. Drained into every render vec head; restored on
    /// failed send.
    pub(crate) pending_evicts: Vec<u32>,
    /// Active touch titlebar-drag (move) or edge/corner-drag (resize).
    pub(crate) touch_move_grab: Option<TouchMoveGrab>,
    /// Central grab state mirroring the legacy grabs (additive, labwc pattern).
    /// choose_focus_at_point is deliberately untouched.
    pub(crate) interactive_mode: InteractiveMode,
    pub(crate) grab_source: Option<GrabSource>,
    /// Finger ids whose touch-down was deliberately NOT forwarded (synthetic
    /// right/middle-click gestures): their lift must not emit a lone touch-up.
    pub(crate) swallow_touch_up_ids: HashSet<i32>,
    pub(crate) swipe_cycle_armed: bool,
    pub(crate) last_window_cycle_ms: u32,
    pub(crate) window_cycle_cooldown_ms: u32,
    pub(crate) rendering_active: bool,
    pub(crate) xwayland_shell_state: XWaylandShellState,
    pub(crate) x11_wm: Option<X11Wm>,
    pub(crate) xwayland_client: Option<Client>,
    pub(crate) popup_grab_active: bool,
    pub(crate) popup_grab_surface: Option<WlSurface>,
    /// SSD button press pending release-confirmation: (finger id, window,
    /// button zone). Set at arm time on Close/Max/Min zones only; a matching
    /// release on the same button fires the action, anything else disarms.
    /// Pointer streams arm with id -1 (single stream, matches any release).
    pub(crate) ssd_armed: Option<(i32, WlSurface, crate::android::backend::wayland::input_router::SsdHit)>,
    /// xfwm4-theme SSD (W3a(t)): loaded once from the guest theme at
    /// construction; None -> procedural gray bar fallback.
    pub(crate) ssd_theme: Option<super::ssd_theme::SsdTheme>,
    /// Bar height shared by draw + hit (theme height, default 32).
    pub(crate) ssd_theme_bar_h: i32,
    pub(crate) relative_sensitivity: f32,
    pub(crate) mouse_last_pos: (f32, f32),
    pub(crate) pointer_button_pressed: bool,
    /// DIAG-ONLY (DndDiag monitoring): last button-press instant, and the
    /// last input event kind + instant. Read inside dropped()/cancelled()
    /// so the abort line carries timing + contamination context.
    pub(crate) dnd_last_press_at: Option<std::time::Instant>,
    pub(crate) dnd_last_input: (&'static str, std::time::Instant),
    /// Live DnD icon (surface + accumulated hotspot offset, anvil pattern).
    /// Set in dnd_requested, cleared in dropped()/cancelled()/destroyed.
    /// Render-only: never enters layout, hit-test, or focus.
    pub(crate) dnd_icon: Option<(WlSurface, Point<i32, Logical>)>,
    pub(crate) mouse_pressed_button: u32,
    pub(crate) touch_two_finger_tap_active: bool,
    pub(crate) physical_size: (i32, i32),
    pub(crate) screen_size: (i32, i32),
    pub(crate) foreign_toplevel_handles: HashMap<WlSurface, ForeignToplevelHandle>,
    pub(crate) wlr_foreign_toplevel_state: WlrForeignToplevelState,
    pub(crate) wlr_toplevel_handles: HashMap<WlSurface, WlrToplevelEntry>,
    pub(crate) minimized: HashMap<WlSurface, Point<i32, Logical>>,
    pub(crate) maximize_restore: HashMap<WlSurface, Point<i32, Logical>>,
    /// xdg #1+#5 (merged): relocate target armed with its configure serial.
    /// The space-element move happens in commit() once the client acks a
    /// serial >= armed — never before ack (jump+rollback). X11 surfaces
    /// bypass this (host authority, no Wayland ack).
    pub(crate) relocate_pending: HashMap<WlSurface, (Point<i32, Logical>, Serial)>,
    /// xdg #3 (complements the #4 guard): maximized/fullscreen requests
    /// that arrived before the first acked configure. Dropped requests
    /// would be lost forever, so they are remembered here as
    /// (maximized, fullscreen) and applied from commit() once committed
    /// state exists. Entries cancel out (max then unmax) before then.
    pub(crate) pending_early_state: HashMap<WlSurface, (bool, bool)>,
    /// P7: reposition (positioner + token) stashed while the popup has no
    /// committed state yet. Sent from commit() once an ack exists — never
    /// fired blindly at a popup still in its initial handshake.
    pub(crate) pending_reposition:
        HashMap<WlSurface, (smithay::wayland::shell::xdg::PositionerState, u32)>,
    pub(crate) fullscreen_restore:
        HashMap<WlSurface, smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    pub(crate) render_sender:
        crossbeam_channel::Sender<Vec<crate::android::backend::smithay_backend::RenderItem>>,
    pub(crate) clipboard_text: Arc<Mutex<String>>,
    pub(crate) last_activation_serial: Option<Serial>,
    pub(crate) trackpad_anchor: Option<(f32, f32)>,
    pub(crate) trackpad_pointer_initialized: bool,
    pub(crate) trackpad_moved: bool,
    pub(crate) trackpad_tap_fingers: Vec<i32>,
    pub(crate) trackpad_hold_start_ms: u32,
    pub(crate) trackpad_dragging: bool,
    pub(crate) xkb_keymap: DebugKeymap,
    pub(crate) ext_workspace_state: Option<ExtWorkspaceManagerState>,
    pub(crate) pointer_gestures_state: PointerGesturesState,
    pub(crate) pointer_constraints_state: PointerConstraintsState,
    pub(crate) keyboard_shortcuts_inhibit_state: KeyboardShortcutsInhibitState,
    pub(crate) commit_timing_manager_state: CommitTimingManagerState,
    pub(crate) content_type_state: ContentTypeState,
    pub(crate) session_lock_state: SessionLockManagerState,
    /// Confirmed screen lock: normal surfaces get no input and the lock
    /// surface (if any) renders on top of everything except the cursor.
    pub(crate) session_locked: bool,
    /// Lock request waiting for its first lock surface (confirmed then).
    pub(crate) pending_lock: Option<SessionLocker>,
    /// Current lock surface, if the locker provided one.
    pub(crate) lock_surface: Option<LockSurface>,
    /// Surface last sent text-input `enter` (avoids enter storms).
    pub(crate) last_ti_surface: Option<WlSurface>,
    pub(crate) xdg_dialog_state: XdgDialogState,
    pub(crate) xdg_toplevel_icon_manager: XdgToplevelIconManager,
    pub(crate) image_capture_source_state: ImageCaptureSourceState,
    pub(crate) output_capture_source_state: OutputCaptureSourceState,
    pub(crate) image_copy_capture_state: ImageCopyCaptureState,
    pub(crate) tearing_control_state: TearingControlState,
    pub(crate) output_management_state: OutputManagementState,
    pub(crate) screencopy_state: ScreencopyState,
    pub(crate) x11_window_to_surface: HashMap<u32, WlSurface>,
    /// Latest known geometry per override-redirect X window id, updated on
    /// new/map/configure_notify and removed on unmap/destroy. Unmanaged
    /// menus position themselves client-side; without this we render them
    /// at the legacy fallback slot and discard the client's position.
    pub(crate) x11_unmanaged_geo: HashMap<u32, smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    /// Latched pointer-anchored position per override-redirect X window id,
    /// set once when the surface appears with dummy geometry (w<=1||h<=1)
    /// and cleared on real geometry / unmap / destroy. Written only at
    /// events (&mut paths); read (pure &self) in unmanaged_origin.
    pub(crate) x11_unmanaged_anchor: HashMap<u32, (i32, i32)>,
    /// Pending XDG ping per X window id with send time. Swept in pump():
    /// entries older than the timeout are dropped with a warn (hung client)
    /// instead of growing unbounded. Cleared on unmap/destroy/disconnect.
    pub(crate) x11_pending_pings: HashMap<u32, std::time::Instant>,
    /// X windows mapped in X before their wl_surface existed (map arrived
    /// with wl=None). Completed in surface_associated when it arrives.
    pub(crate) pending_x11_maps: HashSet<u32>,
    /// Latest output size chosen by a guest-driven path (wlr-output-management
    /// or XRandR). Drained by the compositor loop into backend_state, which
    /// guest paths cannot borrow directly.
    pub(crate) pending_backend_surface_size: Option<(i32, i32)>,
    /// Last rect update_output_mode sent per X11 window id. Lets output
    /// changes skip re-sending an identical ConfigureNotify (churn that
    /// shocks fragile X clients on every redundant update).
    pub(crate) x11_last_configure: HashMap<u32, smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
}

// ── POPM/OVL/RSEQ dedup (DIAG-ONLY, no struct fields touched) ──
// key = "TAG|ObjectId"; value = (last_fp, stable_frames, emitted_fp).
// Emission needs the same fp on 2 consecutive frames (no spam while a
// menu is moving) and fires once per value afterwards.
static POPM_STATE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, (String, u32, String)>>,
> = std::sync::OnceLock::new();
static RSEQ_LAST: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();

/// DIAG-ONLY test tag for POPM/OVL/RSEQ/hit lines. Optional sysprop
/// `debug.winland.diag` (e.g. `su -c 'setprop debug.winland.diag T3'`);
/// unset/empty → None and the caller falls back to AUTO-d{depth}-{side}.
pub(crate) fn diag_test_tag() -> Option<String> {
    use std::ffi::CStr;
    let name = CStr::from_bytes_with_nul(b"debug.winland.diag\0").ok()?;
    let mut buf = [0 as libc::c_char; 92];
    // SAFETY: buffer sized PROP_VALUE_MAX; returns length or <=0.
    let len = unsafe { libc::__system_property_get(name.as_ptr(), buf.as_mut_ptr()) };
    if len <= 0 {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .trim()
        .to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// DIAG-ONLY positioner anchor rect for POPM (`None` when unavailable).
fn anchor_of(
    popup: &PopupKind,
) -> Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
    match popup {
        PopupKind::Xdg(ps) => Some(ps.with_pending_state(|st| st.positioner.anchor_rect)),
        _ => None,
    }
}
/// Staged-diag journal op (DIAG-ONLY): single-slot sharing forces push
/// and drain through one thread_local (see stg_zjournal).
enum StgZop {
    Push(u64, String, String, usize),
    Drain(u64),
}

/// Staged-diag INV counter op/result (DIAG-ONLY): bump and snapshot
/// share one thread_local through stg_inv_slot.
enum StgInvOp {
    Bump(&'static str),
    Snapshot,
}

/// Result of an StgInvOp (count for Bump, table for Snapshot).
enum StgInvOut {
    Count(u64),
    Table(Vec<(&'static str, u64)>),
}

#[cfg(feature = "smithay_android")]
impl AndroidSeatRuntime {
    pub(crate) fn new(
        display: &DisplayHandle,
        width: i32,
        height: i32,
        render_sender: crossbeam_channel::Sender<
            Vec<crate::android::backend::smithay_backend::RenderItem>,
        >,
    ) -> Result<Self, String> {
        log::info!("SmithayRuntime: init stage=compositor_state");
        let compositor_state =
            init_stage("compositor_state", || CompositorState::new::<Self>(display));
        log::info!("SmithayRuntime: init stage=shm_state");
        let shm_state = init_stage("shm_state", || {
            let formats = vec![
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888,
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Xrgb8888,
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Rgba8888,
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Rgbx8888,
            ];
            log::info!(
                "WinlandV2: SHM formats being registered: {:?}",
                formats
                    .iter()
                    .map(|f| format!("{:?}", f))
                    .collect::<Vec<_>>()
            );
            ShmState::new::<Self>(display, formats)
        });
        log::info!("SmithayRuntime: init stage=dmabuf_state");
        let mut dmabuf_state = DmabufState::new();
            let dmabuf_formats = vec![
                Format { code: Fourcc::Xbgr8888, modifier: Modifier::Linear },
                Format { code: Fourcc::Xbgr8888, modifier: Modifier::Invalid },
                Format { code: Fourcc::Xrgb8888, modifier: Modifier::Linear },
                Format { code: Fourcc::Xrgb8888, modifier: Modifier::Invalid },
                Format { code: Fourcc::Abgr8888, modifier: Modifier::Linear },
                Format { code: Fourcc::Abgr8888, modifier: Modifier::Invalid },
                Format { code: Fourcc::Argb8888, modifier: Modifier::Linear },
                Format { code: Fourcc::Argb8888, modifier: Modifier::Invalid },
            ];
        let dmabuf_global =
            dmabuf_state.create_global::<AndroidSeatRuntime>(
                display, dmabuf_formats
            );
        log::info!("SmithayRuntime: init stage=layer_shell_state");
        let layer_shell_state = init_stage("layer_shell_state", || {
            WlrLayerShellState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=xdg_shell_state");
        let xdg_shell_state = init_stage("xdg_shell_state", || XdgShellState::new::<Self>(display));
        log::info!("SmithayRuntime: init stage=xdg_decoration_state");
        let xdg_decoration_state = init_stage("xdg_decoration_state", || {
            XdgDecorationState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=output_manager_state");
        let output_manager_state = init_stage("output_manager_state", || {
            OutputManagerState::new_with_xdg_output::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=data_device_state");
        let data_device_state = init_stage("data_device_state", || {
            DataDeviceState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=viewporter_state");
        let viewporter_state =
            init_stage("viewporter_state", || ViewporterState::new::<Self>(display));
        log::info!("SmithayRuntime: init stage=fractional_scale_state");
        let fractional_scale_state = init_stage("fractional_scale_state", || {
            FractionalScaleManagerState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=presentation_state");
        let presentation_state = init_stage("presentation_state", || {
            PresentationState::new::<Self>(display, libc::CLOCK_MONOTONIC as u32)
        });
        log::info!("SmithayRuntime: init stage=cursor_shape_state");
        let cursor_shape_state = init_stage("cursor_shape_state", || {
            CursorShapeManagerState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=single_pixel_buffer_state");
        let _single_pixel_buffer_state = init_stage("single_pixel_buffer_state", || {
            SinglePixelBufferState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=xdg_activation_state");
        let xdg_activation_state = init_stage("xdg_activation_state", || {
            XdgActivationState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=primary_selection_state");
        let primary_selection_state = init_stage("primary_selection_state", || {
            PrimarySelectionState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=relative_pointer_state");
        let relative_pointer_state = init_stage("relative_pointer_state", || {
            RelativePointerManagerState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=foreign_toplevel_list_state");
        let foreign_toplevel_list_state = init_stage("foreign_toplevel_list_state", || {
            ForeignToplevelListState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=wlr_foreign_toplevel_state");
        let wlr_foreign_toplevel_state = init_stage("wlr_foreign_toplevel_state", || {
            WlrForeignToplevelState::create_global::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=virtual_keyboard_state");
        let virtual_keyboard_state = init_stage("virtual_keyboard_state", || {
            VirtualKeyboardManagerState::new::<Self, _>(display, |client| {
                // Permissive for now: no trusted-IME registry exists yet, and
                // guest IMEs (e.g. onboard) need this to function. Log every
                // bind so a rogue key-injecting client is traceable; future
                // work: restrict to the focused client's Id.
                log::warn!(
                    "VirtualKeyboard: bind granted to client {:?} (permissive filter — audit)",
                    client.id()
                );
                true
            })
        });
        log::info!("SmithayRuntime: init stage=data_control_state");
        let data_control_state = init_stage("data_control_state", || {
            DataControlState::new::<Self, _>(display, Some(&primary_selection_state), |client| {
                // Same permissive-with-audit posture as virtual_keyboard:
                // clipboard managers need this; every bind is logged.
                log::warn!(
                    "DataControl: bind granted to client {:?} (permissive filter — audit)",
                    client.id()
                );
                true
            })
        });
        log::info!("SmithayRuntime: init stage=pointer_constraints_state");
        let pointer_constraints_state = init_stage("pointer_constraints_state", || {
            PointerConstraintsState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=text_input_manager_state");
        let text_input_manager_state = init_stage("text_input_manager_state", || {
            TextInputManagerState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=idle_inhibit_manager_state");
        let idle_inhibit_manager_state = init_stage("idle_inhibit_manager_state", || {
            IdleInhibitManagerState::new::<Self>(display)
        });
        log::info!("SmithayRuntime: init stage=input_method_manager_state");
        let input_method_manager_state = init_stage("input_method_manager_state", || {
            InputMethodManagerState::new::<Self, _>(display, |client| {
                log::warn!(
                    "InputMethod: bind granted to client {:?} (permissive filter — audit)",
                    client.id()
                );
                true
            })
        });

        // ext-workspace INTENTIONALLY not advertised. Evidence from
        // libxfce4windowing 4.20 source
        // (xfw-screen-wayland.c:_xfw_screen_wayland_get_window_workspace):
        // with a REAL workspace manager, window<->workspace association
        // ALWAYS returns NULL ("not available on Wayland") — the real
        // backend has no mapping code, and no compositor-side events can
        // change that. Without the global, libxfce4windowing falls back
        // to its DUMMY manager (one group + one active workspace) and
        // every window gets a working workspace: tasklist/pager filtering
        // works on our single-workspace desktop. Pager segfaults from an
        // empty manager are avoided the same way (dummy always has its
        // workspace). Revisit if upstream implements the real backend
        // (needs ext-foreign-toplevel-info, absent from wayland-protocols
        // 0.32).
        //
        // Likewise DELIBERATELY absent (audit-missing, XFCE degrades
        // gracefully with a warning only — advertising unhonored
        // interfaces is worse than clean absence):
        // - ext-idle-notify-v1 (xfpm-idle-wayland.c:115 warns and continues;
        //   needs a dedicated calloop LoopHandle — the only calloop here is
        //   Xwayland-scoped, wrong lifecycle for idle timers).
        // - zwlr_output_power_management_v1 (xfpm-dpms-wayland.c:147 warns
        //   and continues; honoring set_mode would require real display
        //   power control this device cannot promise).
        log::info!("SmithayRuntime: init stage=pointer_gestures_state");
        let pointer_gestures_state = init_stage("pointer_gestures_state", || {
            PointerGesturesState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=keyboard_shortcuts_inhibit_state");
        let keyboard_shortcuts_inhibit_state = init_stage("keyboard_shortcuts_inhibit_state", || {
            KeyboardShortcutsInhibitState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=commit_timing_manager_state");
        let commit_timing_manager_state = init_stage("commit_timing_manager_state", || {
            CommitTimingManagerState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=content_type_state");
        let content_type_state = init_stage("content_type_state", || {
            ContentTypeState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=session_lock_state");
        let session_lock_state = init_stage("session_lock_state", || {
            SessionLockManagerState::new::<Self, _>(display, |_client| true)
        });

        log::info!("SmithayRuntime: init stage=xdg_dialog_state");
        let xdg_dialog_state = init_stage("xdg_dialog_state", || {
            XdgDialogState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=xdg_toplevel_icon_manager");
        let mut xdg_toplevel_icon_manager = init_stage("xdg_toplevel_icon_manager", || {
            XdgToplevelIconManager::new::<Self>(display)
        });
        xdg_toplevel_icon_manager.add_icon_size(16);
        xdg_toplevel_icon_manager.add_icon_size(32);
        xdg_toplevel_icon_manager.add_icon_size(64);

        log::info!("SmithayRuntime: init stage=image_capture_source_state");
        let image_capture_source_state = ImageCaptureSourceState::new();

        log::info!("SmithayRuntime: init stage=output_capture_source_state");
        let output_capture_source_state = init_stage("output_capture_source_state", || {
            OutputCaptureSourceState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=image_copy_capture_state");
        let image_copy_capture_state = init_stage("image_copy_capture_state", || {
            ImageCopyCaptureState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=tearing_control_state");
        let tearing_control_state = init_stage("tearing_control_state", || {
            TearingControlState::new::<Self>(display)
        });

        log::info!("SmithayRuntime: init stage=output_management_state");
        let output_management_state =
            init_stage("output_management_state", || {
                OutputManagementState::create_global::<Self>(display)
            });

        log::info!("SmithayRuntime: init stage=screencopy_state");
        let screencopy_state = init_stage("screencopy_state", || {
            ScreencopyState::create_global::<Self>(display)
        });

        log::info!(
            "SmithayRuntime: init stage=output size={}x{}",
            width,
            height
        );
        let phys = crate::android::command_channel::get_physical_size();
        log::info!(
            "SmithayRuntime: Creating output physical_size_mm=({}, {}) make=Winland model=Android",
            phys.0,
            phys.1
        );
        let output = Output::new(
            "android-0".to_string(),
            PhysicalProperties {
                size: (phys.0.max(1), phys.1.max(1)).into(),
                subpixel: Subpixel::Unknown,
                make: "Winland".into(),
                model: "Android".into(),
                serial_number: String::new(),
            },
        );
        let mode = OutputMode {
            size: (width, height).into(),
            refresh: 60000,
        };
        log::info!(
            "SmithayRuntime: Calling create_global for wl_output mode={}x{}",
            width,
            height
        );
        output.create_global::<Self>(display);
        let scale = compute_dpi_scale();
        // Advertise the well-known fallback mode as well so clients always
        // see both modes even before any update_output_mode call.
        // (change_current_state/set_preferred auto-add unknown modes, but an
        // explicit add_mode keeps the advertisement robust.)
        output.add_mode(OutputMode {
            size: (1080, 1920).into(),
            refresh: 60000,
        });
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            // Advertise integer 1 to integer-only clients (Mutter parity):
            // ceil(1.25)=2 made GTK3 panels lay out at physical/2 while we
            // arrange at physical/1.25 (measured: 1148-wide panel in an
            // 1837 space). Fractional clients still get 1.25 via preferred.
            Some(Scale::Custom {
                advertised_integer: 1,
                fractional: scale,
            }),
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        {
            let pp = output.physical_properties();
            let loc = output.current_location();
            log::info!(
                "SmithayRuntime: Output inner state after creation: make={:?} model={:?} phys_size=({},{}) loc=({},{}) cur_mode={:?} modes={:?}",
                pp.make, pp.model,
                pp.size.w, pp.size.h,
                loc.x, loc.y,
                output.current_mode(),
                output.modes()
            );
        }
        log::info!(
            "SmithayRuntime: wl_output global created ({}x{}@60)",
            width,
            height
        );

        log::info!("SmithayRuntime: init stage=seat_state");
        let mut seat_state = init_stage("seat_state", SeatState::<Self>::new);
        log::info!("SmithayRuntime: creating wl_seat global");
        let mut seat = init_stage("seat_creation", || {
            seat_state.new_wl_seat(display, "android-seat")
        });
        log::info!("SmithayRuntime: init stage=keyboard");

        let context = XkbContext::new(0);

        if let Ok(root) = std::env::var("XKB_CONFIG_ROOT") {
            let rules_path = std::path::Path::new(&root).join("rules/evdev");
            if rules_path.exists() {
                log::info!(
                    "SmithayRuntime: Verified XKB rules exist at {}",
                    rules_path.display()
                );
            } else {
                log::error!(
                    "SmithayRuntime: XKB rules MISSING at {}",
                    rules_path.display()
                );
            }
        }

        let xkb_keymap = XkbKeymap::new_from_names(&context, "evdev", "pc105", "us,ara", "", None, 0)
            .ok_or_else(|| {
            "failed to load default xkb keymap (tried evdev/pc105/us,ara fallback)".to_string()
        })?;

        let keyboard = Some(
            seat.add_keyboard(XkbConfig { layout: "us,ara", ..Default::default() }, 200, 25)
                .map_err(|e| format!("failed to add keyboard: {:?}", e))?,
        );
        log::info!("SmithayRuntime: xkb initialized successfully with evdev/pc105/us,ara");

        log::info!("SmithayRuntime: init stage=pointer");
        let pointer = init_stage("pointer", || seat.add_pointer());
        log::info!("SmithayRuntime: init stage=touch");
        let touch = init_stage("touch", || seat.add_touch());
        log::info!("SmithayRuntime: init stage=complete");

        let mut space = Space::default();
        space.map_output(&output, (0, 0));
        log::info!(
            "SmithayRuntime: Space mapped output '{}' at (0,0)",
            output.name()
        );

        // Guest xfwm4 theme lives on disk (rootfs persists post-install),
        // so eager load here is safe; None keeps the procedural gray bar.
        let ssd_theme = super::ssd_theme::load_theme();
        let ssd_theme_bar_h = ssd_theme.as_ref().map(|t| t.bar_h).unwrap_or(32);
        let runtime = Self {
            ssd_theme_bar_h,
            ssd_theme,
            compositor_state,
            shm_state,
            dmabuf_state,
            dmabuf_global,
            xdg_shell_state,
            layer_shell_state,
            _xdg_decoration_state: xdg_decoration_state,
            seat_state,
            output_manager_state,
            data_device_state,
            display_handle: display.clone(),
            seat,
            output,
            keyboard,
            pointer,
            touch,
            current_input_mode: WinlandInputMode::Touch,
            primary_touch_id: None,
            injected_events: 0,
            focused_surface: None,
            space,
            popups: PopupManager::default(),
            wl_to_window: HashMap::new(),
            unmanaged_surfaces: Vec::new(),
            desktop_layers: HashMap::new(),
            last_seat_dispatch: "none".to_string(),
            last_focus_decision: "none".to_string(),
            cursor_status: None,
            last_cursor_mode: "fallback:named:Default".to_string(),
            last_cursor_paint_key: String::new(),
            cursor_theme: None,
            cursor_theme_rx: None,
            cursor_theme_client: None,
            android_modifiers: ModifiersState::default(),
            text_input_manager_state,
            idle_inhibit_manager_state,
            idle_inhibitors: HashSet::new(),
            input_method_manager_state,
            swipe_starts: HashMap::new(),
            active_touch_ids: HashSet::new(),
            fs_exit_candidate: HashMap::new(),
            pointer_move_grab: None,
            popup_parents: HashMap::new(),
            popup_reconstrained: HashMap::new(),
            settled_popups: HashSet::new(),
            popup_imposed: HashMap::new(),
            initial_placement: HashMap::new(),
            natural_size: HashMap::new(),
            auto_maximized: HashSet::new(),
            winspace_sent: HashMap::new(),
            winspace_open_logged: HashSet::new(),
            winspace_armed: HashSet::new(),
            resize_sync_logged: HashSet::new(),
            last_commit: HashMap::new(),
            commit_diag: HashMap::new(),
            up_cpu_n: 0,
            delayed_probe_at: None,
            probe_rounds: 0,
            last_resume_at: None,
            commit_seq: HashMap::new(),
            commit_seq_next: 0,
            tex_surface_id: HashMap::new(),
            tex_id_next: 1,
            tex_sent_key: HashMap::new(),
            surface_damage: HashMap::new(),
            subsurface_rects: HashMap::new(),
            surface_upload_buf: HashMap::new(),
            render_watch: HashMap::new(),
            layer_watch: HashMap::new(),
            popup_push_watch: HashMap::new(),
            popup_anatomy: HashMap::new(),
            pending_evicts: Vec::new(),
            touch_move_grab: None,
            interactive_mode: InteractiveMode::Passthrough,
            grab_source: None,
            swallow_touch_up_ids: HashSet::new(),
            swipe_cycle_armed: false,
            last_window_cycle_ms: 0,
            window_cycle_cooldown_ms: 250,
            rendering_active: true,
            minimized: HashMap::new(),
            maximize_restore: HashMap::new(),
            relocate_pending: HashMap::new(),
            pending_early_state: HashMap::new(),
            pending_reposition: HashMap::new(),
            fullscreen_restore: HashMap::new(),
            xwayland_shell_state: init_stage("xwayland_shell_state", || {
                XWaylandShellState::new::<Self>(display)
            }),
            x11_wm: None,
            xwayland_client: None,
            popup_grab_active: false,
            popup_grab_surface: None,
            ssd_armed: None,
            relative_sensitivity: 1.0,
            mouse_last_pos: (0.0, 0.0),
            pointer_button_pressed: false,
            dnd_last_press_at: None,
            dnd_last_input: ("boot", std::time::Instant::now()),
            dnd_icon: None,
            mouse_pressed_button: 0,
            touch_two_finger_tap_active: false,
            physical_size: crate::android::command_channel::get_physical_size(),
            screen_size: (width, height),
            foreign_toplevel_handles: HashMap::new(),
            wlr_foreign_toplevel_state,
            wlr_toplevel_handles: HashMap::new(),
            viewporter_state,
            fractional_scale_state,
            presentation_state,
            cursor_shape_state,
            _single_pixel_buffer_state,
            xdg_activation_state,
            primary_selection_state,
            relative_pointer_state,
            foreign_toplevel_list_state,
            virtual_keyboard_state,
            data_control_state,
            render_sender,
            clipboard_text: Arc::new(Mutex::new(String::new())),
            last_activation_serial: None,
            trackpad_anchor: None,
            trackpad_pointer_initialized: false,
            trackpad_moved: false,
            trackpad_tap_fingers: Vec::new(),
            trackpad_hold_start_ms: 0,
            trackpad_dragging: false,
            xkb_keymap: DebugKeymap(xkb_keymap),
            ext_workspace_state: None,
            pointer_gestures_state,
            pointer_constraints_state,
            keyboard_shortcuts_inhibit_state,
            commit_timing_manager_state,
            content_type_state,
            session_lock_state,
            session_locked: false,
            pending_lock: None,
            lock_surface: None,
            last_ti_surface: None,
            xdg_dialog_state,
            xdg_toplevel_icon_manager,
            image_capture_source_state,
            output_capture_source_state,
            image_copy_capture_state,
            tearing_control_state,
            output_management_state,
            screencopy_state,
            x11_window_to_surface: HashMap::new(),
            x11_unmanaged_geo: HashMap::new(),
            x11_unmanaged_anchor: HashMap::new(),
            x11_pending_pings: HashMap::new(),
            pending_x11_maps: HashSet::new(),
            pending_backend_surface_size: None,
            x11_last_configure: HashMap::new(),
        };
        Ok(runtime)
    }

    /// Desync repair for layer clients (shared by the no-op path and the
    /// delayed heal pulse): poke every layer whose committed buffer size
    /// lags its arranged grant. Returns the poke count.
    /// Criterion (contamination-free): committed `last_acked.state.size`
    /// vs the fresh GRANT `server_pending.size` AFTER arrange() — never
    /// `layer_geometry()`, whose size is the stale buffer view itself
    /// (comparing against it is self-comparison and misses everything).
    /// Guards: skips dead/zero-area/never-committed surfaces (no baseline,
    /// G4) and PHYSICAL-pixel buffers under fractional scale (integer-only
    /// GTK3 clients can never match logical sizes — poking them is a
    /// useless storm). Bounded: one configure per surface per call.
    /// arrange() is idempotent and change-gated: a second run with the
    /// same sizes sends nothing.
    pub(crate) fn heal_stale_layers(&self) -> u32 {
        use smithay::desktop::layer_map_for_output;
        let (uw, uh) = self.usable_screen_size();
        let (mw, mh) = self
            .output
            .current_mode()
            .map(|m| (m.size.w, m.size.h))
            .unwrap_or((uw, uh));
        // Logical bounds: the absolute target. A post-arrange grant can
        // never legitimately exceed them (arrange caps by source).
        let scale = self.output.current_scale().fractional_scale().max(0.1);
        let (lw, lh) = ((mw as f64 / scale).round() as i32, (mh as f64 / scale).round() as i32);
        // Refresh the grant first so pending == what arrange just computed.
        // No guard is held across the calls below (sequential locks only).
        layer_map_for_output(&self.output).arrange();
        let layer_wls: Vec<WlSurface> = self.desktop_layers.keys().cloned().collect();
        let mut poked = 0u32;
        for wl in &layer_wls {
            if !wl.is_alive() {
                continue;
            }
            let Some(layer) = self
                .layer_shell_state
                .layer_surfaces()
                .find(|l| l.wl_surface() == wl)
            else {
                continue;
            };
            // Fresh grant (what the client was last asked to draw).
            let grant = layer.with_pending_state(|s| s.size);
            let Some(grant) = grant else {
                continue;
            };
            if grant.w <= 0 || grant.h <= 0 {
                continue;
            }
            // Double-blind guard: a grant outside logical bounds means the
            // arrange INPUTS (mode/scale objects) are torn, not the client.
            // Poking would cement the corruption (ask the client to draw
            // the torn size) — log + skip instead. Recurrence of this line
            // (esp. 35[2]-class surfaces) escalates to output-object
            // atomicity work, not more pokes.
            if grant.w > lw || grant.h > lh {
                log::warn!(
                    "torn grant wl={:?} grant={}x{} logical={}x{} (inputs torn, poke skipped)",
                    wl.id(),
                    grant.w,
                    grant.h,
                    lw,
                    lh,
                );
                continue;
            }
            // Committed baseline (what the client actually drew).
            let committed = layer.with_committed_state(|s| {
                s.and_then(|st| st.size).map(|z| (z.w, z.h))
            });
            let Some((cw, ch)) = committed else {
                continue;
            };
            if cw <= 0 || ch <= 0 {
                continue;
            }
            if cw == grant.w && ch == grant.h {
                continue;
            }
            // Physical-pixel buffer under fractional scale: structural,
            // not desync. Poking cannot make an integer-only client
            // draw logical sizes.
            if (cw == mw || ch == mh) && (cw > uw || ch > uh) {
                continue;
            }
            layer.send_configure();
            poked += 1;
        }
        poked
    }

    /// Preferred popup location (closes the reconstrain/render spatial
    /// gap): the IMPOSE-constrained loc when the popup is frozen
    /// (settled_popups reads the authoritative popup_imposed store), else
    /// the live flip/slide evaluation (evaluated_popup_loc — same policy
    /// as the impose, so the first frame is already final and no
    /// open-jump can appear). Frozen preference keeps render+hit glued
    /// to the single imposed position even as the client recommits raw
    /// geometry on hover redraws (the post-open jump).
    /// Self-invalidating: settled clears on true convergence, explicit
    /// client reposition, destroy, or output-change dismissal.
    pub(crate) fn constrained_popup_loc(
        &self,
        popup: &smithay::desktop::PopupKind,
        tree_loc: Point<i32, Logical>,
    ) -> Point<i32, Logical> {
        use smithay::desktop::PopupKind;
        let pwl = match popup {
            PopupKind::Xdg(ps) => ps.wl_surface().clone(),
            _ => return tree_loc,
        };
        let frozen = self.settled_popups.contains(&pwl);
        if frozen {
            // Authoritative imposed loc: immune to smithay's per-commit
            // last_acked restore (which reinstates the client's raw acked
            // configure on every commit). Missing entry is defensive-only;
            // impose always writes both maps together.
            if let Some(imp) = self.popup_imposed.get(&pwl) {
                return imp.loc;
            }
            return tree_loc;
        }
        // Unfrozen: evaluate the placement NOW (same policy as impose).
        // The tree loc is the positioner's raw output; rendering it slid
        // shows the open-position while the impose lands on the flip —
        // that split IS the open-jump. Render and hit share this
        // function, so both stay glued by construction.
        self.evaluated_popup_loc(popup, tree_loc)
    }

    /// Which authority supplied the loc constrained_popup_loc returned.
    /// DIAG-ONLY: named because a popup drawn at the wrong place is almost
    /// always one of these four, and the log must say WHICH rather than
    /// implying the tree is at fault (it usually is not).
    fn popup_loc_source(&self, popup: &PopupKind, tree_loc: Point<i32, Logical>) -> &'static str {
        let pwl = match popup {
            PopupKind::Xdg(ps) => ps.wl_surface(),
            _ => return "non-xdg",
        };
        if !self.settled_popups.contains(pwl) {
            return "evaluated";
        }
        if self.popup_imposed.contains_key(pwl) {
            "imposed"
        } else {
            // Frozen but no imposed entry: constrained_popup_loc falls back
            // to the tree loc. Surfaced because it silently ignores the
            // placement policy for this frame.
            "frozen-no-imposed(tree)"
        }
    }

    /// Why nested_popup_frame chose the origin it used (DIAG-ONLY). The
    /// four cases a wrong submenu can take, in the order they are checked:
    /// depth-1 (parent IS the loop root — no chain needed), popup-chain
    /// (real resolved ancestor origin), window, layer, fallback.
    fn popup_origin_kind(
        &self,
        popup: &PopupKind,
        parent_wl: &WlSurface,
        chosen: (i32, i32),
    ) -> &'static str {
        let ps = match popup {
            PopupKind::Xdg(ps) => ps,
            _ => return "non-xdg",
        };
        if ps.get_parent_surface().as_ref() == Some(parent_wl) {
            return "depth1(root)";
        }
        // popup-chain (before window/layer: a popup parent can never be a
        // window/layer surface, so this is unambiguous).
        if let Some(p) = ps.get_parent_surface() {
            if self.popup_chain_origin(&p) == Some(chosen) {
                return "popup-chain";
            }
        }
        match ps.get_parent_surface() {
            None => "none",
            Some(_) => {
                if let Some(p) = ps.get_parent_surface() {
                    if self.popup_parents.get(&p).is_none() {
                        // Parent not in our chain map: popup_chain_origin
                        // returns None, so this popup got the raw fallback
                        // (0, reserved_top) — the classic "submenu opens in
                        // a far corner" signature.
                        return "orphan-parent(no-chain)";
                    }
                }
                "fallback"
            }
        }
    }

    /// DIAG-ONLY buffer-margin probe for the Termux-X11 reference
    /// comparison. Returns (buf_w, buf_h, fmt_tag, alpha(0,0),
    /// alpha(content)): the two pixels that decide whether the committed
    /// buffer carries the declared shadow margin. -1 = unreadable/absent.
    /// fmt_tag: 1=Argb8888, 2=Xrgb8888 (alpha byte meaningless), 0=other.
    /// Read-only: same with_buffer_contents/shm_slice path as the blit,
    /// no state touched.
    fn popup_buffer_probe(popup: &PopupKind) -> (i32, i32, i32, i32, i32) {
        use smithay::reexports::wayland_server::protocol::wl_shm::Format;
        use smithay::wayland::shm::with_buffer_contents;
        let geo = popup.geometry();
        let (cx, cy) = (geo.loc.x, geo.loc.y);
        let Some(buffer) = Self::get_surface_buffer(popup.wl_surface()) else {
            return (0, 0, 0, -1, -1);
        };
        let mut out = (0, 0, 0, -1, -1);
        let _ = with_buffer_contents(&buffer, |ptr, len, info| {
            let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                return;
            };
            let w = info.width as i32;
            let h = info.height as i32;
            let tag = match info.format {
                Format::Argb8888 => 1,
                Format::Xrgb8888 => 2,
                _ => 0,
            };
            let alpha_at = |x: i32, y: i32| -> i32 {
                if x < 0 || y < 0 || x >= w || y >= h {
                    return -1;
                }
                let idx =
                    info.offset as usize + y as usize * info.stride as usize + x as usize * 4 + 3;
                slice.get(idx).copied().map(|b| b as i32).unwrap_or(-1)
            };
            out = (w, h, tag, alpha_at(0, 0), alpha_at(cx, cy));
        });
        out
    }

    /// DIAG-ONLY popup anatomy monitor. Emits ONE line per popup describing
    /// every authority that feeds its position, so a mis-placed menu names
    /// its own culprit instead of requiring arithmetic from the reader:
    ///   id, parent kind, resolved origin + why, tree loc, committed loc,
    ///   imposed loc, constrained loc + which source won, frozen flag,
    ///   surface size/content offset.
    /// Re-logged only when the fingerprint changes — a correct popup logs
    /// once, a wrong one repeats every frame (proves it is stuck, not a
    /// transient open-jump). `out` collects lines so the caller logs them
    /// outside the popup iteration.
    fn log_popup_anatomy(
        &mut self,
        popup: &PopupKind,
        parent_wl: &WlSurface,
        tree_loc: Point<i32, Logical>,
        chosen_origin: (i32, i32),
        out: &mut Vec<String>,
    ) {
        let pwl = popup.wl_surface().clone();
        let source = self.popup_loc_source(popup, tree_loc);
        let constrained = self.constrained_popup_loc(popup, tree_loc);
        let kind = self.popup_origin_kind(popup, parent_wl, chosen_origin);
        // Chain trace for the popup's DECLARED parent: names the exact step
        // that fails when a nested menu lands in a corner. Empty for
        // depth-1 (no chain needed).
        let (decl_parent, chain_trace) = match popup {
            PopupKind::Xdg(ps) => match ps.get_parent_surface() {
                Some(p) => {
                    let (_, t) = self.popup_chain_trace(&p);
                    (Some(p), t)
                }
                None => (None, String::new()),
            },
            _ => (None, String::new()),
        };
        let (comx, comy) = match popup {
            PopupKind::Xdg(ps) => ps
                .with_committed_state(|s| s.map(|st| (st.geometry.loc.x, st.geometry.loc.y)))
                .unwrap_or((i32::MIN, i32::MIN)),
            _ => (i32::MIN, i32::MIN),
        };
        let imposed = self
            .popup_imposed
            .get(&pwl)
            .map(|i| format!("({},{})", i.loc.x, i.loc.y))
            .unwrap_or_else(|| "-".to_string());
        let geo = popup.geometry();
        // Buffer-margin probe (see popup_buffer_probe): buf dims and the
        // two alpha samples join the fingerprint so the buf-bearing frame
        // re-logs (first frames carry buf=0x0 and cannot decide the margin
        // question).
        let (bufw, bufh, fmttag, a00, acc) = Self::popup_buffer_probe(popup);
        // Order matters: a layer/window parent is checked BEFORE "popup",
        // because desktop_layers/wl_to_window hold real surfaces too and
        // the generic popup test used to swallow them.
        let parent_kind = match decl_parent.as_ref() {
            None => "none",
            Some(p) => {
                if self.wl_to_window.contains_key(p) {
                    "window"
                } else if self.layer_origin_for_wl(p).is_some() {
                    "layer"
                } else if self.popup_parents.values().any(|c| c == p)
                    || self.popups.find_popup(p).is_some()
                {
                    "popup"
                } else {
                    "unknown"
                }
            }
        };
        let parent_id = match decl_parent.as_ref() {
            Some(p) => format!("{:?}", p.id()),
            None => "-".to_string(),
        };
        // I9 (DIAG-ONLY): committed vs constrained diverge with no
        // frozen/imposed authority and no fallback origin to explain it.
        // Runs on EVERY call (not change-gated) by design.
        if comx != i32::MIN
            && (comx != constrained.x || comy != constrained.y)
            && !self.settled_popups.contains(&pwl)
            && self.popup_imposed.get(&pwl).is_none()
            && kind != "fallback"
            && kind != "orphan-parent(no-chain)"
        {
            Self::stg_inv(
                "I9",
                format!(
                    "frame={} id={:?} committed=({},{}) constrained=({},{}) src={} kind={}",
                    Self::stg_frame(),
                    pwl.id(),
                    comx,
                    comy,
                    constrained.x,
                    constrained.y,
                    source,
                    kind
                ),
            );
        }
        // I7-MIN (DIAG-ONLY): committed never arrived for N straight
        // frames (client not acking configures). Warns every 30th frame.
        {
            thread_local! { static MINC: std::cell::RefCell<std::collections::HashMap<String, u32>> = std::cell::RefCell::new(std::collections::HashMap::new()); }
            MINC.with(|m| {
                let mut m = m.borrow_mut();
                let key = format!("{:?}", pwl.id());
                if comx == i32::MIN {
                    let n = m.get(&key).copied().unwrap_or(0) + 1;
                    m.insert(key.clone(), n);
                    if n % 30 == 0 {
                        Self::stg_inv(
                            "I7",
                            format!(
                                "frame={} id={:?} no-committed for {} frames (client never acked)",
                                Self::stg_frame(),
                                pwl.id(),
                                n
                            ),
                        );
                    }
                } else {
                    m.remove(&key);
                }
            });
        }
        let fp = format!(
            "{}|{}|{},{}|{},{}|{},{}|{}|{},{}|{}|{},{}|{}|{}|{},{}|{}|{}|{}",
            kind,
            parent_kind,
            chosen_origin.0,
            chosen_origin.1,
            tree_loc.x,
            tree_loc.y,
            comx,
            comy,
            imposed,
            constrained.x,
            constrained.y,
            source,
            geo.size.w,
            geo.size.h,
            parent_id,
            chain_trace,
            bufw,
            bufh,
            fmttag,
            a00,
            acc,
        );
        if self.popup_anatomy.get(&pwl) == Some(&fp) {
            return;
        }
        self.popup_anatomy.insert(pwl.clone(), fp);
        out.push(format!(
            "PopupDiag: anatomy id={:?} parent_id={} origin={} origin_kind={} parent={} tree=({},{}) committed=({},{}) imposed={} constrained=({},{}) loc_src={} geo={}x{} content=({},{}) frozen={} chain[{}] buf={}x{} fmt={} a00={} acc={}",
            pwl.id(),
            parent_id,
            format!("({},{})", chosen_origin.0, chosen_origin.1),
            kind,
            parent_kind,
            tree_loc.x,
            tree_loc.y,
            comx,
            comy,
            imposed,
            constrained.x,
            constrained.y,
            source,
            geo.size.w,
            geo.size.h,
            geo.loc.x,
            geo.loc.y,
            self.settled_popups.contains(&pwl),
            chain_trace,
            bufw,
            bufh,
            fmttag,
            a00,
            acc,
        ));
    }

    /// Second-sweep popup cleanup (conditional, unlike the blanket dismiss
    /// at change time): drop only layer popups lying OUTSIDE the current
    /// logical bounds — genuinely dead menus. Freshly opened live menus
    /// survive. Returns the dismiss count.
    pub(crate) fn dismiss_oob_layer_popups(&mut self) -> u32 {
        let (mw, mh) = self.output.current_mode().map(|m| {
            let s = self.output.current_scale().fractional_scale().max(0.1);
            (
                (m.size.w as f64 / s).round() as i32,
                (m.size.h as f64 / s).round() as i32,
            )
        }).unwrap_or((i32::MAX, i32::MAX));
        let mut dead = Vec::new();
        let parents: Vec<(WlSurface, (i32, i32))> = self
            .desktop_layers
            .keys()
            .filter_map(|wl| self.layer_origin_for_wl(wl).map(|o| (wl.clone(), o)))
            .collect();
        for (pwl, (ox, oy)) in parents {
            for (popup, popup_loc) in PopupManager::popups_for_surface(&pwl) {
                let geo = popup.geometry();
                let px = ox + popup_loc.x - geo.loc.x;
                let py = oy + popup_loc.y - geo.loc.y;
                if px >= mw || py >= mh || px + geo.size.w <= 0 || py + geo.size.h <= 0 {
                    dead.push(popup.wl_surface().clone());
                }
            }
        }
        for pwl in &dead {
            self.dismiss_popup(pwl);
        }
        dead.len() as u32
    }

    /// Fire the delayed heal pulse (called from server.pump() when
    /// delayed_probe_at lapses): re-heal desynced layers + sweep dead
    /// menus. Self-perpetuating (bounded): while non-structural stuck
    /// surfaces remain, re-arms +500ms up to MAX_PROBE_ROUNDS so slow
    /// ackers converge without a manual scale toggle. Idempotent:
    /// re-checks staleness at fire time; converged clients get nothing.
    pub(crate) fn fire_delayed_probe(&mut self) {
        const MAX_PROBE_ROUNDS: u32 = 5;
        let round = self.probe_rounds + 1;
        let poked = self.heal_stale_layers();
        let dismissed = self.dismiss_oob_layer_popups();
        let (client_stale, source_torn) = self.classify_stuck_layers();
        // (T2b) Commit-freshness vs resume: a layer whose last commit
        // predates the last resume never sent post-resume pixels — no
        // repaint machinery can fix that; only the client (or a forced
        // poke) can. `*` marks pre-resume layers. Rotation pulses (no
        // resume seen, or already settled) compute awaiting=0 and behave
        // exactly as before.
        let now = std::time::Instant::now();
        let mut ages: Vec<String> = Vec::new();
        let mut awaiting_ack = 0u32;
        for wl in self.desktop_layers.keys() {
            let age_ms: String = match self.last_commit.get(wl) {
                Some(t) => format!("{}ms", now.duration_since(*t).as_millis()),
                None => "never".to_string(),
            };
            let pre = match (self.last_resume_at, self.last_commit.get(wl)) {
                (Some(r), Some(t)) => *t < r,
                (Some(_), None) => true,
                _ => false,
            };
            if pre {
                awaiting_ack += 1;
            }
            // Layer kind label (Top/Bottom/Background/Overlay): tells
            // whether a stale layer is the panel, the static background
            // (never recommits by design — benign), or an OSD — so the
            // next step targets the right client instead of poking blind.
            let kind = match self.layer_kind_of(wl) {
                Some(l) => format!("{:?}", l),
                None => "?".to_string(),
            };
            ages.push(format!(
                "{:?}[{}]={}{}",
                wl.id(),
                kind,
                age_ms,
                if pre { "*" } else { "" }
            ));
        }
        log::info!(
            "ResumeDiag: layer commit ages: {} | awaiting-ack={}",
            ages.join(" "),
            awaiting_ack
        );
        // (T2c) Content sampler (measurement only, zero behavior change):
        // for Top-layer surfaces, count committed-buffer pixels with
        // alpha != 0. Decides empty-client-pixels vs downstream
        // blending/texture defect. Hardened bounds check: post-resume
        // dims/stride may be stale (same stale-data class as the scale
        // issue) — EVERY touched byte must lie inside the mapping, else
        // the result is unreadable(bounds), never a pixel count, so no
        // verdict can rest on corrupt data. All accessed offsets stay
        // below len, hence pointer.add cannot wrap.
        {
            use smithay::wayland::shm::{with_buffer_contents, ShmBufferUserData};
            let mut content: Vec<String> = Vec::new();
            for wl in self.desktop_layers.keys() {
                if self.layer_kind_of(wl) != Some(WlrLayer::Top) {
                    continue;
                }
                let tag = match Self::get_surface_buffer(wl) {
                    None => "no-buffer".to_string(),
                    Some(b)
                        if b
                            .data::<ShmBufferUserData>()
                            .is_none() =>
                    {
                        "dmabuf".to_string()
                    }
                    Some(b) => {
                        let mut out = "unreadable".to_string();
                        let _ = with_buffer_contents(&b, |ptr, len, info| {
                            let w = info.width as usize;
                            let h = info.height as usize;
                            let stride = info.stride as usize;
                            let off = info.offset as usize;
                            let row_bytes = w.checked_mul(4);
                            let last = (h.saturating_sub(1))
                                .checked_mul(stride)
                                .and_then(|lro| off.checked_add(lro))
                                .and_then(|o| {
                                    row_bytes.and_then(|rb| o.checked_add(rb))
                                });
                            let total = w.checked_mul(h);
                            let ok = w > 0
                                && h > 0
                                && stride >= w.saturating_mul(4)
                                && matches!((last, total), (Some(end), Some(_)) if end <= len);
                            if !ok {
                                out = "unreadable(bounds)".to_string();
                            } else if matches!(
                                info.format,
                                smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
                            ) {
                                let mut n = 0usize;
                                // SAFETY: ok==true proves every accessed
                                // offset is < len (a live mapping), so no
                                // pointer.add can wrap or escape.
                                unsafe {
                                    let base = ptr as *const u8;
                                    for y in 0..h {
                                        let row =
                                            base.add(off + y * stride) as *const u32;
                                        for x in 0..w {
                                            if *row.add(x) >> 24 != 0 {
                                                n += 1;
                                            }
                                        }
                                    }
                                }
                                out = format!("{}/{}", n, w * h);
                            } else {
                                out = format!("opaque-fmt({}x{})", w, h);
                            }
                        });
                        out
                    }
                };
                content.push(format!("{:?}={}", wl.id(), tag));
            }
            if content.is_empty() {
                content.push("none".to_string());
            }
            log::info!("ResumeDiag: panel content: {}", content.join(" "));
        }
        if awaiting_ack == 0 {
            // Resume settled (or never happened): the freshness rule
            // sleeps until the next resume; rotation behavior unchanged.
            self.last_resume_at = None;
        }
        log::info!(
            "delayed probe fired r={}: poked {} stale layers, dismissed {} oob popups, still client-stale={} source-torn={}",
            round,
            poked,
            dismissed,
            client_stale.len(),
            source_torn.len(),
        );
        // (T2) Heal-then-paint, atomically: the heal above only changes
        // state, and render_all() inside refresh_layers_on_resume runs
        // BEFORE the client's ack arrives — without a frame here the
        // corrected pixels never reach the screen until a chance
        // pointer.motion. render_all() is synchronous and idempotent:
        // one extra bounded frame per pulse at most. This line is the
        // field proof the frame fired (never infer it from stuck=0).
        self.render_all();
        log::info!(
            "ResumeDiag: probe frame rendered r={} stuck={}",
            round,
            client_stale.len() + source_torn.len()
        );
        if client_stale.is_empty() && source_torn.is_empty() && awaiting_ack == 0 {
            return;
        }
        if round < MAX_PROBE_ROUNDS {
            self.probe_rounds = round;
            self.delayed_probe_at =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
        } else {
            log::warn!(
                "probe wedged after {} rounds: client-stale={:?} source-torn={:?} awaiting-ack={}",
                round,
                client_stale,
                source_torn,
                awaiting_ack,
            );
        }
    }

    /// Classify remaining stuck layers AFTER a heal attempt (evidence, not
    /// assumption):
    /// - source-torn: grant exceeds the live output_rect — impossible from
    ///   one coherent arrange run (arrange caps by source), so the arrange
    ///   INPUTS are torn/churning. Only this class escalates to output
    ///   atomicity work.
    /// - client-stale: grant coherent but committed lags it (and not a
    ///   structural physical buffer) — the client is slow/deaf; more
    ///   pulses (re-armed by the caller) are the cure.
    /// Returns (client_stale_ids, source_torn_ids) as short "id:WxH" tags.
    pub(crate) fn classify_stuck_layers(&self) -> (Vec<String>, Vec<String>) {
        let scale = self.output.current_scale().fractional_scale().max(0.1);
        // Live output_rect, same formula arrange() uses (:256-268).
        let (rw, rh) = self.output.current_mode().map(|m| {
            let logical = m.size.to_f64().to_logical(scale).to_i32_round();
            let t = self.output.current_transform().transform_size(logical);
            (t.w, t.h)
        }).unwrap_or((i32::MAX, i32::MAX));
        let (mw, mh) = self
            .output
            .current_mode()
            .map(|m| (m.size.w, m.size.h))
            .unwrap_or((0, 0));
        let (uw, uh) = self.usable_screen_size();
        let wls: Vec<WlSurface> = self.desktop_layers.keys().cloned().collect();
        let mut client_stale = Vec::new();
        let mut source_torn = Vec::new();
        for wl in &wls {
            if !wl.is_alive() {
                continue;
            }
            let Some(layer) = self
                .layer_shell_state
                .layer_surfaces()
                .find(|l| l.wl_surface() == wl)
            else {
                continue;
            };
            let grant = layer.with_pending_state(|s| s.size);
            let committed = layer.with_committed_state(|s| {
                s.and_then(|st| st.size).map(|z| (z.w, z.h))
            });
            let (Some(g), Some((cw, ch))) = (grant, committed) else {
                continue;
            };
            if g.w <= 0 || g.h <= 0 || cw <= 0 || ch <= 0 {
                continue;
            }
            if g.w > rw || g.h > rh {
                source_torn.push(format!("{:?}:{}x{}", wl.id(), g.w, g.h));
            } else if (cw != g.w || ch != g.h)
                && !((cw == mw || ch == mh) && (cw > uw || ch > uh))
            {
                client_stale.push(format!("{:?}:{}x{}", wl.id(), cw, ch));
            }
        }
        (client_stale, source_torn)
    }

    /// Non-exclusive zone from LayerMap: the single source of truth for
    /// usable area. Replaces the old reserved_top/bottom integers.
    pub(crate) fn layer_zone(&self) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
        layer_map_for_output(&self.output).non_exclusive_zone()
    }

    pub(crate) fn reserved_top(&self) -> i32 {
        self.layer_zone().loc.y.max(0)
    }

    pub(crate) fn reserved_bottom(&self) -> i32 {
        // Logical units throughout: the mode stores physical pixels while
        // the zone is logical, so divide first. Mixing them fabricated a
        // huge bottom inset at scale != 1.0 (invisible at 1.0, detonating
        // on the way back down).
        let scale = self
            .output
            .current_scale()
            .fractional_scale()
            .max(0.1);
        let logical_h = self
            .output
            .current_mode()
            .map(|m| (m.size.h as f64 / scale).round() as i32)
            .unwrap_or(0);
        let zone = self.layer_zone();
        (logical_h - (zone.loc.y + zone.size.h)).max(0)
    }

    /// Geometry (x, y, w, h) of a layer surface via LayerMap.
    pub(crate) fn layer_geometry_for_wl(&self, wl: &WlSurface) -> Option<(i32, i32, i32, i32)> {
        let handle = self.desktop_layers.get(wl)?;
        let geo = layer_map_for_output(&self.output).layer_geometry(handle)?;
        Some((geo.loc.x, geo.loc.y, geo.size.w, geo.size.h))
    }

    pub(crate) fn layer_origin_for_wl(&self, wl: &WlSurface) -> Option<(i32, i32)> {
        // Clamped origin: pointer surface-local coords must match the
        // VISIBLE (clamped) quad, not the stale arranged rect. A trimmed
        // layer reports its pushed origin; a fully-skipped one reports
        // None (invisible == untouchable, same as render).
        let (qx, qy, _, _) = self.clamped_layer_rect_for_wl(wl)?;
        Some((qx, qy))
    }

    /// Single source of truth for unmanaged-surface position, read-only.
    /// Priority chain: LayerMap geometry → real X11 client geometry
    /// (w>1&&h>1 AND nonzero position — (0,0) on a floating menu is never
    /// legitimate, only an initial value) → latched pointer anchor
    /// (incomplete geometries, set once at new/map) → legacy fallback slot.
    /// Render, hit-test AND focus origin must all use this.
    pub(crate) fn unmanaged_origin(&self, wl: &WlSurface) -> (i32, i32) {
        if let Some(origin) = self.layer_origin_for_wl(wl) {
            return origin;
        }
        if let Some(wid) = self
            .x11_window_to_surface
            .iter()
            .find_map(|(id, w)| (w == wl).then_some(*id))
        {
            if let Some(geo) = self.x11_unmanaged_geo.get(&wid) {
                if geo.size.w > 1 && geo.size.h > 1 && (geo.loc.x != 0 || geo.loc.y != 0) {
                    // Honor client position, clamped into the usable area so a
                    // rogue request can't strand the menu off-screen.
                    let (uw, uh) = self.usable_screen_size();
                    let top = self.reserved_top();
                    let x = geo.loc.x.clamp(0, (uw - 1).max(0));
                    let y = geo.loc.y.clamp(top, (top + uh - 1).max(top));
                    return (x, y);
                }
            }
            if let Some(&(ax, ay)) = self.x11_unmanaged_anchor.get(&wid) {
                log::debug!("UnmanagedPos: path=latch-anchor wid={} pos=({},{})", wid, ax, ay);
                return (ax, ay);
            }
        }
        log::debug!("UnmanagedPos: path=fallback wl={:?}", wl.id());
        (0, self.reserved_top())
    }

    /// Single source for window popup frames (placement + hit + render):
    /// returns the raw element_location (already the content corner) plus
    /// (0,0). Popup anchors are relative to window content, and loc itself
    /// IS the content corner — adding g double-counts (+G measured live).
    /// Window buffer itself stays at draw (loc-g, Endpoint-S) via its own
    /// direct math and never uses this helper. Scope: via=window only;
    /// layer and popup-chain paths never call this.
    pub(crate) fn window_frame_geom(&self, wl: &WlSurface) -> Option<((i32, i32), (i32, i32))> {
        let w = self.wl_to_window.get(wl)?;
        let loc = self.space.element_location(&WindowElement(w.clone()))?;
        let g = w.geometry().loc;
        // DIAG-ONLY (frameless gate): loc, g, draw, returned origin.
        // origin == loc now (no +g); draw stays loc-g for the window buffer.
        Self::stg_emit(
            format!("wforigin:{:?}", wl.id()),
            format!(
                "id={:?} loc=({},{}) g=({},{}) draw=({},{}) origin=({},{})",
                wl.id(),
                loc.x,
                loc.y,
                g.x,
                g.y,
                loc.x - g.x,
                loc.y - g.y,
                loc.x,
                loc.y
            ),
            format!(
                "PopupDiag: STG=wforigin frame={} id={:?} loc=({},{}) g=({},{}) draw=({},{}) origin=({},{})",
                Self::stg_frame(),
                wl.id(),
                loc.x,
                loc.y,
                g.x,
                g.y,
                loc.x - g.x,
                loc.y - g.y,
                loc.x,
                loc.y
            ),
        );
        Some(((loc.x, loc.y), (0, 0)))
    }

    /// Push the current output scale to one surface: integer
    /// preferred_buffer_scale/transform (niri `send_scale_transform` pattern)
    /// plus fractional preferred scale. Called on surface creation and
    /// fanned out to all surfaces when the output scale changes.
    pub(crate) fn push_preferred_scale_to_surface(&self, wl: &WlSurface) {
        use smithay::wayland::compositor::{send_surface_state, with_states};
        use smithay::wayland::fractional_scale::{
            with_fractional_scale, FractionalScaleStateUserData,
        };
        let scale = self.output.current_scale().fractional_scale();
        let transform = self.output.current_transform();
        let int_scale = scale.ceil() as i32;
        with_states(wl, |states| {
            // Fractional clients get their scale via preferred_scale below;
            // sending ceil() as buffer_scale too would make them allocate
            // 2x buffers at e.g. 1.25 (memory + blur). Legacy clients without
            // the object still need the integer signal. Transform always sent.
            // NOTE: with_fractional_scale inserts on call, so it must only
            // run when the bind-time handler already created the data —
            // otherwise every surface would look "fractional" on re-push.
            let has_fractional = states
                .data_map
                .get::<FractionalScaleStateUserData>()
                .is_some();
            send_surface_state(
                wl,
                states,
                if has_fractional { 1 } else { int_scale },
                transform,
            );
            if has_fractional {
                with_fractional_scale(states, |fs| {
                    fs.set_preferred_scale(scale);
                });
            }
        });
    }

    /// Fan out the current output scale to every known surface: toplevels,
    /// unmanaged (drag icons, IME popups), layer surfaces, all XDG
    /// popups in their trees, AND every subsurface in those trees (niri
    /// `with_surfaces` pattern). Subsurfaces previously kept a stale
    /// preferred scale (shadows, menus, CSD decorations), which showed as
    /// wrong-size artifacts after output scale changes.
    pub(crate) fn push_preferred_scale_all(&self) {
        use smithay::desktop::PopupManager;
        use smithay::wayland::compositor::{TraversalAction, with_surface_tree_downward};
        use std::collections::HashSet;
        let mut seen: HashSet<WlSurface> = HashSet::new();
        let mut all: Vec<WlSurface> = Vec::new();
        let push = |wl: WlSurface, seen: &mut HashSet<WlSurface>, all: &mut Vec<WlSurface>| {
            if seen.insert(wl.clone()) {
                all.push(wl);
            }
        };
        for wl in self.wl_to_window.keys() {
            push(wl.clone(), &mut seen, &mut all);
        }
        for wl in &self.unmanaged_surfaces {
            push(wl.clone(), &mut seen, &mut all);
        }
        for wl in self.desktop_layers.keys() {
            push(wl.clone(), &mut seen, &mut all);
        }
        // XDG popups (nested included — popups_for_surface walks the tree).
        let parents: Vec<WlSurface> = all.clone();
        for pwl in parents {
            for (popup, _) in PopupManager::popups_for_surface(&pwl) {
                push(popup.wl_surface().clone(), &mut seen, &mut all);
            }
        }
        // Subsurface trees of every collected root (popups live in their
        // own trees and are already covered above; dedup via `seen`).
        let roots: Vec<WlSurface> = all.clone();
        for root in &roots {
            with_surface_tree_downward(
                root,
                (),
                |_, _, _| TraversalAction::DoChildren(()),
                |wl, _, _| {
                    push(wl.clone(), &mut seen, &mut all);
                },
                |_, _, _| true,
            );
        }
        for wl in all {
            if wl.is_alive() {
                self.push_preferred_scale_to_surface(&wl);
            }
        }
        log::debug!(
            "SmithayRuntime: pushed preferred scale {} to {} surfaces",
            self.output.current_scale().fractional_scale(),
            seen.len(),
        );
    }

    /// Drop bookkeeping for dead layer surfaces + unmap them from LayerMap.
    pub(crate) fn prune_desktop_layers(&mut self) {
        let live: std::collections::HashSet<WlSurface> = self
            .layer_shell_state
            .layer_surfaces()
            .map(|l| l.wl_surface().clone())
            .collect();
        let dead: Vec<WlSurface> = self
            .desktop_layers
            .keys()
            .filter(|s| !live.contains(*s) || !s.is_alive())
            .cloned()
            .collect();
        for wl in dead {
            self.evict_texture(&wl);
            if let Some(handle) = self.desktop_layers.remove(&wl) {
                layer_map_for_output(&self.output).unmap_layer(&handle);
            }
        }
        self.desktop_layers.retain(|s, _| s.is_alive());
    }

    /// Resume refresh: re-arrange the LayerMap, re-push scale, and
    /// re-configure every layer surface. Suspend keeps Wayland state but a
    /// panel may have unmapped/died; without this the exclusive zone stays
    /// empty and the panel has no geometry until it recommits (e.g. only
    /// reappears on mouse hover).
    pub(crate) fn refresh_layers_on_resume(&mut self) {
        layer_map_for_output(&self.output).arrange();
        self.prune_desktop_layers();
        let layers: Vec<WlSurface> = self.desktop_layers.keys().cloned().collect();
        let mut configured = 0u32;
        for wl in &layers {
            self.push_preferred_scale_to_surface(wl);
            if let Some(handle) = self.desktop_layers.get(wl) {
                handle.layer_surface().send_configure();
                configured += 1;
            }
        }
        // (T2) Measurement: proves the configure reached the layers
        // (vs. the refresh never running). info-level: field captures
        // run at WinlandNative:I and must show the full resume chain.
        log::info!("ResumeDiag: resume layers={} configured={}", layers.len(), configured);
        // (T2d) Heal the ALREADY-stuck state: keys marked SENT for
        // frames dropped at the composite gate can never self-heal —
        // rebind-miss + empty pixels skips forever (the flush gate above
        // only prevents FUTURE desyncs). Forgetting keys here forces
        // full re-uploads with fresh keys on the next valid frame; the
        // queued EvictTexture items delete the dead GL textures first
        // (they ride at the frame head, ahead of the uploads).
        // Layers only — the proven victims; windows recover via their
        // own commits (follow-up if their symptoms persist).
        for wl in &layers {
            self.evict_texture(wl);
        }
        self.render_all();
    }
}

#[cfg(feature = "smithay_android")]
impl ExtWorkspaceHandler for AndroidSeatRuntime {
    fn ext_workspace_state(&mut self) -> &mut ExtWorkspaceManagerState {
        // Unreachable: ext_workspace_manager_v1 is deliberately not
        // advertised (see init comment — dummy fallback), so smithay never
        // dispatches these interfaces and never calls this.
        self.ext_workspace_state
            .as_mut()
            .expect("ext-workspace disabled for dummy fallback")
    }
}

impl AndroidSeatRuntime {
    /// Central grab query (labwc input_mode != PASSTHROUGH pattern).
    /// Covers legacy grabs + popup grab + the new InteractiveMode mirror.
    pub(crate) fn has_active_grab(&self) -> bool {
        self.popup_grab_active
            || self.touch_move_grab.is_some()
            || self.pointer_move_grab.is_some()
            || self.interactive_mode != InteractiveMode::Passthrough
    }

    /// Mirror legacy grabs into the central InteractiveMode (additive sync).
    /// Resize wins over move; GrabSource preserved separately.
    pub(crate) fn sync_interactive_from_grabs(&mut self) {
        let grab = self.touch_move_grab.as_ref().or(self.pointer_move_grab.as_ref());
        let source = if self.touch_move_grab.is_some() {
            self.grab_source.or(Some(GrabSource::Touch(-1)))
        } else if self.pointer_move_grab.is_some() {
            Some(GrabSource::Pointer)
        } else {
            None
        };
        if let Some(g) = grab {
            let is_resize = g.left || g.right || g.top_edge || g.bottom;
            self.interactive_mode = if is_resize {
                InteractiveMode::Resize
            } else {
                InteractiveMode::Move
            };
            if self.grab_source.is_none() {
                self.grab_source = source;
            }
        } else if !self.popup_grab_active {
            self.interactive_mode = InteractiveMode::Passthrough;
            self.grab_source = None;
        }
    }

    /// Take a guest-requested backend viewport size, if one is pending.
    /// Guest output paths run inside server.pump() and cannot borrow the
    /// compositor loop's backend_state directly.
    pub(crate) fn take_pending_backend_surface_size(&mut self) -> Option<(i32, i32)> {
        self.pending_backend_surface_size.take()
    }

    /// Returns (width, height, changed). `changed=false` means the request
    /// matched the live mode+scale and nothing was emitted (no broadcast,
    /// no configure) — callers that already promised the client a reply
    /// (e.g. wlr-output-management Apply → succeeded()) must still advance
    /// the protocol (fresh done) or done-waiting dialogs stall (WLR-15).
    pub fn update_output_mode(&mut self, width: i32, height: i32, scale_override: Option<f64>) -> (i32, i32, bool) {
        // Single source of truth: update caches inside this function.
        // The render loop (compositor.rs) is a READER only — it never writes.
        // Zero-guard: a 0x0 mode would SIGFPE clients (dialog gcd paths).
        // Keep the current mode instead of advertising poison.
        if width <= 0 || height <= 0 {
            log::warn!(
                "SmithayRuntime: rejecting non-positive output mode {}x{}",
                width, height
            );
            let cur = self.output.current_mode().map(|m| (m.size.w, m.size.h)).unwrap_or((1080, 1920));
            return (cur.0, cur.1, false);
        }
        self.physical_size = crate::android::command_channel::get_physical_size();
        self.screen_size = (width, height);
        // Scale guard (companion to the mode guard above): a zero/negative
        // scale divides geometry in clients. Fall back to live scale.
        let scale = match scale_override {
            Some(s) if s.is_finite() && s > 0.0 => s,
            Some(bad) => {
                log::warn!(
                    "SmithayRuntime: rejecting non-positive scale {}, keeping current",
                    bad
                );
                self.output.current_scale().fractional_scale()
            }
            None => compute_dpi_scale(),
        };
        // WLR-18 (catacomb parity): quantize to 1/120 steps BEFORE the
        // no-op guard so slider jitter (1.4999999) is absorbed instead of
        // creating a preferred_scale that differs from what clients see.
        let scale = (scale * 120.0).round() / 120.0;
        // No-op guard: an Apply/echo that changes neither pixels nor scale
        // must not fire the configure storm below (two broadcasts, two
        // render_all, re-configure of every window/layer/popup). Scale-only
        // XRandR echoes at scale 1.0 land here.
        let prev_scale = self.output.current_scale().fractional_scale();
        let scale_changed = (scale - prev_scale).abs() > f64::EPSILON;
        // (R1) Snapshot pre-change logical size for the fill-intent carry
        // below (must precede change_current_state). Logical space: the
        // cached layer request arrange() reads is logical.
        let old_ll = {
            let s = prev_scale.max(0.1);
            self.output.current_mode().map(|m| {
                (
                    (m.size.w as f64 / s).round() as i32,
                    (m.size.h as f64 / s).round() as i32,
                )
            })
        };
        if self.output.current_mode().map(|m| (m.size.w, m.size.h)) == Some((width, height))
            && !scale_changed
        {
            log::info!(
                "update_output_mode: no-op ({}x{} @ {} unchanged), skipping",
                width, height, scale
            );
            // Re-arrange even on no-op: arranged layer rects otherwise
            // freeze at the last changed update forever (clients don't
            // force re-arrange by committing). Self-limiting: vendored
            // arrange only sends change-gated configures, so healthy
            // echoes stay silent and only stale rects get poked.
            if layer_map_for_output(&self.output).arrange() {
                log::info!("update_output_mode: no-op re-arrange repaired stale layer rects");
            }
            // Desync repair (no-op path only): a no-op Apply re-sends
            // nothing, so clients stuck on stale buffers (they missed the
            // earlier configure storm) can never catch up — re-Apply with
            // the same value looks dead while a different value heals as
            // a side effect. Poke ONLY surfaces whose acked size/bounds
            // lag the current target (healthy ones untouched: no storm).
            // Never pokes never-handshaked surfaces (G4): no committed
            // state means no baseline to compare against.
            let (uw, uh) = self.usable_screen_size();
            let target = Size::from((uw, uh));
            let mut poked = 0u32;
            for (_wl, window) in &self.wl_to_window {
                let Some(toplevel) = window.toplevel() else {
                    continue;
                };
                if !toplevel.with_committed_state(|s| s.is_some()) {
                    continue;
                }
                let stale = toplevel.with_cached_state(|s| match s.last_acked.as_ref() {
                    Some(c) => {
                        let maxed = c.state.states.contains(xdg_toplevel::State::Maximized)
                            || c.state.states.contains(xdg_toplevel::State::Fullscreen);
                        if maxed {
                            c.state.size != Some(target)
                        } else {
                            c.state.bounds != Some(target)
                        }
                    }
                    // Committed but never acked (non-acking clients DO
                    // redraw on configure in the field): one poke heals,
                    // ignored otherwise. Bounded: once per no-op Apply.
                    None => true,
                });
                if stale {
                    toplevel.send_configure();
                    poked += 1;
                }
            }
            if poked > 0 {
                // Re-push scale only when something was actually poked:
                // healthy no-ops stay fully silent (jitter absorption kept).
                self.push_preferred_scale_all();
                log::info!(
                    "update_output_mode: no-op repair poked {} stale surfaces",
                    poked
                );
            }
            // B: layers get the same desync repair as xdg toplevels above
            // (shared helper: also fired by the delayed heal pulse).
            let layer_poked = self.heal_stale_layers();
            if layer_poked > 0 {
                log::info!(
                    "update_output_mode: no-op repair poked {} stale layers",
                    layer_poked
                );
            }
            return (width, height, false);
        }
        log::info!(
            "SmithayRuntime: updating output mode to {}x{} scale={} (override={:?}) physical={:?}",
            width,
            height,
            scale,
            scale_override,
            self.physical_size
        );

        // Update caches immediately — the single source of truth.
        crate::android::command_channel::set_surface_size(width, height);
        crate::android::command_channel::set_logical_size(width, height);
        // Publish the scale cross-thread: the GL compositor thread owns its
        // own current_scale copy and only re-reads the channel (see
        // flush_deferred_composite). Without this, a scale applied via
        // wlr-output-management never reaches the renderer and the desktop
        // shrinks to physical/scale top-left.
        crate::android::command_channel::set_scale(scale as f32);

        // labwc parity: pass Some() only for what ACTUALLY changed.
        // wlroots gates every event behind committed flags (mode_updated /
        // geometry_updated / scale_updated); smithay instead emits whenever
        // the Option is Some, even for identical values. Unconditional
        // Some(mode)+Some(Normal) re-sends mode+geometry on every update and
        // shocks fragile clients (xfce4-panel SIGSEGV).
        let mode_changed =
            self.output.current_mode().map(|m| (m.size.w, m.size.h)) != Some((width, height));
        let mode = OutputMode {
            size: (width, height).into(),
            refresh: 60000,
        };
        // P2-5: the advertised protocol object is a single mode, so never
        // grow the smithay mode list unboundedly — reuse the existing entry.
        if !self.output.modes().iter().any(|m| m.size == mode.size && m.refresh == mode.refresh) {
            self.output.add_mode(mode);
        }
        self.output.change_current_state(
            mode_changed.then_some(mode),
            // Transform is unconditionally Normal here; resending geometry
            // carries no new information (physical mm never changes).
            None,
            // Re-assert the scale on a dimension swap even when numerically
            // unchanged: smithay emits whenever the Option is Some, and the
            // mode+scale+done triple maximizes GDK/monitor invalidation for
            // stale scale→rotate clients (xfdesktop/panel). Once per swap.
            // Custom (not Fractional): integer-only clients must keep seeing
            // advertised 1, never ceil(scale) — see the boot call above.
            (mode_changed || scale_changed).then_some(Scale::Custom {
                advertised_integer: 1,
                fractional: scale,
            }),
            // Re-send location on dimension swap or scale change: the
            // geometry event forces GDK monitors-changed so panel
            // screen_layout_changed recomputes area/length-max from the
            // new logical size (stale area = shrink + hover flicker).
            // Payload identical (still 0,0) — invalidation only, once.
            (mode_changed || scale_changed).then_some(self.output.current_location()),
        );
        // Propagate the new scale to XWayland's client_scale so X11Wm
        // converts X11 coordinates correctly (not locked at 1.0).
        if let Some(ref xc) = self.xwayland_client {
            let cs = xc.get_data::<WaylandClientState>()
                .map(|s| &s.compositor_state)
                .or_else(|| xc.get_data::<XWaylandClientData>()
                    .map(|d| &d.compositor_state));
            if let Some(c) = cs {
                c.set_client_scale(scale);
                log::info!("XWayland: client_scale set to {}", scale);
            }
        }
        self.output.set_preferred(mode);
        self.space.map_output(&self.output, (0, 0));
        // (R1) Carry fill-intent requests across output changes: a cached
        // client request exactly equal to the OLD logical output size is
        // a "fill the output" intent, and the client (xfdesktop) never
        // re-requests — so vendor arrange computes min(stale_req,
        // fresh_src) per axis ((1080,2296)x(2296,1080) = (1080,1080) torn
        // grant, latched forever by change-gating; the client acks but
        // never redraws). Carry it forward to the NEW logical size so
        // arrange yields the full source. Clients that re-request (alive
        // panels) never match the old size and are untouched. Bounded:
        // real dimension/scale changes only (old != new).
        {
            let s = scale.max(0.1);
            let new_ll = (
                (width as f64 / s).round() as i32,
                (height as f64 / s).round() as i32,
            );
            if old_ll.map(|o| o != new_ll).unwrap_or(false) {
                use smithay::wayland::shell::wlr_layer::LayerSurfaceCachedState;
                for layer in self.layer_shell_state.layer_surfaces() {
                    let wl = layer.wl_surface().clone();
                    if !wl.is_alive() {
                        continue;
                    }
                    let stale = layer.with_cached_state(|st| {
                        (st.size.w, st.size.h) == old_ll.unwrap()
                    });
                    if stale {
                        // Write BOTH slots: cached (what arrange reads NOW)
                        // and pending (what the next client commit copies
                        // into cached — Cacheable::commit copies, never
                        // takes — so a cached-only write would self-revert
                        // on the client's first post-rotation commit). A
                        // genuine later client set_size overwrites pending
                        // naturally and flows through on its commit.
                        smithay::wayland::compositor::with_states(&wl, |states| {
                            let mut guard = states
                                .cached_state
                                .get::<LayerSurfaceCachedState>();
                            let carried =
                                smithay::utils::Size::from((new_ll.0, new_ll.1));
                            guard.current().size = carried;
                            guard.pending().size = carried;
                        });
                        log::info!(
                            "SmithayRuntime: carried fill-intent layer {:?} request {:?} -> {:?}",
                            wl.id(),
                            old_ll.unwrap(),
                            new_ll,
                        );
                    }
                }
            }
        }
        // Keep LayerMap zone in sync with the new mode; otherwise
        // non_exclusive_zone() stays stale after resize/rotate.
        layer_map_for_output(&self.output).arrange();
        // Fan the (possibly new) scale out to every surface so fractional
        // clients re-render instead of sticking to the old preferred scale.
        self.push_preferred_scale_all();

        // No explicit layer fan-out here: LayerMap arrange() above already
        // auto-configures every layer whose size actually changed
        // (send_pending_configure, change-gated). An extra unconditional
        // send_configure loop double-shocked fragile clients (xfce4-panel)
        // on every scale toggle — labwc sends one configure per layer.
        //
        // NARROW EXCEPTION (evidence-driven): on a true DIMENSION swap
        // (mode w/h changed) or a SCALE change, frozen/stale layer clients
        // would sit on old buffers forever — arrange() only fires on
        // commits, and a stale client (panel alloc/area pinned to the old
        // scale) never commits the right size. Observed: panel shrinks on
        // 1.0->1.25 and hover-triggers an anchor dance (stale area) that
        // flickers until pointer motion stops. So exactly once per
        // dimension swap OR scale change, poke every alive layer with one
        // configure (arrange() above already loaded the fresh pending
        // size). A live client acks+recommits and heals; a dead one
        // ignores it. Ack-gated downstream — no retry, no storm.
        if mode_changed || scale_changed {
            for layer in self.layer_shell_state.layer_surfaces() {
                if layer.wl_surface().is_alive() {
                    layer.send_configure();
                }
            }
            log::info!(
                "update_output_mode: one-shot layer re-configure after dimension/scale change"
            );
            // A: stale layer popups die with their era. A menu positioned
            // from a dead era's parent origin renders at garbage coords
            // (mid-screen menus, "fallen" panel items under the bar) and
            // hit-tests there too. Menus are transient by design: drop
            // every layer popup here; the client reopens on demand with
            // fresh coordinates. Dismiss resolves the subtree from its
            // root, so one pass suffices.
            let dead_menus: Vec<WlSurface> = self
                .desktop_layers
                .keys()
                .flat_map(|wl| {
                    PopupManager::popups_for_surface(wl)
                        .map(|(popup, _)| popup.wl_surface().clone())
                })
                .collect();
            for pwl in &dead_menus {
                self.dismiss_popup(pwl);
            }
            if !dead_menus.is_empty() {
                log::info!(
                    "update_output_mode: dismissed {} stale layer popups after dimension/scale change",
                    dead_menus.len()
                );
            }
            // Arm the delayed heal pulse (one-shot, overwrite-debounced):
            // rotation at constant scale delivers the instant configure
            // while GTK is still mid-rotation and latches it — the +500ms
            // re-heal lands after the storm settles. Fired from
            // server.pump(); a newer change simply re-arms (no stacking).
            self.delayed_probe_at =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
            self.probe_rounds = 0;
            log::info!("delayed probe armed (500ms)");
        }

        // Reconfigure all windows to the new output size. Wayland
        // toplevels are configured with the LOGICAL usable size (zone-based,
        // already divided by the output scale) — never raw physical pixels.
        let window_count = self.wl_to_window.len();
        let reserved_top = self.reserved_top();
        let _reserved_bottom = self.reserved_bottom();
        let (uw, uh) = self.usable_screen_size();
        for (_wl_surface, window) in &self.wl_to_window {
            if let Some(toplevel) = window.toplevel() {
                let (req_max, req_full) = toplevel.with_pending_state(|state| {
                    (
                        state.states.contains(xdg_toplevel::State::Maximized),
                        state.states.contains(xdg_toplevel::State::Fullscreen),
                    )
                });
                // Configure-only-what-changed (labwc parity): re-sending an
                // identical size/bounds forces a pointless client re-commit
                // storm across every window on every output update.
                let target = Size::from((uw, uh));
                let needs_configure = toplevel.with_pending_state(|state| {
                    if req_max || req_full {
                        state.size != Some(target)
                    } else {
                        state.bounds != Some(target)
                    }
                });
                // On a dimension swap, force one configure for maximized/
                // fullscreen windows even when already at target: stale
                // scale→rotate clients may hold old-orientation buffers at
                // coincidentally equal numbers. Floating stays move-only.
                // Single poke, no retry (no storm).
                let force = mode_changed && (req_max || req_full);
                if !needs_configure && !force {
                    log::debug!("update_output_mode: xdg_toplevel already at target, skipping");
                    continue;
                }
                if req_max || req_full {
                    toplevel.with_pending_state(|state| {
                        state.states.set(xdg_toplevel::State::Activated);
                        if req_full {
                            state.states.set(xdg_toplevel::State::Fullscreen);
                        }
                        if req_max {
                            state.states.set(xdg_toplevel::State::Maximized);
                        }
                        state.size = Some(target);
                        state.bounds = Some(target);
                    });
                    toplevel.send_configure();
                    log::info!("update_output_mode: resized maximized/fullscreen xdg_toplevel ({}x{})", uw, uh);
                } else {
                    // labwc parity (floating views in view_adjust_for_layout_change):
                    // move-only, NEVER configure. A normal window keeps its
                    // explicit size; if it falls outside the new usable area
                    // it is relocated inside, with no configure sent.
                    let elem = WindowElement(window.clone());
                    if let Some(loc) = self.space.element_location(&elem) {
                        let size = window.bbox().size;
                        let max_x = (uw - size.w).max(0);
                        let max_y = (reserved_top + uh - size.h).max(reserved_top);
                        let nx = loc.x.clamp(0, max_x);
                        let ny = loc.y.clamp(reserved_top, max_y);
                        if nx != loc.x || ny != loc.y {
                            self.space.relocate_element(&elem, (nx, ny));
                            log::info!(
                                "update_output_mode: evacuated xdg_toplevel to {},{}",
                                nx, ny
                            );
                        } else {
                            log::debug!("update_output_mode: xdg_toplevel inside usable area, skipping");
                        }
                    }
                }
            } else if let Some(x11) = window.x11_surface() {
                // Skip Dock/Panel windows: they own their geometry and
                // expanding them to the full output size crashes
                // xfce4-panel (SIGSEGV from disposing its children).
                use smithay::xwayland::xwm::WmWindowType;
                if x11.window_type() == Some(WmWindowType::Dock) {
                    log::info!("update_output_mode: skipping Dock X11 surface (preserves own geometry)");
                    continue;
                }
                if x11.is_maximized() || x11.is_fullscreen() {
                    // Same logical usable rect as Wayland maximized windows
                    // (uw, uh): x11.configure takes logical units converted
                    // via client_scale. The old physical (width, height)
                    // overshot by exactly the scale factor at != 1.0.
                    let rect = smithay::utils::Rectangle::new(
                        (0, reserved_top).into(),
                        (uw, uh).into(),
                    );
                    let _ = x11.configure(rect);
                    log::info!("update_output_mode: resized maximized/fullscreen X11 surface ({}x{})", rect.size.w, rect.size.h);
                } else {
                    // labwc parity (floating X views): keep size, move only
                    // when outside the new usable area — and a move DOES send
                    // ConfigureNotify (X11 has no position without it).
                    // Otherwise skip identical re-sends via last-sent record.
                    let current = x11.geometry();
                    let wid = x11.window_id();
                    if current.size.w > 0 && current.size.h > 0 {
                        let max_x = (uw - current.size.w).max(0);
                        let max_y = (reserved_top + uh - current.size.h).max(reserved_top);
                        let moved = smithay::utils::Rectangle::new(
                            (current.loc.x.clamp(0, max_x), current.loc.y.clamp(reserved_top, max_y)).into(),
                            current.size,
                        );
                        if self.x11_last_configure.get(&wid).copied() != Some(moved) {
                            let _ = x11.configure(moved);
                            self.x11_last_configure.insert(wid, moved);
                            if moved.loc != current.loc {
                                let elem = WindowElement(window.clone());
                                self.space.relocate_element(&elem, (moved.loc.x, moved.loc.y));
                            }
                            log::info!(
                                "update_output_mode: X11 surface geometry ({}x{}+{}+{})",
                                moved.size.w,
                                moved.size.h,
                                moved.loc.x,
                                moved.loc.y
                            );
                        } else {
                            log::debug!("update_output_mode: X11 surface geometry unchanged, skipping");
                        }
                    } else {
                        let _ = x11.configure(Option::<smithay::utils::Rectangle<i32, smithay::utils::Logical>>::None);
                        log::info!("update_output_mode: preserved X11 surface (zero geometry, synthetic configure)");
                    }
                }
            }
        }

        // Re-configure live XDG popups when the scale changed or on a
        // dimension swap: parent-relative geometry survives pixel-size
        // changes, but a swap re-anchors parents, so popups need one poke.
        // Non-reactive popups reject this with Err — ignored deliberately.
        if scale_changed || mode_changed {
            {
                use smithay::desktop::PopupManager;
                use smithay::wayland::shell::xdg::PopupSurface;
                let mut parents: Vec<WlSurface> =
                    self.wl_to_window.keys().cloned().collect();
                parents.extend(self.desktop_layers.keys().cloned());
                let mut popups: Vec<PopupSurface> = Vec::new();
                for pwl in &parents {
                    for (popup, _) in PopupManager::popups_for_surface(pwl) {
                        if let smithay::desktop::PopupKind::Xdg(xdg) = popup {
                            popups.push(xdg);
                        }
                    }
                }
                for popup in popups {
                    let _ = popup.send_configure();
                }
                log::info!("update_output_mode: re-configured popups after scale/dimension change");
            }
        }

        let pp = self.output.physical_properties();
        log::info!(
            "SmithayRuntime: after output update windows={} make={:?} model={:?} phys=({},{}) cur_mode={:?}",
            window_count,
            pp.make,
            pp.model,
            pp.size.w,
            pp.size.h,
            self.output.current_mode()
        );
        // Notify wlr-output-management clients of the new head state, but
        // only when something actually changed (labwc/wlroots diff heads and
        // emit done solely on change; unconditional broadcasts make settings
        // daemons re-read and re-apply in a loop).
        if mode_changed || scale_changed {
            crate::android::backend::wayland::output_management::OutputManagementState::broadcast_output_state(self);
        }
        // Clamp a stale pointer location into the new logical bounds.
        // Shrinking the logical space (rotation portrait->landscape or
        // scale-up) can strand current_location off-screen; relative paths
        // clamp on next motion but absolute paths never do, leaving an
        // invisible/stuck cursor until the next tap.
        {
            let scale = self
                .output
                .current_scale()
                .fractional_scale()
                .max(0.1);
            if let Some(mode) = self.output.current_mode() {
                let max_x = (mode.size.w as f64 / scale).max(0.0);
                let max_y = (mode.size.h as f64 / scale).max(0.0);
                let loc = self.pointer.current_location();
                let nx = loc.x.clamp(0.0, max_x);
                let ny = loc.y.clamp(0.0, max_y);
                if nx != loc.x || ny != loc.y {
                    self.pointer.set_location((nx, ny).into());
                    log::info!(
                        "SmithayRuntime: pointer clamped into new bounds ({:.0},{:.0})",
                        nx, ny
                    );
                }
            }
        }
        self.render_all();
        // Kick one immediate present on the next spin: the idle gate
        // (commits/commands/heartbeat) would otherwise sit on the old
        // buffer until a client recommits or the 500ms heartbeat, and
        // guest-Apply changes set no command counter at all. Single bump,
        // no loop (the counter only re-fires on genuinely new commits).
        engine_timing::note_commit();
        // ROTATE measurement (A-vs-B discriminator): physical request,
        // logical result, live scale, post-arrange layer zone, and every
        // arranged layer rect — one instant at convergence. Compare
        // zone/logical against physical/scale across a rotation at 1.25:
        // a unit mixup shows as zone != physical/scale exactly.
        {
            let lzone = self.layer_zone();
            let lw = width as f64 / scale.max(0.1);
            let lh = height as f64 / scale.max(0.1);
            let mut rlayers = String::new();
            let mut stuck = 0u32;
            for wl in self.desktop_layers.keys() {
                // Arranged rect (LayerMap output) vs committed/acked size
                // (what the client last confirmed): equal+correct = healthy;
                // arranged==committed==stale = client never got/processed a
                // reconfigure; arranged!=committed = client slow/stalled;
                // both mismatching zone/mode = arrange-input unit bug.
                // g= = fresh grant (server_pending AFTER arrange): committed
                // or grant outside logical bounds = stuck (double-blind when
                // both agree on the same wrong value). NOTE: arranged size
                // is buffer-view-contaminated (stale buf + fresh location),
                // so the verdict uses committed/grant vs logical only.
                let arranged = self
                    .layer_geometry_for_wl(wl)
                    .map(|(x, y, w, h)| format!("{},{}+{}x{}", x, y, w, h))
                    .unwrap_or_else(|| "?".to_string());
                let layer = self
                    .layer_shell_state
                    .layer_surfaces()
                    .find(|l| l.wl_surface() == wl);
                let committed_dims = layer.as_ref().and_then(|l| {
                    l.with_committed_state(|s| {
                        s.and_then(|st| st.size).map(|z| (z.w, z.h))
                    })
                });
                let grant_dims = layer.as_ref()
                    .map(|l| l.with_pending_state(|s| s.size))
                    .flatten()
                    .map(|z| (z.w, z.h));
                let committed = committed_dims
                    .map(|(w, h)| format!("{}x{}", w, h))
                    .unwrap_or_else(|| "--".to_string());
                let grant = grant_dims
                    .map(|(w, h)| format!("{}x{}", w, h))
                    .unwrap_or_else(|| "--".to_string());
                // Verdict vs absolute target (logical bounds), not
                // peer-vs-peer: catches grant==committed==wrong.
                // Same structural exception as heal_stale_layers: a
                // physical-pixel committed buffer is left alone by design,
                // so it must not read as stuck here either.
                let (mw, mh) = self
                    .output
                    .current_mode()
                    .map(|m| (m.size.w, m.size.h))
                    .unwrap_or((lw.round() as i32, lh.round() as i32));
                let (uw, uh) = (lzone.size.w, lzone.size.h);
                let structural = committed_dims
                    .map(|(cw, ch)| {
                        (cw == mw || ch == mh) && (cw > uw || ch > uh)
                    })
                    .unwrap_or(false);
                let is_stuck = !structural
                    && (committed_dims
                        .map(|(cw, ch)| cw > lw.round() as i32 || ch > lh.round() as i32)
                        .unwrap_or(false)
                        || grant_dims
                            .map(|(gw, gh)| gw > lw.round() as i32 || gh > lh.round() as i32)
                            .unwrap_or(false));
                if is_stuck {
                    stuck += 1;
                }
                rlayers.push_str(&format!(
                    " [{:?}:{}|c={}|g={}{}]",
                    wl.id(),
                    arranged,
                    committed,
                    grant,
                    if is_stuck { "!STUCK" } else { "" },
                ));
            }
            log::info!(
                "ROTATE mode={}x{} scale={:.4} logical={:.0}x{:.0} zone={},{},{}x{} oscale={:.4}/{} omode={} stuck={} layers={}",
                width,
                height,
                scale,
                lw,
                lh,
                lzone.loc.x,
                lzone.loc.y,
                lzone.size.w,
                lzone.size.h,
                self.output.current_scale().fractional_scale(),
                self.output.current_scale().integer_scale(),
                self.output.current_mode().map(|m| format!("{}x{}", m.size.w, m.size.h)).unwrap_or_else(|| "?".to_string()),
                stuck,
                rlayers,
            );
        }
        (width, height, true)
    }

    /// Substantial-overflow test for floating windows: true when (w,h)
    /// overflows usable (uw,uh) by MORE than 1/8th of either axis.
    /// Marginal overflows (a few pixels of shadows/CSD, e.g. a 1190px
    /// terminal on a 1080px output) stay floating — maximizing them is
    /// abnormal. Used by initial placement AND commit-time auto-fit so
    /// both agree on what "too big" means.
    pub(crate) fn substantial_overflow(w: i32, h: i32, uw: i32, uh: i32) -> bool {
        if uw <= 0 || uh <= 0 || w <= 0 || h <= 0 {
            return false;
        }
        let over_w = w.saturating_sub(uw);
        let over_h = h.saturating_sub(uh);
        over_w.saturating_mul(8) > uw || over_h.saturating_mul(8) > uh
    }

    pub(crate) fn usable_screen_size(&self) -> (i32, i32) {
        // Pure LayerMap logical units: the non-exclusive zone is already
        // (full logical width x usable logical height). The old code mixed
        // channel physical pixels (width) with zone logical pixels
        // (height); min() then picked different branches per scale
        // direction, which is why upscale worked and downscale broke.
        // NOTE: the logical_size channel is intentionally untouched — the
        // boot path (server.rs) reads it as the physical mode size.
        let zone = self.layer_zone();
        (zone.size.w.max(1), zone.size.h.max(1))
    }

    pub(crate) fn close_surface(&mut self, surface: WlSurface) {
        if let Some(window) = self.wl_to_window.get(&surface) {
            if let Some(x11) = window.x11_surface() {
                let _ = x11.close();
                log::info!("SmithayRuntime: closed X11 surface {:?}", surface.id());
                return;
            }
        }
        // Layer surfaces (panels/docks): ask politely via `closed` and let
        // the client destroy the surface; killing the client here would
        // take down the whole panel process. layer_destroyed() unmaps on
        // the client's destroy.
        if let Some(handle) = self.desktop_layers.get(&surface) {
            handle.layer_surface().send_close();
            log::info!(
                "SmithayRuntime: sent close to layer surface {:?}",
                surface.id()
            );
            return;
        }
        if let Some(window) = self.wl_to_window.get(&surface) {
            // FT-3: polite xdg_toplevel.close first — killing the client
            // destroys ALL its windows (e.g. every browser window), while
            // close lets the client tear down just this one. client.kill
            // below stays as the last resort only.
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_close();
                log::info!(
                    "SmithayRuntime: sent close to xdg_toplevel {:?}",
                    surface.id()
                );
                return;
            }
        }
        if let Some(client) = surface.client() {
            let err = smithay::reexports::wayland_server::backend::protocol::ProtocolError {
                code: 0,
                object_id: 0,
                object_interface: String::new(),
                message: String::new(),
            };
            client.kill(&self.display_handle, err);
            log::info!(
                "SmithayRuntime: killed client for surface {:?}",
                surface.id()
            );
        }
    }

    /// X11 identity (WM_CLASS) arrived or changed after mapping. An
    /// in-place app_id update makes libxfce4windowing regroup the window
    /// synchronously: it unrefs the old XfwApplication (disposing it when
    /// empty) while tasklist buttons may still reference it → SIGSEGV in
    /// xfw_application_get_name with zero prior warnings. So identity
    /// change is expressed as remove + fresh announce on BOTH toplevel
    /// feeds — the exact path every open/close already exercises safely.
    /// Unknown or unchanged identities are no-ops.
    pub(crate) fn reannounce_x11_app_id(&mut self, wl: &WlSurface, app_id: String) {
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
            "SmithayRuntime: X11 identity change wl={:?} '{}' -> '{}', re-announcing taskbar handles",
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

    pub(crate) fn toggle_minimize(&mut self, surface: WlSurface) {
        if let Some(pos) = self.minimized.remove(&surface) {
            if let Some(window) = self.wl_to_window.get(&surface) {
                if let Some(x11) = window.x11_surface() {
                    let _ = x11.set_hidden(false);
                }
                self.space
                    .map_element(WindowElement(window.clone()), pos, false);
            }
            log::info!(
                "SmithayRuntime: restored minimized surface {:?}",
                surface.id()
            );
        } else {
            // Owned clone first: the orphan sweep below needs &mut self
            // (dismiss_popup), which conflicts with the map borrow.
            let win = self.wl_to_window.get(&surface).cloned();
            if let Some(window) = win {
                if let Some(x11) = window.x11_surface() {
                    let _ = x11.set_hidden(true);
                }
                if let Some(loc) = self.space.element_location(&WindowElement(window.clone())) {
                    self.minimized.insert(surface.clone(), loc);
                }
                // (T1) Orphaned-popup insurance: minimizing keeps the
                // xdg_surface alive, and smithay has NO unmap interface
                // that auto-dismisses popups — so an open combo/menu would
                // stay glued to the screen with no parent. Dismiss the
                // whole subtree explicitly (depth-capped BFS; combos are
                // depth 1, submenus depth 2) through the full chain
                // (PopupManager::dismiss_popup → grab/freeze/focus
                // cleanup). X11 override-redirect menus are not xdg
                // popups in our manager → sweep is a no-op for them.
                let mut orphans: Vec<WlSurface> = Vec::new();
                let mut frontier = vec![surface.clone()];
                for _ in 0..3 {
                    let mut next = Vec::new();
                    for pwl in &frontier {
                        for (popup, _) in PopupManager::popups_for_surface(pwl) {
                            let cwl = popup.wl_surface().clone();
                            if !orphans.contains(&cwl) {
                                orphans.push(cwl.clone());
                                next.push(cwl);
                            }
                        }
                    }
                    if next.is_empty() {
                        break;
                    }
                    frontier = next;
                }
                if !orphans.is_empty() {
                    // info-level: the minimize repro is captured at
                    // WinlandNative:I; the leak proof must be visible there.
                    log::info!(
                        "PopupDiag: minimize_popups wl={:?} n={} ids={:?}",
                        surface.id(),
                        orphans.len(),
                        orphans.iter().map(|w| w.id()).collect::<Vec<_>>(),
                    );
                }
                for pwl in &orphans {
                    self.dismiss_popup(pwl);
                }
                self.space.unmap_elem(&WindowElement(window));
            }
            log::info!("SmithayRuntime: minimized surface {:?}", surface.id());
        }
        // Taskbars track minimized state via foreign-toplevel.
        self.wlr_resend_states(&surface);
        self.render_all();
        // (C) Loop-driven follow-up frame in case the direct send above is
        // silently dropped (inactive/full queue) — otherwise the state
        // change can sit until the 500ms heartbeat.
        engine_timing::note_commit();
    }

    /// Single maximize/unmaximize path for xdg + X11, used by the client
    /// request handlers, the tasklist (wlr) feed, and keyboard toggles.
    /// Previously each caller did part of the job (configure without move,
    /// or move without configure, or no restore record) — split-brain.
    pub(crate) fn set_maximized(&mut self, surface: WlSurface, maximized: bool) {
        let (w, h) = self.usable_screen_size();
        let top = self.reserved_top();
        // Maximized geometry leaves room for the SSD bar ABOVE the client
        // (P1): without this the bar lands in the panel strip and hides
        // behind the panel. Fullscreen (no bar) keeps the full rect.
        let bh = self.ssd_bar_height().clamp(0, h.saturating_sub(100));
        let mrect = smithay::utils::Rectangle::new((0, top + bh).into(), (w, h - bh).into());
        if let Some(window) = self.wl_to_window.get(&surface).cloned() {
            if maximized {
                // Record restore position once (idempotent re-maximize keeps
                // the original spot, not the (0,top) corner).
                if !self.maximize_restore.contains_key(&surface) {
                    if let Some(loc) =
                        self.space.element_location(&WindowElement(window.clone()))
                    {
                        self.maximize_restore.insert(surface.clone(), loc);
                    }
                }
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| {
                        s.states.set(xdg_toplevel::State::Maximized);
                        s.size = Some((w, h - bh).into());
                        s.bounds = Some((w, h - bh).into());
                    });
                    // xdg #1+#5: arm the move with its serial; commit()
                    // relocates only after the client acks it.
                    let serial = toplevel.send_configure();
                    self.relocate_pending
                        .insert(surface.clone(), ((0, top + bh).into(), serial));
                }
                if let Some(x11) = window.x11_surface() {
                    let _ = x11.set_maximized(true);
                    let _ = x11.configure(mrect);
                    // X11: host authority, no ack — move immediately.
                    self.space
                        .relocate_element(&WindowElement(window.clone()), (0, top + bh));
                }
            } else {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| {
                        s.states.unset(xdg_toplevel::State::Maximized);
                        s.size = None;
                    });
                    let serial = toplevel.send_configure();
                    // Restore target resolves at ack time (record may have
                    // been written by an earlier maximize); fall back to
                    // staying put when unknown — never teleport to origin.
                    // P2: last-resort fallback keeps bar room.
                    let target = self
                        .maximize_restore
                        .get(&surface)
                        .copied()
                        .or_else(|| {
                            self.space
                                .element_location(&WindowElement(window.clone()))
                        })
                        .unwrap_or((0, self.client_top_floor(&surface)).into());
                    self.relocate_pending.insert(surface.clone(), (target, serial));
                }
                if let Some(x11) = window.x11_surface() {
                    let _ = x11.set_maximized(false);
                    // X11: immediate restore as before.
                    if let Some(pos) = self.maximize_restore.remove(&surface) {
                        self.space
                            .relocate_element(&WindowElement(window.clone()), pos);
                    }
                }
            }
        }
        // Taskbars track maximized state via foreign-toplevel.
        self.wlr_resend_states(&surface);
        self.render_all();
        // (C) Same follow-up insurance as toggle_minimize above.
        engine_timing::note_commit();
    }

    pub(crate) fn toggle_maximize(&mut self, surface: WlSurface) {
        let maximized = !self.maximize_restore.contains_key(&surface);
        self.set_maximized(surface, maximized);
    }

    pub(crate) fn prune_dead_surfaces(&mut self) {
        self.space.refresh();
        self.popups.cleanup();

        // إزالة الأسطح الميتة من الجداول
        let before = self.wl_to_window.len();
        self.wl_to_window.retain(|s, _| s.is_alive());
        let removed = before - self.wl_to_window.len();
        if removed > 0 {
            log::info!(
                "SmithayRuntime: prune removed {} dead windows ({} live)",
                removed,
                self.wl_to_window.len()
            );
        }
        // wlr-foreign-toplevel parity with the ext list cleanup below:
        // pruned surfaces never see toplevel_destroyed, so without an
        // explicit close their handles leak and taskbars keep ghost
        // buttons (xfce4-panel XFW_IS_* floods → dispose SIGSEGV).
        // wlr_toplevel_closed is a no-op for unknown surfaces.
        let dead_wlr: Vec<WlSurface> = self
            .wlr_toplevel_handles
            .keys()
            .filter(|s| !s.is_alive())
            .cloned()
            .collect();
        for wl in dead_wlr {
            self.wlr_toplevel_closed(&wl);
        }
        self.unmanaged_surfaces.retain(|s| {
            if !s.is_alive() {
                return false;
            }
            // Drain entries that gained a window record since (mapped
            // later), plus window-rooted subsurfaces (rendered in their
            // parent's tree now): keeping either ghosts them at the
            // fallback origin forever.
            if Self::subsurface_rooted_in(s, &self.wl_to_window)
                || self.wl_to_window.contains_key(s)
            {
                return false;
            }
            // Evict stale XDG popups accumulated before the commit() fix;
            // they render via the popup passes, not here.
            !matches!(
                self.popups.find_popup(s),
                Some(smithay::desktop::PopupKind::Xdg(_))
            )
        });
        self.natural_size.retain(|s, _| s.is_alive());
        self.auto_maximized.retain(|s| s.is_alive());
        self.winspace_sent.retain(|s, _| s.is_alive());
        self.winspace_open_logged.retain(|s| s.is_alive());
        self.winspace_armed.retain(|s| s.is_alive());
        self.resize_sync_logged.retain(|s| s.is_alive());
        self.render_watch.retain(|s, _| s.is_alive());
        self.layer_watch.retain(|s, _| s.is_alive());
        self.initial_placement.retain(|s, _| s.is_alive());
        self.relocate_pending.retain(|s, _| s.is_alive());
        self.pending_early_state.retain(|s, _| s.is_alive());
        self.pending_reposition.retain(|s, _| s.is_alive());
        self.last_commit.retain(|s, _| s.is_alive());
        self.popup_reconstrained.retain(|s, _| s.is_alive());
        // DIAG-ONLY: drop anatomy fingerprints with their surface, so a
        // re-created menu id logs its full anatomy again instead of
        // matching a dead entry and staying silent.
        self.popup_anatomy.retain(|s, _| s.is_alive());
        // Dead surfaces must also drop their GL textures (else the cache
        // leaks one texture per destroyed window). evict_texture removes
        // the maps entries and notifies the GL thread in FIFO order.
        let dead_tex: Vec<WlSurface> = self
            .tex_surface_id
            .keys()
            .filter(|s| !s.is_alive())
            .cloned()
            .collect();
        for wl in dead_tex {
            self.evict_texture(&wl);
        }
        self.prune_desktop_layers();
        self.minimized.retain(|s, _| s.is_alive());
        self.maximize_restore.retain(|s, _| s.is_alive());
        self.fullscreen_restore.retain(|s, _| s.is_alive());
        // A destroyed surface releases its idle hold automatically.
        self.idle_inhibitors.retain(|s| s.is_alive());
        self.foreign_toplevel_handles.retain(|s, handle| {
            if !s.is_alive() {
                self.foreign_toplevel_list_state.remove_toplevel(handle);
                false
            } else {
                true
            }
        });

        if self
            .popup_grab_surface
            .as_ref()
            .map_or(false, |s| !s.is_alive())
        {
            self.popup_grab_active = false;
            self.popup_grab_surface = None;
        }

        // #1: sweep للـgrabs — grab على !is_alive يُفكك (interactive.c:342-368).
        // بلا هذا يبقى has_active_grab=true للأبد ويُقمع كل focus لاحق.
        if self.touch_move_grab.as_ref().is_some_and(|g| !g.wl.is_alive())
            || self.pointer_move_grab.as_ref().is_some_and(|g| !g.wl.is_alive())
        {
            log::debug!("GrabCancel: prune disarming grab on dead surface");
            self.touch_move_grab = None;
            self.pointer_move_grab = None;
        }
        self.sync_interactive_from_grabs();

        self.swipe_starts.retain(|_, v| {
            let s = v;
            s.0 >= 0.0 || s.1 >= 0.0
        });

        if let Some(ref fs) = self.focused_surface.clone() {
            if !fs.is_alive() {
                self.focused_surface = None;
                // #2: مسح تركيز الكيبورد — لا تركيز معلق على ميت
                // (desktop.c:212-225 يمسح تركيز المقعد دائمًا).
                if let Some(keyboard) = self.keyboard.clone() {
                    keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
                }
                self.last_focus_decision = "focus_cleared:surface_dead".to_string();
            }
        }

        // A crashed/killed locker destroys its surface without unlock():
        // without this the compositor stays gated behind session_locked
        // forever (black screen, no input). Fail open with a warn.
        if self.session_locked {
            let lock_dead = self
                .lock_surface
                .as_ref()
                .map(|l| !l.wl_surface().is_alive())
                .unwrap_or(false);
            if lock_dead {
                log::warn!(
                    "SessionLock: lock surface died without unlock — failing open"
                );
                self.lock_surface = None;
                self.pending_lock = None;
                self.session_locked = false;
            }
        }

        // LayerMap arrange() already keeps the zone fresh on map/unmap/commit;
        // nothing to recompute here.
    }

    pub(crate) fn sync_text_input_to_android(&self) {
        let mut has_active = false;
        self.seat.text_input().with_active_text_input(|_, _| {
            has_active = true;
        });
        notify_android_ime(has_active);
    }

    pub(crate) fn dismiss_popup(&mut self, popup_surface: &WlSurface) {
        if let Some(popup) = self.popups.find_popup(popup_surface) {
            if let Ok(root) = smithay::desktop::find_popup_root_surface(&popup) {
                let _ = PopupManager::dismiss_popup(&root, &popup);
            }
        }
        self.unmanaged_surfaces.retain(|s| s != popup_surface);
        // Dismissed popups carry no freeze forward (rotation/scale path).
        if self.settled_popups.remove(popup_surface) {
            log::debug!(
                "PopupDiag: UNFREEZE id={:?} reason=dismissed",
                popup_surface.id()
            );
        }
        self.popup_reconstrained.remove(popup_surface);
        self.popup_imposed.remove(popup_surface);
        if self.popup_grab_surface.as_ref() == Some(popup_surface) {
            self.popup_grab_active = false;
            self.popup_grab_surface = None;
        }
        if self.focused_surface.as_ref() == Some(popup_surface) {
            self.focused_surface = None;
            let candidate = self.choose_focus_candidate();
            let _ = self.apply_focus_candidate("popup_dismissed", candidate);
        }
        log::debug!(
            "SmithayRuntime: dismissed popup surface {:?}",
            popup_surface.id()
        );
        // Ghost insurance: a dismiss with no following frame leaves the
        // popup's pixels on screen until an unrelated repaint (same class
        // as toggle_minimize/output-change, which both render here).
        self.render_all();
        engine_timing::note_commit();
    }

    pub(crate) fn set_focused_surface(&mut self, surface: &WlSurface) {
        self.focused_surface = Some(surface.clone());
    }

    pub(crate) fn set_input_mode(&mut self, mode: WinlandInputMode) {
        self.current_input_mode = mode;
        // labwc parity: a visible default arrow unless Touch mode (which is
        // deliberately cursorless). Clients that never send set_cursor
        // (notably X11) would otherwise leave no cursor at all.
        match mode {
            WinlandInputMode::Touch => {
                self.cursor_status = None;
            }
            WinlandInputMode::Trackpad | WinlandInputMode::Mouse => {
                if self.cursor_status.is_none() {
                    self.cursor_status = Some(CursorImageStatus::default_named());
                }
            }
        }
        log::info!("SmithayRuntime: input mode -> {:?}", mode);
    }

    pub(crate) fn clear_focused_surface(&mut self) {
        self.focused_surface = None;
        if let Some(keyboard) = self.keyboard.clone() {
            keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
        }
        log::info!("SmithayRuntime: focus cleared");
    }

    /// Hard cap for any single client-driven buffer allocation (64 MiB).
    /// Client-provided dmabuf/shm geometry is untrusted: without checked
    /// math + a cap, a malicious/buggy client can trigger OOM or overflow.
    const MAX_CLIENT_BUFFER_BYTES: usize = 64 * 1024 * 1024;

    /// Checked `offset + stride * height` for client-provided geometry.
    fn checked_plane_len(offset: usize, stride: usize, height: usize) -> Option<usize> {
        let len = offset.checked_add(stride.checked_mul(height)?)?;
        if len > Self::MAX_CLIENT_BUFFER_BYTES || len == 0 {
            return None;
        }
        Some(len)
    }

    /// Checked `width * height * 4` pixel capacity for client-provided geometry.
    fn checked_pixel_capacity(width: usize, height: usize) -> Option<usize> {
        let len = width.checked_mul(height)?.checked_mul(4)?;
        if len > Self::MAX_CLIENT_BUFFER_BYTES || len == 0 {
            return None;
        }
        Some(len)
    }

    /// Checked SHM row copy: validates dims, stride, and per-row arithmetic.
    /// Returns None on overflow/oversize/invalid stride so callers skip the frame
    /// instead of aborting on capacity overflow or OOM.
    fn copy_shm_rows_checked(
        slice: &[u8],
        width: i32,
        height: i32,
        stride: usize,
        offset: usize,
    ) -> Option<Vec<u8>> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let w = width as usize;
        let h = height as usize;
        let pixel_cap = Self::checked_pixel_capacity(w, h)?;
        let row_bytes = w.checked_mul(4)?;
        if row_bytes > stride {
            log::warn!(
                "SHM row rejected: width*4={} > stride={} ({}x{})",
                row_bytes,
                stride,
                width,
                height
            );
            return None;
        }
        let mut pixels = Vec::with_capacity(pixel_cap);
        for y in 0..h {
            let start = offset.checked_add(y.checked_mul(stride)?)?;
            let end = start.checked_add(row_bytes)?;
            if end <= slice.len() {
                pixels.extend_from_slice(&slice[start..end]);
            } else {
                log::warn!(
                    "SHM row {} exceeds slice len {} (start={} end={})",
                    y,
                    slice.len(),
                    start,
                    end
                );
                return None;
            }
        }
        Some(pixels)
    }

    /// Checked SHM box copy for damage sub-uploads: copies rows [y0, y1)
    /// restricted to columns [x0, x0+w) (same guards as the full copy).
    /// Returned bytes are contiguous box rows for one glTexSubImage2D.
    /// Returns None on overflow/oversize/truncation so callers fall back
    /// to a full upload.
    fn copy_shm_rows_range(
        slice: &[u8],
        stride: usize,
        offset: usize,
        x0: i32,
        y0: i32,
        y1: i32,
        w: i32,
    ) -> Option<Vec<u8>> {
        if w <= 0 || x0 < 0 || y0 < 0 || y1 <= y0 {
            return None;
        }
        let row_bytes = (w as usize).checked_mul(4)?;
        if row_bytes > stride {
            return None;
        }
        let xoff = (x0 as usize).checked_mul(4)?;
        let nrows = (y1 - y0) as usize;
        let cap = row_bytes.checked_mul(nrows)?;
        if cap > Self::MAX_CLIENT_BUFFER_BYTES || cap == 0 {
            return None;
        }
        let mut pixels = Vec::with_capacity(cap);
        for y in y0..y1 {
            let start = offset
                .checked_add((y as usize).checked_mul(stride)?)?
                .checked_add(xoff)?;
            let end = start.checked_add(row_bytes)?;
            if end <= slice.len() {
                pixels.extend_from_slice(&slice[start..end]);
            } else {
                return None;
            }
        }
        Some(pixels)
    }

    /// Subsurface offset relative to its parent ((0,0) for non-subsurfaces).
    /// Shared-only reads; safe inside or outside tree walks.
    fn subsurface_offset(wl: &WlSurface) -> (i32, i32) {
        use smithay::wayland::compositor::{with_states, SubsurfaceCachedState, SUBSURFACE_ROLE, get_role};
        if get_role(wl) != Some(SUBSURFACE_ROLE) {
            return (0, 0);
        }
        with_states(wl, |states| {
            let mut guard = states.cached_state.get::<SubsurfaceCachedState>();
            let loc = guard.current().location;
            (loc.x, loc.y)
        })
    }

    /// Root ancestor of a subsurface chain (itself if unparented).
    fn subsurface_root(wl: WlSurface) -> WlSurface {
        use smithay::wayland::compositor::get_parent;
        let mut cur = wl;
        for _ in 0..16 {
            match get_parent(&cur) {
                Some(p) => cur = p,
                None => break,
            }
        }
        cur
    }

    /// True if `wl` is a subsurface whose root ancestor is a window surface
    /// (member of wl_to_window): it renders inside its parent's tree, never
    /// via the unmanaged fallback. Panel/layer subsurface trees (root NOT
    /// in wl_to_window) are unaffected.
    pub(crate) fn subsurface_of_window(&self, wl: &WlSurface) -> bool {
        Self::subsurface_rooted_in(wl, &self.wl_to_window)
    }

    /// Static form of the check above: keeps retain-closures field-precise
    /// (a method call would borrow all of self and clash with the
    /// retained vec's &mut borrow).
    fn subsurface_rooted_in<V>(
        wl: &WlSurface,
        managed: &HashMap<WlSurface, V>,
    ) -> bool {
        use smithay::wayland::compositor::get_parent;
        if get_parent(wl).is_none() {
            return false;
        }
        let root = Self::subsurface_root(wl.clone());
        managed.contains_key(&root)
    }

    /// Build one subsurface item at its absolute position (parent draw
    /// origin + relative chain). Mirrors the parent SHM path including
    /// the damage machinery; dmabuf subs go through the dmabuf path.
    /// Returns the item plus its abs rect (x, y, w, h, above) for the
    /// hit-test map. None when skipped (no buffer / copy rejected).
    #[allow(clippy::too_many_arguments)]
    fn build_subsurface_item(
        &mut self,
        sub: &WlSurface,
        ax: i32,
        ay: i32,
        pscale: f32,
        frame_keys: &HashMap<WlSurface, u64>,
        sent_keys: &HashMap<WlSurface, u64>,
        newly_sent: &mut Vec<(WlSurface, u64)>,
        log_this: bool,
    ) -> Option<(
        crate::android::backend::smithay_backend::RenderItem,
        (i32, i32, i32, i32),
    )> {
        use smithay::reexports::wayland_server::Resource;
        let buffer = Self::get_surface_buffer(sub)?;
        if buffer
            .data::<smithay::wayland::shm::ShmBufferUserData>()
            .is_none()
        {
            let item =
                Self::try_get_dmabuf_render_item(&buffer, sub, ax, ay, None, false, None)?;
            log::debug!(
                "PUSHPATH path=sub-dmabuf wl={:?} pos={},{}",
                sub.id(), ax, ay
            );
            return Some((item, (ax, ay, 0, 0)));
        }
        let frame_key = frame_keys.get(sub).copied().unwrap_or(0);
        let already = frame_key != 0 && sent_keys.get(sub) == Some(&frame_key);
        // Rebind path: record rect from dims only (no copy). opaque is
        // inherited from the CURRENT buffer's format (same Argb rule as
        // the fresh path) — a hardcoded true here drew translucent
        // shadows opaque black whenever nothing recommitted (e.g. moves).
        if already {
            let dims: Option<(i32, i32, bool)> =
                smithay::wayland::shm::with_buffer_contents(&buffer, |_, _, info| {
                    let opaque = !matches!(
                        info.format,
                        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
                    );
                    (info.width as i32, info.height as i32, opaque)
                })
                .ok();
            if let Some((w, h, reb_opaque)) = dims {
                log::debug!(
                    "PUSHPATH path=sub wl={:?} pos={},{} size={}x{} format-opaque={} (rebind)",
                    sub.id(), ax, ay, w, h, reb_opaque
                );
                let item = crate::android::backend::smithay_backend::RenderItem::Shm {
                    pixels: Vec::new(),
                    x: ax,
                    y: ay,
                    width: w,
                    height: h,
                    scale: pscale,
                    is_cursor: false,
                    opaque: reb_opaque,
                    cache: frame_key,
                    stretch: None,
                    damage: None,
                };
                return Some((item, (ax, ay, w, h)));
            }
            return None;
        }
        let built = smithay::wayland::shm::with_buffer_contents(&buffer, |ptr, len, info| {
            let slice = Self::shm_slice(ptr, len, &info)?;
            let w = info.width as i32;
            let h = info.height as i32;
            let stride = info.stride as usize;
            let offset = info.offset as usize;
            let opaque = !matches!(
                info.format,
                smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
            );
            let (k, dmg) = self.plan_upload(sub, buffer.id(), w, h, frame_key, false);
            let pixels = match dmg {
                Some((dx, dy, dw, dh)) => {
                    Self::copy_shm_rows_range(slice, stride, offset, dx, dy, dy + dh, dw)?
                }
                None => Self::copy_shm_rows_checked(slice, w, h, stride, offset)?,
            };
            Some((pixels, k, dmg, w, h, opaque))
        });
        let (pixels, send_key, damage_box, w, h, opaque) = match built {
            Ok(Some(t)) => t,
            _ => return None,
        };
        if pixels.is_empty() {
            return None;
        }
        newly_sent.push((sub.clone(), send_key));
        log::debug!(
            "PUSHPATH path=sub wl={:?} pos={},{} size={}x{} format-opaque={}",
            sub.id(), ax, ay, w, h, opaque
        );
        let item = crate::android::backend::smithay_backend::RenderItem::Shm {
            pixels,
            x: ax,
            y: ay,
            width: w,
            height: h,
            scale: pscale,
            is_cursor: false,
            opaque,
            cache: send_key,
            stretch: None,
            damage: damage_box,
        };
        Some((item, (ax, ay, w, h)))
    }

    /// P0 upload planner: full vs damage sub-update for one surface.
    /// Returns (key to send, damage box or None for full).
    /// Sub-update reuses the LIVE texture key (no new GL texture) and is
    /// taken only when: damage small (<50% area, <=16 rects), same buffer
    /// object as the last upload (else untouched regions may be garbage),
    /// and a sent key exists to patch. Everything else (new buffer, no
    /// damage, big damage, forced) falls back to full — identical to today.
    /// Consumes this commit's damage entry either way.
    fn plan_upload(
        &mut self,
        wl: &WlSurface,
        buf_id: smithay::reexports::wayland_server::backend::ObjectId,
        w: i32,
        h: i32,
        frame_key: u64,
        force_full: bool,
    ) -> (u64, Option<(i32, i32, i32, i32)>) {
        let entry = self.surface_damage.remove(wl);
        if force_full {
            self.surface_upload_buf.insert(wl.clone(), buf_id);
            return (frame_key, None);
        }
        if let Some(rects) = entry {
            if !rects.is_empty()
                && rects.len() <= 16
                && self.surface_upload_buf.get(wl) == Some(&buf_id)
                && w > 0
                && h > 0
            {
                // Union bbox clamped to the buffer.
                let mut ux0 = w;
                let mut uy0 = h;
                let mut ux1 = 0;
                let mut uy1 = 0;
                for (rx, ry, rw, rh) in &rects {
                    let x0 = (*rx).max(0).min(w);
                    let y0 = (*ry).max(0).min(h);
                    let x1 = (rx + rw).max(0).min(w);
                    let y1 = (ry + rh).max(0).min(h);
                    if x1 > x0 && y1 > y0 {
                        ux0 = ux0.min(x0);
                        uy0 = uy0.min(y0);
                        ux1 = ux1.max(x1);
                        uy1 = uy1.max(y1);
                    }
                }
                if ux1 > ux0 && uy1 > uy0 {
                    let area = (ux1 - ux0) as u64 * (uy1 - uy0) as u64;
                    let full = w as u64 * h as u64;
                    if area * 2 < full {
                        if let Some(old) = self.tex_sent_key.get(wl).copied() {
                            return (old, Some((ux0, uy0, ux1 - ux0, uy1 - uy0)));
                        }
                    }
                }
            }
        }
        self.surface_upload_buf.insert(wl.clone(), buf_id);
        (frame_key, None)
    }

    /// Speed triage (TEMPORARY, Phase 1): throttled CPU-copy cost log
    /// (every 120th copy, flood-safe). Pairs with UplDiag gl= on the GL
    /// thread: cpu + gl should bracket the upload cost per frame.
    fn up_cpu_sample(&mut self, kind: &str, bytes: usize, t0: std::time::Instant) {
        self.up_cpu_n += 1;
        if self.up_cpu_n % 120 == 1 {
            log::debug!(
                "UpCpu kind={} n={} bytes={} ns={}",
                kind,
                self.up_cpu_n,
                bytes,
                t0.elapsed().as_nanos()
            );
        }
    }

    fn shm_slice<'a>(
        ptr: *const u8,
        len: usize,
        info: &smithay::wayland::shm::BufferData,
    ) -> Option<&'a [u8]> {
        let Some(expected) = Self::checked_plane_len(
            info.offset as usize,
            info.stride as usize,
            info.height as usize,
        ) else {
            log::warn!(
                "SHM buffer geometry rejected (overflow/oversize): offset={} stride={} height={}",
                info.offset,
                info.stride,
                info.height
            );
            return None;
        };
        if len < expected {
            log::warn!(
                "SHM buffer corrupted: pool_len={} < expected={} (offset={} stride={} height={})",
                len,
                expected,
                info.offset,
                info.stride,
                info.height
            );
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(ptr, len) })
    }

    pub(crate) fn get_surface_buffer(wl_surface: &WlSurface) -> Option<WlBuffer> {
        use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
        use smithay::wayland::compositor::{with_states, BufferAssignment, SurfaceAttributes};

        with_states(wl_surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            attrs
                .current()
                .buffer
                .as_ref()
                .and_then(|assignment| match assignment {
                    BufferAssignment::NewBuffer(buffer) => Some(buffer.clone()),
                    _ => None,
                })
                .or_else(|| {
                    states
                        .data_map
                        .get::<RendererSurfaceStateUserData>()
                        .and_then(|data| data.lock().ok())
                        .and_then(|guard| {
                            guard.buffer().map(|b| {
                                let wlb: &WlBuffer = b;
                                wlb.clone()
                            })
                        })
                })
        })
    }

    /// Live SHM buffer dimensions (ground truth of drawn size) without
    /// copying. None when no buffer is attached or it isn't SHM (dmabuf
    /// clients fall back to committed-size logic elsewhere).
    pub(crate) fn buffer_dims(wl_surface: &WlSurface) -> Option<(i32, i32)> {
        let buffer = Self::get_surface_buffer(wl_surface)?;
        smithay::wayland::shm::with_buffer_contents(&buffer, |_, _, info| {
            (info.width as i32, info.height as i32)
        })
        .ok()
    }

    fn send_frame_callback(wl_surface: &WlSurface) {
        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        let now = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            / 1_000_000) as u32;

        with_states(wl_surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            for cb in attrs.current().frame_callbacks.drain(..) {
                cb.done(now);
            }
        });
    }

    /// Effective render scale for one committed buffer: the divisor that
    /// maps buffer pixels to compositor-logical pixels for this frame.
    ///
    /// Priority: (0) fractional-scale protocol truth (preferred_scale),
    /// (1) viewporter destination (explicit client-declared
    /// logical size), (2) known configured logical size (acked xdg
    /// configure / last X11 configure rect) — accepted ONLY near an
    /// integer, i.e. stale integer-scale clients — (3) legacy integer
    /// buffer_scale. Without this, fractional clients (buffer =
    /// logical x 1.25, buffer_scale = 1) composite 25% oversized, and
    /// stale clients that missed a scale configure overflow instead of
    /// landing on their last configured geometry.
    /// The near-integer gate on (2) is load-bearing: CSD shadow margins
    /// inflate the buffer ~5% over the window size, and an ungated ratio
    /// returns that inflation as a bogus ~1.05 "scale", squishing the
    /// surface into its own window rect (measured live, pivoting at the
    /// draw origin: ~1px error top-left growing to ~50px bottom-right).
    fn effective_render_scale(
        wl_surface: &WlSurface,
        buffer_w: i32,
        buffer_h: i32,
        logical: Option<(i32, i32)>,
    ) -> f32 {
        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        use smithay::wayland::fractional_scale::FractionalScaleStateUserData;
        // (0) Protocol truth wins: a surface with an active fractional-scale
        // object reports its scale authoritatively — never derive it.
        let preferred: Option<f64> = with_states(wl_surface, |states| {
            states
                .data_map
                .get::<FractionalScaleStateUserData>()
                .and_then(|v| v.borrow().preferred_scale())
        });
        if let Some(scale) = preferred {
            if scale.is_finite() && scale > 0.0 && scale <= 16.0 {
                // Quantize to the 1/120 wire quantum for determinism.
                return ((scale * 120.0).round() / 120.0) as f32;
            }
        }
        if buffer_w > 0 && buffer_h > 0 {
            let vp_dst: Option<(i32, i32)> = with_states(wl_surface, |states| {
                states
                    .cached_state
                    .get::<ViewportCachedState>()
                    .current()
                    .size()
                    .map(|s| (s.w, s.h))
            });
            if let Some((lw, lh)) = vp_dst.or(logical) {
                if lw > 0 && lh > 0 {
                    let sw = buffer_w as f32 / lw as f32;
                    let sh = buffer_h as f32 / lh as f32;
                    // Uniform-scale sanity: rejects stale/mismatched
                    // geometry (either axis absurd or axes disagreeing) —
                    // AND requires a near-INTEGER ratio (stale integer
                    // clients only). Anything else (notably CSD shadow
                    // inflation) falls through to the declared
                    // buffer_scale below.
                    let near_int = (sw.round() - sw).abs() <= 0.01 * sw.round().max(1.0);
                    if sw.is_finite() && sw > 0.0 && sw <= 16.0 && sh > 0.0 && (sw / sh - 1.0).abs() <= 0.5 && near_int {
                        return sw.round();
                    }
                }
            }
        }
        with_states(wl_surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            attrs.current().buffer_scale.max(1)
        }) as f32
    }

    fn try_get_dmabuf_render_item(
        buffer: &WlBuffer,
        wl_surface: &WlSurface,
        x: i32,
        y: i32,
        logical: Option<(i32, i32)>,
        is_cursor: bool,
        stretch: Option<(i32, i32)>,
    ) -> Option<RenderItem> {
        use smithay::backend::allocator::Buffer;
        use smithay::wayland::dmabuf::get_dmabuf;
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

        let dmabuf = get_dmabuf(buffer).ok()?;
        let fd = dmabuf.handles().next()?;
        let fourcc = dmabuf.format().code as u32;
        let modifier: u64 = dmabuf.format().modifier.into();
        let width = dmabuf.width() as i32;
        let height = dmabuf.height() as i32;
        let scale = Self::effective_render_scale(wl_surface, width, height, logical);
        let stride = dmabuf.strides().next()?;
        let offset = dmabuf.offsets().next().unwrap_or(0);

        let duped = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD, 0) };
        if duped < 0 {
            log::warn!("dmabuf dup failed fd={}", fd.as_raw_fd());
            return None;
        }
        unsafe { libc::fcntl(duped, libc::F_SETFD, libc::FD_CLOEXEC); }
        let owned_fd = unsafe { OwnedFd::from_raw_fd(duped) };

        log::debug!(
            "dmabuf render_item created fd={} fourcc=0x{:x} modifier=0x{:x} {}x{} stride={} offset={}",
            owned_fd.as_raw_fd(), fourcc, modifier, width, height, stride, offset
        );

        Some(RenderItem::DmaBuf {
            fd: owned_fd,
            fourcc,
            modifier,
            offset,
            stride,
            width,
            height,
            x,
            y,
            scale,
            is_cursor,
            stretch,
        })
    }

    /// Layer kind of a surface, if it is a layer-shell surface.
    fn layer_kind_of(&self, wl: &WlSurface) -> Option<WlrLayer> {
        for layer in self.layer_shell_state.layer_surfaces() {
            if layer.wl_surface() == wl {
                return Some(layer.with_cached_state(|cached| cached.layer));
            }
        }
        None
    }

    /// LayerWatch state readout: committed/acked size, exclusive zone,
    /// anchor of a layer-shell surface. Measurement only.
    fn layer_watch_info(&self, wl: &WlSurface) -> (String, String, String) {
        for layer in self.layer_shell_state.layer_surfaces() {
            if layer.wl_surface() == wl {
                return layer.with_cached_state(|c| {
                    let size = c
                        .last_acked
                        .as_ref()
                        .and_then(|k| k.state.size)
                        .map(|z| format!("{}x{}", z.w, z.h))
                        .unwrap_or_else(|| "--".to_string());
                    (
                        size,
                        format!("{:?}", c.exclusive_zone),
                        format!("{:?}", c.anchor),
                    )
                });
            }
        }
        ("--".to_string(), "?".to_string(), "?".to_string())
    }

    /// Queue a LayerWatch line when the pushed rect differs from last.
    /// Measurement only; drained (logged) on successful channel send.
    /// `w,h` = pushed quad dims (stretch target or buffer dims).
    #[allow(clippy::too_many_arguments)]
    fn queue_layer_watch(
        &self,
        wl: &WlSurface,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        buf_w: i32,
        buf_h: i32,
        scale: f32,
        key: u64,
        hit: bool,
        path: &'static str,
        pending: &mut Vec<(WlSurface, (i32, i32, i32, i32, i32, i32, u32, u64, bool, &'static str))>,
    ) {
        let entry = (x, y, w, h, buf_w, buf_h, scale.to_bits(), key, hit, path);
        if self.layer_watch.get(wl) != Some(&entry) {
            pending.push((wl.clone(), entry));
        }
    }

    /// Draw one surface's current SHM buffer at an explicit position.
    /// Used for layer-shell surfaces (background pre-pass). Space windows
    /// keep their own loop.
    /// Clamp a layer quad to the logical output bounds. Stale arrange
    /// output (or client self-layout) can exceed them after rotation;
    /// GL would clip mid-primitive. Hit-testing now uses the SAME clamped
    /// rect (see layer_surface_at / layer_origin_for_wl) so pushed ==
    /// visible == touchable, always.
    /// Returns None when fully outside (skip push: invisible anyway).
    /// Healthy rects pass through bit-identical (fast path, no-op).
    /// Logging variant (render path only): hit-testing runs per pointer
    /// motion, so it must use the silent twin below or logcat drowns.
    pub(crate) fn clamp_layer_quad(&self, wl: &WlSurface, x: i32, y: i32, w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
        let (mw, mh) = self.output.current_mode().map(|m| {
            let s = self.output.current_scale().fractional_scale().max(0.1);
            (
                (m.size.w as f64 / s).round() as i32,
                (m.size.h as f64 / s).round() as i32,
            )
        }).unwrap_or((w.max(1), h.max(1)));
        // ClampWatch: fires ONLY on trim/skip (healthy rects silent).
        // Distinguishes "clamp engaged" from "mode object stale" (the
        // latter passes oversized rects with stale-large bounds).
        let out = if x >= mw || y >= mh || x + w <= 0 || y + h <= 0 {
            None
        } else {
            let nx = x.max(0);
            let ny = y.max(0);
            let nw = (x + w).min(mw) - nx;
            let nh = (y + h).min(mh) - ny;
            if nw <= 0 || nh <= 0 {
                None
            } else {
                Some((nx, ny, nw, nh))
            }
        };
        if out.map(|(nx, ny, nw, nh)| (nx, ny, nw, nh) != (x, y, w, h)).unwrap_or(true) {
            log::info!(
                "ClampWatch wl={:?} in={},{}+{}x{} bounds={}x{} out={}",
                wl.id(),
                x,
                y,
                w,
                h,
                mw,
                mh,
                out.map(|(nx, ny, nw, nh)| format!("{},{}+{}x{}", nx, ny, nw, nh))
                    .unwrap_or_else(|| "skip".to_string()),
            );
        }
        out
    }

    /// Silent twin of clamp_layer_quad for the hit path (per-motion:
    /// zero logging). Same math, same bounds — pushed == touchable.
    pub(crate) fn clamp_layer_quad_silent(&self, x: i32, y: i32, w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
        let (mw, mh) = self.output.current_mode().map(|m| {
            let s = self.output.current_scale().fractional_scale().max(0.1);
            (
                (m.size.w as f64 / s).round() as i32,
                (m.size.h as f64 / s).round() as i32,
            )
        }).unwrap_or((w.max(1), h.max(1)));
        if x >= mw || y >= mh || x + w <= 0 || y + h <= 0 {
            None
        } else {
            let nx = x.max(0);
            let ny = y.max(0);
            let nw = (x + w).min(mw) - nx;
            let nh = (y + h).min(mh) - ny;
            if nw <= 0 || nh <= 0 {
                None
            } else {
                Some((nx, ny, nw, nh))
            }
        }
    }

    /// Clamped arranged rect of a layer surface: the exact quad render
    /// pushes (or would push). None = fully off-screen = untouchable.
    pub(crate) fn clamped_layer_rect_for_wl(&self, wl: &WlSurface) -> Option<(i32, i32, i32, i32)> {
        let (x, y, w, h) = self.layer_geometry_for_wl(wl)?;
        if w <= 0 || h <= 0 || !wl.is_alive() {
            return None;
        }
        self.clamp_layer_quad_silent(x, y, w, h)
    }

    /// Slide a popup rect into the usable area (single source of truth for
    /// popup placement: render pass, hit-test, and reconstrain all call
    /// this, so pushed == touchable == constrained by construction).
    /// Unlike clamp_layer_quad (which TRIMS right/bottom overflow, clipping
    /// menu text), this SLIDES the rect left/up to fit whole — the standard
    /// popup-constrain behavior. `ml`/`mt` tolerate transparent shadow
    /// margins on the left/top (callers pass the content offset; 0,0 keeps
    /// the strict behavior). Returns None when the rect cannot fit at all
    /// (oversized) — callers fall back to the legacy trim/skip path.
    pub(crate) fn slide_popup_into_usable(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ml: i32,
        mt: i32,
    ) -> Option<(i32, i32)> {
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        if w <= 0 || h <= 0 || w > uw || h > uh {
            return None;
        }
        let mut nx = x.max(-ml);
        let mut ny = y.max(top - mt);
        if nx + w > uw {
            nx = uw - w;
        }
        if ny + h > top + uh {
            ny = top + uh - h;
        }
        // Re-clamp lower bounds after sliding (uw-w >= 0 and top+uh-h >=
        // top hold here since the rect fits, so this only guards rounding).
        nx = nx.max(-ml);
        ny = ny.max(top - mt);
        Some((nx, ny))
    }

    /// Visual-only nested-submenu alignment (Wayland-only, never X11).
    /// Returns an absolute-pixel shift added to the pushed surface origin
    /// AND the hit rect alike (render == hit by construction: both call
    /// sites pass identical arguments). Depth>=2 only (the declared
    /// parent is another popup, not the loop root); depth-1 and
    /// right-hand submenus return (0,0) — the right side is sacred.
    /// Left-flip gap (loc.x<0 with overlap<2) shifts right to a 2px
    /// overlap, mirroring the healthy right side; a tiny vertical error
    /// (|loc.y-anchor.y|<=3) snaps to the anchor row.
    /// `parent_shifts` is the per-pass map of already-resolved TOTAL shifts
    /// (own surface -> adopted shift), filled root-first so a nested popup
    /// finds its direct parent there; missing entries (depth-1 parents,
    /// other roots, exotic branching) safely default to (0,0), i.e. the
    /// pre-composition behavior. Pure read (&self): no Maps mutated, no
    /// configure sent, so no client reposition storm is possible.
    /// Screen-first stepwise fallback on the content rect (what the eye
    /// sees): total (own+parent), then own alone, then (0,0).
    pub(crate) fn submenu_visual_shift(
        &self,
        popup: &PopupKind,
        loop_parent: &WlSurface,
        loc: Point<i32, Logical>,
        child_w: i32,
        child_h: i32,
        surf_x: i32,
        surf_y: i32,
        content_x: i32,
        content_y: i32,
        parent_shifts: &std::collections::HashMap<WlSurface, (i32, i32)>,
    ) -> (i32, i32) {
        if child_w <= 0 || child_h <= 0 {
            return (0, 0);
        }
        let ps = match popup {
            PopupKind::Xdg(ps) => ps,
            _ => return (0, 0),
        };
        let decl_parent = match ps.get_parent_surface() {
            Some(p) => p,
            None => return (0, 0),
        };
        if &decl_parent == loop_parent {
            return (0, 0);
        }
        let parent_w = match self.popups.find_popup(&decl_parent) {
            Some(k) => k.geometry().size.w,
            None => return (0, 0),
        };
        if parent_w <= 0 {
            return (0, 0);
        }
        let anchor_y: i32 = ps.with_pending_state(|st| st.positioner.anchor_rect.loc.y);
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        // Inherit the direct parent's adopted TOTAL shift (drawn vs
        // protocol) so grandchildren anchor to the DRAWN parent row.
        // Absent (depth-1, other roots) means no inheritance.
        let psh = parent_shifts.get(&decl_parent).copied().unwrap_or((0, 0));
        let fits = |sx: i32, sy: i32| {
            let cx = surf_x + sx + content_x;
            let cy = surf_y + sy + content_y;
            cx >= 0 && cx + child_w <= uw && cy >= top && cy + child_h <= top + uh
        };
        let mut own_sx = 0;
        let mut own_sy = 0;
        // Left side only: close gaps to a 2px overlap (mirror of right).
        if loc.x < 0 {
            let overlap = loc.x + child_w;
            if overlap < 2 {
                own_sx = 2 - overlap;
            }
        }
        // Vertical: snap tiny errors to the anchor row (tall slid menus
        // that were pushed far to stay on screen are untouched).
        let dy = loc.y - anchor_y;
        if dy.abs() <= 3 && dy != 0 {
            own_sy = -dy;
        }
        let total = (own_sx + psh.0, own_sy + psh.1);
        if total == (0, 0) || fits(total.0, total.1) {
            return total;
        }
        let own = (own_sx, own_sy);
        if own == (0, 0) || fits(own.0, own.1) {
            return own;
        }
        (0, 0)
    }

    // ── STG/INV staged pipeline (DIAG-ONLY, wip-popup-diag branch) ──
    // Zero behavior by construction: every helper below only READS and
    // logs. All STG lines are fingerprint-gated (printed on change of the
    // visible fields); INV lines use warn! and print ONLY on violation
    // (read those first). No struct fields added: all state lives in
    // function-local thread_locals. Debug asserts are intentionally NOT
    // used (release builds strip them); violations surface as INV warns.

    /// Current staged-diag frame (driven by render_all's counter).
    /// Single shared slot with stg_frame_set below (same thread_local).
    pub(crate) fn stg_frame() -> u64 {
        Self::stg_frame_slot(None)
    }

    /// Drive the staged-diag frame (call once per render_all).
    fn stg_frame_set(frame: u64) {
        Self::stg_frame_slot(Some(frame));
    }

    /// Single shared frame slot (set and get land here).
    fn stg_frame_slot(set: Option<u64>) -> u64 {
        thread_local! { static SLOT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }
        SLOT.with(|f| {
            if let Some(v) = set {
                f.set(v);
            }
            f.get()
        })
    }

    /// Change-gated debug line: compares the FRAMELESS fingerprint `fp`
    /// and logs `line` (which carries the frame) only on change. The
    /// frame must NEVER be part of the fingerprint, or nothing is ever
    /// gated (every frame differs) and the log drowns.
    pub(crate) fn stg_emit(key: String, fp: String, line: String) {
        thread_local! { static FP: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new()); }
        FP.with(|m| {
            let mut m = m.borrow_mut();
            if m.get(&key) != Some(&fp) {
                m.insert(key, fp);
                log::debug!("{}", line);
            }
        });
    }

    /// INV violation line (DIAG-ONLY): counted per rule and warned.
    /// Read the counters first; per-surface details follow in STG lines.
    pub(crate) fn stg_inv(rule: &'static str, body: String) {
        let n = match Self::stg_inv_slot(StgInvOp::Bump(rule)) {
            StgInvOut::Count(n) => n,
            StgInvOut::Table(_) => 0,
        };
        log::warn!("PopupDiag: INV={} #{} {}", rule, n, body);
    }

    /// Periodic heartbeat (DIAG-ONLY): INV counters per rule. Call at a
    /// slow cadence (render_all's periodic summary); zero behavior.
    pub(crate) fn stg_heartbeat() {
        if let StgInvOut::Table(counts) = Self::stg_inv_slot(StgInvOp::Snapshot) {
            let mut parts: Vec<String> = counts
                .iter()
                .map(|(r, n)| format!("{}={}", r, n))
                .collect();
            parts.sort();
            log::warn!(
                "PopupDiag: INV-heartbeat frame={} {}",
                Self::stg_frame(),
                if parts.is_empty() {
                    "clean".to_string()
                } else {
                    parts.join(" ")
                }
            );
        }
    }

    /// Shared INV counter slot: bump and snapshot land on ONE thread_local
    /// (separate statics per function would silently diverge — same trap
    /// as frame/journal, fixed here by construction).
    fn stg_inv_slot(op: StgInvOp) -> StgInvOut {
        thread_local! { static C: std::cell::RefCell<std::collections::HashMap<&'static str, u64>> = std::cell::RefCell::new(std::collections::HashMap::new()); }
        C.with(|m| {
            let mut m = m.borrow_mut();
            match op {
                StgInvOp::Bump(rule) => {
                    let n = m.get(rule).copied().unwrap_or(0) + 1;
                    m.insert(rule, n);
                    StgInvOut::Count(n)
                }
                StgInvOp::Snapshot => {
                    StgInvOut::Table(m.iter().map(|(r, n)| (*r, *n)).collect())
                }
            }
        })
    }

    /// Unified push record (DIAG-ONLY): STG=push line per pushed item
    /// (dst/buf/scale/z/source), I2 check (dst beyond buf only — shadow
    /// margins legitimately make buf LARGER, so buf>dst never warns),
    /// and an I5 z-order record when `parent` is Some. `dst` is the pushed
    /// quad, `buf` the committed buffer dims (use (-1,-1) when unknown:
    /// I2 skips). `i6` carries parent-pushed + loc + contents for the I6
    /// composition check (None skips it). The tuple carries the ADOPTED
    /// visual shift as its 5th element, so an intentional nested-submenu
    /// shift never trips the rule — only a real divergence warns.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stg_push_diag(
        pass: &'static str,
        wl: &WlSurface,
        parent: Option<WlSurface>,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
        buf_w: i32,
        buf_h: i32,
        scale: f32,
        z: usize,
        i6: Option<((i32, i32, i32, i32), (i32, i32), (i32, i32), (i32, i32), (i32, i32))>,
    ) {
        let frame = Self::stg_frame();
        let s = if scale.is_finite() && scale > 0.0 { scale } else { -1.0 };
        Self::stg_emit(
            format!("push:{:?}", wl.id()),
            format!(
                "id={:?} pass={} dst=({},{})+{}x{} buf={}x{} scale={:.3} z={}",
                wl.id(), pass, dst_x, dst_y, dst_w, dst_h, buf_w, buf_h, s, z
            ),
            format!(
                "PopupDiag: STG=push frame={} id={:?} pass={} dst=({},{})+{}x{} buf={}x{} scale={:.3} z={}",
                frame, wl.id(), pass, dst_x, dst_y, dst_w, dst_h, buf_w, buf_h, s, z
            ),
        );
        // I2 (redefined): warn ONLY when dst extends BEYOND buf (drawing
        // outside the committed buffer — always a bug). buf LARGER than
        // dst is the normal shadow-margin case and never warns.
        if buf_w > 0 && buf_h > 0 && (dst_w > buf_w || dst_h > buf_h) {
            Self::stg_inv(
                "I2",
                format!(
                    "frame={} id={:?} pass={} dst={}x{} buf={}x{} scale={:.3}",
                    frame, wl.id(), pass, dst_w, dst_h, buf_w, buf_h, s
                ),
            );
        }
        // I6: pushed == parent.pushed + content_parent + loc - content_child
        // + adopted visual shift. Any residual != is a real composition bug
        // (the intentional nested-submenu shift is already accounted for).
        if let Some(((ppx, ppy, _ppw, _pph), (locx, locy), (ccpx, ccpy), (ccx, ccy), (shx, shy))) =
            i6
        {
            let ex = ppx + ccpx + locx - ccx + shx;
            let ey = ppy + ccpy + locy - ccy + shy;
            if ex != dst_x || ey != dst_y {
                Self::stg_inv(
                    "I6",
                    format!(
                        "frame={} id={:?} pass={} pushed=({},{}) expect=({},{}) pparent=({},{}) loc=({},{}) ccP=({},{}) ccC=({},{}) shift=({},{})",
                        frame, wl.id(), pass, dst_x, dst_y, ex, ey,
                        ppx, ppy, locx, locy, ccpx, ccpy, ccx, ccy, shx, shy
                    ),
                );
            }
        }
        // I5 record (verified at frame end): child must paint after parent.
        if let Some(p) = parent {
            Self::stg_zjournal_push(
                frame,
                format!("{:?}", wl.id()),
                format!("{:?}", p.id()),
                z,
            );
        }
    }

    /// Shared I5 z-order journal: ONE thread_local slot for push + drain
    /// (separate statics per function would silently diverge — the same
    /// trap as split frame counters, fixed here by construction).
    fn stg_zjournal_push(frame: u64, child: String, parent: String, z: usize) {
        Self::stg_zjournal(StgZop::Push(frame, child, parent, z));
    }

    /// Drain this frame's journal entries (drops older frames).
    fn stg_zjournal_drain(frame: u64) -> Vec<(String, String, usize)> {
        Self::stg_zjournal(StgZop::Drain(frame))
    }

    /// Single journal slot (push and drain land here).
    fn stg_zjournal(op: StgZop) -> Vec<(String, String, usize)> {
        thread_local! { static ZREC: std::cell::RefCell<Vec<(u64, String, String, usize)>> = const { std::cell::RefCell::new(Vec::new()) }; }
        ZREC.with(|v| {
            let mut v = v.borrow_mut();
            match op {
                StgZop::Push(f, c, p, z) => {
                    v.push((f, c, p, z));
                    Vec::new()
                }
                StgZop::Drain(f) => {
                    let mut out = Vec::new();
                    for (ff, c, p, z) in v.iter() {
                        if *ff == f {
                            out.push((c.clone(), p.clone(), *z));
                        }
                    }
                    v.retain(|(ff, _, _, _)| *ff > f);
                    out
                }
            }
        })
    }

    /// Scale + source classification (DIAG-ONLY companion, zero behavior:
    /// the VALUE always comes from effective_render_scale untouched).
    /// Emits STG=scale (change-gated) and INV=I1 (scale != output).
    pub(crate) fn effective_scale_diag(
        &self,
        wl: &WlSurface,
        buf_w: i32,
        buf_h: i32,
        logical: Option<(i32, i32)>,
    ) -> (f32, &'static str) {
        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        use smithay::wayland::fractional_scale::FractionalScaleStateUserData;
        let scale = Self::effective_render_scale(wl, buf_w, buf_h, logical);
        let out = self.output.current_scale().fractional_scale();
        let proto_valid: bool = with_states(wl, |states| {
            states
                .data_map
                .get::<FractionalScaleStateUserData>()
                .and_then(|v| v.borrow().preferred_scale())
                .map(|s| s.is_finite() && s > 0.0 && s <= 16.0)
                .unwrap_or(false)
        });
        let buf_scale: i32 = with_states(wl, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            attrs.current().buffer_scale.max(1)
        });
        let src: &'static str = if proto_valid {
            "protocol"
        } else if (scale - buf_scale as f32).abs() < 0.001 {
            "buffer_scale"
        } else {
            "derived"
        };
        Self::stg_emit(
            format!("scale:{:?}", wl.id()),
            format!(
                "id={:?} out={:.4} final={:.4} src={} buf={}x{} logical={:?}",
                wl.id(), out, scale, src, buf_w, buf_h, logical
            ),
            format!(
                "PopupDiag: STG=scale frame={} id={:?} out={:.4} final={:.4} src={} buf={}x{} logical={:?}",
                Self::stg_frame(), wl.id(), out, scale, src, buf_w, buf_h, logical
            ),
        );
        // I1: final scale must equal output scale (epsilon 0.02).
        if (scale - out as f32).abs() > 0.02 {
            Self::stg_inv(
                "I1",
                format!(
                    "frame={} id={:?} final={:.4} out={:.4} src={}",
                    Self::stg_frame(), wl.id(), scale, out, src
                ),
            );
        }
        (scale, src)
    }

    /// End-of-frame staged verification (DIAG-ONLY): I4 duplicate-quad
    /// scan over the built list + I5 z-order check over this frame's
    /// push records. Call once per render_all, before send.
    pub(crate) fn stg_frame_verify(
        &self,
        render_list: &[crate::android::backend::smithay_backend::RenderItem],
    ) {
        use crate::android::backend::smithay_backend::RenderItem;
        let frame = Self::stg_frame();
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        // I4: the same partial quad drawn twice (the L1-double-draw bug
        // shape). Fullscreen-covering quads are legitimate overdraw
        // (opaque background under a fullscreen window) and are skipped.
        {
            let mut seen: std::collections::HashMap<(i32, i32, i32, i32), usize> =
                std::collections::HashMap::new();
            for item in render_list {
                let (x, y, w, h) = match item {
                    RenderItem::Shm { x, y, width, height, .. } => (*x, *y, *width, *height),
                    RenderItem::DmaBuf { x, y, width, height, .. } => (*x, *y, *width, *height),
                    RenderItem::EvictTexture(_) => continue,
                };
                if item.is_cursor() {
                    continue;
                }
                let covers_all = x <= 0 && y <= top && w >= uw && h >= top + uh;
                if covers_all {
                    continue;
                }
                let n = seen.entry((x, y, w, h)).or_insert(0);
                *n += 1;
                if *n == 2 {
                    Self::stg_inv(
                        "I4",
                        format!("frame={} dup_quad=({},{})+{}x{}", frame, x, y, w, h),
                    );
                }
            }
        }
        // I5: every recorded child must paint strictly after its parent.
        // (Parents without their own record — layers/windows — are
        // skipped: nothing to compare against.)
        {
            let recs = Self::stg_zjournal_drain(frame);
            let mut zmap: std::collections::HashMap<&str, usize> =
                std::collections::HashMap::new();
            for (c, _, z) in recs.iter() {
                zmap.entry(c.as_str()).or_insert(*z);
                zmap.insert(c.as_str(), *z);
            }
            for (c, p, z) in recs.iter() {
                if let Some(pz) = zmap.get(p.as_str()) {
                    if *z <= *pz {
                        Self::stg_inv(
                            "I5",
                            format!(
                                "frame={} child={} z={} parent={} z={}",
                                frame, c, z, p, pz
                            ),
                        );
                    }
                }
            }
        }
    }

    fn blit_layer_surface(
        render_list: &mut Vec<crate::android::backend::smithay_backend::RenderItem>,
        wl_surface: &WlSurface,
        x: i32,
        y: i32,
        // Stretch target (arranged layer geometry). The committed buffer
        // may still have pre-swap dimensions; drawing it stretched to the
        // arranged quad (instead of clipping to buffer size) eliminates
        // shrink/shift visuals during the transition. None = buffer dims.
        target: Option<(i32, i32)>,
        cache_key: u64,
        already_sent: bool,
        newly_sent: &mut Vec<(WlSurface, u64)>,
        // LayerWatch out-param (buf w/h + scale actually used). Set at
        // both push sites; left None when nothing pushed. Callers combine
        // it with pushed x/y/dims they already own. Zero behavior change.
        watch_out: &mut Option<(i32, i32, f32)>,
    ) {
        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        use smithay::wayland::shm::with_buffer_contents;
        let buffer_info = Self::get_surface_buffer(wl_surface);
        let surface_scale = with_states(wl_surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            attrs.current().buffer_scale.max(1)
        }) as f32;
        if let Some(buffer) = buffer_info {
            let is_shm = buffer
                .data::<smithay::wayland::shm::ShmBufferUserData>()
                .is_some();
            if !is_shm {
                // Dmabuf layers (e.g. hardware-composited panels) render
                // through the dmabuf path instead of vanishing. No texture
                // cache for dmabuf (per-frame import), stretch applies.
                let stretch = match target {
                    Some((tw, th)) if tw > 0 && th > 0 => Some((tw, th)),
                    _ => None,
                };
                if let Some(item) =
                    Self::try_get_dmabuf_render_item(&buffer, wl_surface, x, y, None, false, stretch)
                {
                    *watch_out = Some((-1, -1, surface_scale));
                    render_list.push(item);
                }
                return;
            }
            let _ = with_buffer_contents(&buffer, |ptr, len, info| {
                let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                    return;
                };
                let width = info.width as i32;
                let height = info.height as i32;
                let stride = info.stride as usize;
                let offset = info.offset as usize;
                // Cache hit: skip the CPU row-copy entirely; the GL thread
                // rebinds the uploaded texture from the key.
                *watch_out = Some((width, height, surface_scale));
                let mut pixels = Vec::new();
                if !already_sent {
                    if let Some(copied) =
                        Self::copy_shm_rows_checked(slice, width, height, stride, offset)
                    {
                        pixels = copied;
                    }
                }
                if !pixels.is_empty() || already_sent {
                    let opaque = !matches!(
                        info.format,
                        smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
                    );
                    if !already_sent {
                        newly_sent.push((wl_surface.clone(), cache_key));
                    }
                    // Quad extents follow the arranged geometry when given:
                    // the buffer is sampled (stretched) to fill it. Buffer
                    // dims stay on the item for scale math; stretch carries
                    // the arranged target.
                    let stretch = match target {
                        Some((tw, th)) if tw > 0 && th > 0 => Some((tw, th)),
                        _ => None,
                    };
                    render_list.push(
                        crate::android::backend::smithay_backend::RenderItem::Shm {
                            pixels,
                            x,
                            y,
                            width,
                            height,
                            scale: surface_scale,
                            is_cursor: false,
                            opaque,
                            cache: cache_key,
                            stretch,
                            damage: None,
                        },
                    );
                    log::debug!(
                        "PUSHPATH path=layer wl={:?} pos={},{} size={}x{}",
                        wl_surface.id(), x, y, width, height
                    );
                    // I10 (DIAG-ONLY): opaque=true on Argb8888 would paint
                    // over content below. (STG=push for blit clients is
                    // logged by the callers, which own z-index + parent.)
                    if opaque
                        && matches!(
                            info.format,
                            smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888
                        )
                    {
                        Self::stg_inv(
                            "I10",
                            format!(
                                "frame={} id={:?} pass=blit opaque-Argb8888",
                                Self::stg_frame(),
                                wl_surface.id()
                            ),
                        );
                    }
                }
            });
        }
    }

    /// Snapshot texture-cache keys for every known surface. Called once
    /// at render_all top so item loops (which borrow space/maps) never
    /// need &mut self. Key = (dense surface id << 32) | commit seq;
    /// surfaces that never committed get key 0 (bypass caching).
    fn snapshot_tex_keys(&mut self, wls: Vec<WlSurface>) -> HashMap<WlSurface, u64> {
        let mut out = HashMap::with_capacity(wls.len());
        for wl in wls {
            let idx = match self.tex_surface_id.get(&wl).copied() {
                Some(i) => i,
                None => {
                    let i = self.tex_id_next;
                    self.tex_id_next = i.wrapping_add(1).max(1);
                    self.tex_surface_id.insert(wl.clone(), i);
                    i
                }
            };
            let seq = self.commit_seq.get(&wl).copied().unwrap_or(0);
            out.insert(wl, ((idx as u64) << 32) | (seq & 0xFFFF_FFFF));
        }
        out
    }

    /// Drop a surface's cached texture on the GL thread (destroy paths).
    /// Also forgets upload/seq state so a same-key resend re-uploads.
    /// The evict is QUEUED, not sent: a dropped Evict singleton would leak
    /// its texture permanently, ratcheting the cache toward refusal. The
    /// queue drains into each render vec head and is restored on failed
    /// send, so delivery is eventually guaranteed in FIFO order.
    pub(crate) fn evict_texture(&mut self, wl: &WlSurface) {
        self.tex_sent_key.remove(wl);
        self.commit_seq.remove(wl);
        self.surface_damage.remove(wl);
        self.surface_upload_buf.remove(wl);
        if let Some(idx) = self.tex_surface_id.remove(wl) {
            if !self.pending_evicts.contains(&idx) {
                self.pending_evicts.push(idx);
            }
        }
    }

    /// Arm the async theme loader: result channel + server-side loopback
    /// client handle (both stored; pixel reads stay on this thread).
    /// The loader thread runs concurrent with the pump loop, so `bind()`
    /// never blocks on client roundtrips (a roundtrip inside `bind()`
    /// deadlocks startup: the server only dispatches after `bind()`
    /// returns).
    #[cfg(feature = "smithay_android")]
    pub(crate) fn set_cursor_theme_loader(
        &mut self,
        rx: crossbeam_channel::Receiver<Option<ThemeReady>>,
        client: Client,
    ) {
        self.cursor_theme_rx = Some(rx);
        self.cursor_theme_client = Some(client);
    }

    /// Non-blocking harvest of the loader result. Called on the render
    /// path before themed lookup; first delivery (or disconnect) retires
    /// the channel. Assembles the manager (eager pixel decode) on this
    /// thread from the delivered theme + stored handles.
    #[cfg(feature = "smithay_android")]
    fn poll_cursor_theme(&mut self) {
        if self.cursor_theme.is_some() {
            self.cursor_theme_rx = None;
            return;
        }
        let rx = match self.cursor_theme_rx.as_ref() {
            Some(r) => r,
            None => return,
        };
        let ready = match rx.try_recv() {
            Ok(r) => r,
            Err(crossbeam_channel::TryRecvError::Empty) => return,
            Err(crossbeam_channel::TryRecvError::Disconnected) => None,
        };
        self.cursor_theme_rx = None;
        let (ready, client) = match (ready, self.cursor_theme_client.take()) {
            (Some(r), Some(c)) => (r, c),
            (ready, _) => {
                if ready.is_some() {
                    log::warn!(
                        "CursorTheme: delivery without stored client; procedural fallback stays"
                    );
                }
                return;
            }
        };
        match CursorThemeManager::assemble(ready, client, self.display_handle.clone()) {
            Some(mgr) => {
                log::info!("CursorTheme: async theme installed for Named cursors");
                self.cursor_theme = Some(mgr);
            }
            None => {
                log::warn!("CursorTheme: assembly failed; procedural fallback stays");
            }
        }
    }

    pub(crate) fn render_all(&mut self) {
        if !engine_timing::is_rendering_active() {
            return;
        }

        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        use smithay::wayland::shm::with_buffer_contents;

        let mut render_list: Vec<crate::android::backend::smithay_backend::RenderItem> = Vec::new();
        // Texture-cache frame setup: snapshot (surface -> cache key) once
        // so item loops (which borrow space/maps) never need &mut self.
        // newly_sent collects first-time uploads; applied at the end so
        // the next frame sends empty pixels (no CPU copy, no GPU upload).
        let mut key_wls: Vec<WlSurface> = Vec::new();
        key_wls.extend(self.wl_to_window.keys().cloned());
        key_wls.extend(self.unmanaged_surfaces.iter().cloned());
        key_wls.extend(self.desktop_layers.keys().cloned());
        if let Some(ref cs) = self.cursor_status {
            if let CursorImageStatus::Surface(wl) = cs {
                key_wls.push(wl.clone());
            }
        }
        if let Some(lock_wl) = self.lock_surface.as_ref().map(|l| l.wl_surface().clone()) {
            key_wls.push(lock_wl);
        }
        // Subsurface trees of window roots need cache keys too: they upload
        // as independent items inside their parent's slot (bar/shadow).
        {
            use smithay::wayland::compositor::{with_surface_tree_upward, TraversalAction};
            let roots: Vec<WlSurface> = self.wl_to_window.keys().cloned().collect();
            for root in &roots {
                with_surface_tree_upward(
                    root,
                    (),
                    |_, _, _| TraversalAction::DoChildren(()),
                    |wl, _, _| {
                        if wl != root {
                            key_wls.push(wl.clone());
                        }
                    },
                    |_, _, _| true,
                );
            }
        }
        // Subsurface rects are rebuilt below every render; stale entries
        // (closed windows) must not linger for hit-testing.
        self.subsurface_rects.clear();
        let frame_keys = self.snapshot_tex_keys(key_wls);
        let mut newly_sent: Vec<(WlSurface, u64)> = Vec::new();
        // RenderWatch pending (x, y, w, h, scale bits, cache key, hit):
        // drained into render_watch only on successful channel send.
        let mut watch_pending: Vec<(WlSurface, (i32, i32, i32, i32, u32, u64, bool))> =
            Vec::new();
        // LayerWatch pending (x, y, w, h, buf w/h, scale bits, cache key,
        // hit): drained into layer_watch only on successful channel send.
        let mut layer_pending: Vec<(WlSurface, (i32, i32, i32, i32, i32, i32, u32, u64, bool, &'static str))> =
            Vec::new();
        // Immutable snapshot of last-uploaded keys for already-sent checks
        // inside the borrowing loops below.
        let sent_keys = self.tex_sent_key.clone();
        let elem_count = self.space.elements().count();
        let unmanaged_count = self.unmanaged_surfaces.len();

        static RENDER_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let frame = RENDER_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let log_this = frame < 5 || frame % 600 == 0;
        // STG pipeline frame drive (DIAG-ONLY; read by all staged lines).
        Self::stg_frame_set(frame);

        if log_this {
            log::info!(
                "render_all #{}: {} space elements, {} unmanaged surfaces, {}",
                frame,
                elem_count,
                unmanaged_count,
                self.output
                    .current_mode()
                    .map(|m| format!("{}x{}", m.size.w, m.size.h))
                    .unwrap_or("none".into())
            );
            // STG heartbeat (DIAG-ONLY): INV counters per rule at the same
            // slow cadence, so a quiet log still proves the rules ran.
            Self::stg_heartbeat();
        }

        // Background + Bottom layers first via LayerMap order (single
        // source of truth). Top/Overlay stay above in the unmanaged pass.
        {
            let map = layer_map_for_output(&self.output);
            use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;
            for layer in map
                .layers_on(WlrLayer::Background)
                .chain(map.layers_on(WlrLayer::Bottom))
            {
                let wl = layer.wl_surface().clone();
                if let Some(geo) = map.layer_geometry(layer) {
                    let key = frame_keys.get(&wl).copied().unwrap_or(0);
                    let already = key != 0 && sent_keys.get(&wl) == Some(&key);
                    // Clamp arranged rect to logical bounds (stale arrange
                    // can exceed after rotation); skip fully-off-screen.
                    let Some((qx, qy, qw, qh)) = self.clamp_layer_quad(&wl, geo.loc.x, geo.loc.y, geo.size.w, geo.size.h) else {
                        continue;
                    };
                    let mut watch = None;
                    Self::blit_layer_surface(&mut render_list, &wl, qx, qy, Some((qw, qh)), key, already, &mut newly_sent, &mut watch);
                    // Pushed quad == clamped arranged target (stretch path).
                    if let Some((bw, bh, sc)) = watch {
                        self.queue_layer_watch(&wl, qx, qy, qw, qh, bw, bh, sc, key, already, "blit", &mut layer_pending);
                        // STG=push for background layers (DIAG-ONLY). dst is
                        // the arranged quad; buf the committed buffer.
                        let z = render_list.len().saturating_sub(1);
                        Self::stg_push_diag(
                            "layer-bg", &wl, None,
                            qx, qy, qw, qh, bw, bh, sc, z, None,
                        );
                    }
                }
            }
        }

        // P0: snapshot elements first so the render loop below holds no
        // `space` borrow and may use &mut self (damage upload planner).
        // Same thread, no interleaving: identical set, zero behavior change.
        let win_elems: Vec<WindowElement> = self.space.elements().cloned().collect();
        // RSEQ (DIAG-ONLY): push-order ids across BOTH popup passes
        // (space first, then layer). Entry `<child><-<parent>:<src>` with
        // src = window|layer — the attribution that settles whether a
        // duplicated popup is pushed from two passes or one tree twice.
        // Locals only — no struct fields, no behavior change.
        let mut rseq: Vec<String> = Vec::new();
        let mut popm_emitted = false;
        for (idx, elem) in win_elems.iter().enumerate() {
            if let Some(wl_surface) = elem.0.wl_surface() {
                let wl_surface = wl_surface.as_ref();

                let loc = self
                    .space
                    .element_location(elem)
                    .unwrap_or(Point::from((0, 0)));
                let buffer_info = Self::get_surface_buffer(wl_surface);

                // Endpoint-S draw origin: the surface (with CSD shadows)
                // is drawn at loc − geometry.loc, i.e. exactly where
                // hit-testing (bbox/input via render_location) and
                // forwarding (surface_origin_of) already address it.
                // Previously drawn at raw loc: visuals sat +G right/down
                // of every hit/forward computation on CSD windows
                // (26px dead strips + shifted client coords), while all
                // locked logic (R-forwarding, zones on L) was already
                // correct for this frame. G=(0,0) windows (all X11, SSD
                // bar, layers) are bit-identical: draw == loc.
                let (gx, gy) = self
                    .wl_to_window
                    .get(wl_surface)
                    .map(|w| {
                        let g = w.geometry().loc;
                        (g.x, g.y)
                    })
                    .unwrap_or((0, 0));
                let draw_x = loc.x - gx;
                let draw_y = loc.y - gy;

                // Logical size the client rendered for: acked xdg configure
                // first, else last X11 configure rect. None falls back to
                // integer buffer_scale inside effective_render_scale.
                let logical: Option<(i32, i32)> = elem
                    .0
                    .toplevel()
                    .and_then(|t| {
                        t.with_committed_state(|s| {
                            s.and_then(|st| st.size.map(|z| (z.w, z.h)))
                        })
                    })
                    .or_else(|| {
                        // X11 logical size: FRESH client geometry first.
                        // window.geometry() tracks every x11.configure send
                        // synchronously (incl. per-motion drag sends), while
                        // x11_last_configure is only recorded on the
                        // output-mode path — trusting the record froze the
                        // drawn size at a stale vintage after any drag,
                        // permanently diverging drawn vs hit/forward until
                        // an aspect-changing configure tripped the sanity
                        // gate. The record stays as fallback + send-dedup.
                        let fresh = self
                            .wl_to_window
                            .get(wl_surface)
                            .and_then(|w| w.x11_surface())
                            .map(|x| {
                                let s = x.geometry().size;
                                (s.w, s.h)
                            })
                            .filter(|&(w, h)| w > 0 && h > 0);
                        let recorded = self
                            .x11_window_to_surface
                            .iter()
                            .find(|(_, s)| *s == wl_surface)
                            .and_then(|(wid, _)| self.x11_last_configure.get(wid))
                            .map(|r| (r.size.w, r.size.h));
                        if let (Some(f), Some(r)) = (fresh, recorded) {
                            if f != r {
                                log::debug!(
                                    "X11 size drift: geo={}x{} record={}x{} (render trusts geo)",
                                    f.0, f.1, r.0, r.1
                                );
                            }
                        }
                        fresh.or(recorded)
                    });

                if let Some(buffer) = buffer_info {
                    // SSD titlebar (above geometry, labwc-style top margin):
                    // generated bar + buttons for eligible X11 windows only.
                    // Client pixels untouched, so render/hit stay aligned.
                    // dmabuf content can't be corner-clipped on CPU, so its
                    // bar stays square to match (no half-rounded mismatch).
                    let bar_square = buffer
                        .data::<smithay::wayland::shm::ShmBufferUserData>()
                        .is_none();
                    if self.ssd_eligible_window(wl_surface) {
                        if let Some(window) = self.wl_to_window.get(wl_surface) {
                            let gs = window.geometry().size;
                            let scale = self
                                .output
                                .current_scale()
                                .fractional_scale()
                                .max(0.1);
                            let title_h = self.ssd_bar_height();
                            // Q1 (crescent gap): single width source — the
                            // committed logical size the content quad uses,
                            // geometry size only as fallback. gs.w != lw on
                            // X11 pending resizes caused the right-edge gap.
                            let bar_w = logical
                                .map(|(lw, _)| lw)
                                .filter(|&lw| lw > 0)
                                .unwrap_or(gs.w);
                            if bar_w > 0 && title_h > 0 {
                                // Themed bar (theme pieces + buttons) when a
                                // guest theme loaded, else the procedural bar.
                                // State mirrors the hit path: focused=active,
                                // maximized swaps Max for the restore icon,
                                // armed button selects the pressed variant.
                                let active =
                                    self.focused_surface.as_ref() == Some(wl_surface);
                                let maximized =
                                    self.maximize_restore.contains_key(wl_surface);
                                let pressed = match self.ssd_armed {
                                    Some((_, ref w, z)) if w == wl_surface => {
                                        z.theme_letter()
                                    }
                                    _ => None,
                                };
                                let (pixels, bw, bh, frame_x) =
                                    if let Some(theme) = self.ssd_theme.as_ref() {
                                        // Frame width covers the side borders:
                                        // the bar spans above them with the
                                        // corner pieces at the outer edges
                                        // (maximized: no sides, bar = client).
                                        let side = if maximized {
                                            0
                                        } else {
                                            theme.side_width()
                                        };
                                        let frame_w = bar_w + 2 * side;
                                        let (px, fw, fh) = theme.bar_pixels(
                                            frame_w, active, maximized, pressed,
                                        );
                                        (px, fw, fh, loc.x - side)
                                    } else {
                                        let (px, pw, ph) = ssd_titlebar_pixels(
                                            bar_w, title_h, !bar_square,
                                        );
                                        (px, pw, ph, loc.x)
                                    };
                                if bw > 0 && bh > 0 && !pixels.is_empty() {
                                    render_list.push(RenderItem::Shm {
                                        pixels,
                                        x: frame_x,
                                        y: loc.y - title_h,
                                        width: bw,
                                        height: bh,
                                        scale: 1.0,
                                        is_cursor: false,
                                        // Blending ON: rounded corners carry
                                        // real alpha (0 outside the arcs).
                                        opaque: false,
                                        cache: 0,
                                        stretch: None,
                                        damage: None,
                                    });
                                    // STG=push for the procedural SSD bar
                                    // (DIAG-ONLY): pixels are generated at
                                    // exactly bw/bh, so scale is 1.0 by
                                    // construction at any output scale.
                                    {
                                        let z = render_list.len().saturating_sub(1);
                                        Self::stg_push_diag(
                                            "ssd-gen", wl_surface, None,
                                            frame_x, loc.y - title_h, bw, bh,
                                            bw, bh, 1.0, z, None,
                                        );
                                    }
                                    // Theme side/bottom borders (skipped when
                                    // maximized, like extents are). Sides abut
                                    // the bar bottom exactly; the bar spans
                                    // above them (frame_x .. frame_x+bw).
                                    if !maximized {
                                        if let Some(theme) = self.ssd_theme.as_ref() {
                                            let ch = gs.h;
                                            if let Some((px, sw, sh)) =
                                                theme.side_strip(ch, active)
                                            {
                                                render_list.push(RenderItem::Shm {
                                                    pixels: px.clone(),
                                                    x: frame_x, y: loc.y,
                                                    width: sw, height: sh,
                                                    scale: 1.0, is_cursor: false,
                                                    opaque: false, cache: 0,
                                                    stretch: None, damage: None,
                                                });
                                                render_list.push(RenderItem::Shm {
                                                    pixels: px,
                                                    x: frame_x + bw - sw, y: loc.y,
                                                    width: sw, height: sh,
                                                    scale: 1.0, is_cursor: false,
                                                    opaque: false, cache: 0,
                                                    stretch: None, damage: None,
                                                });
                                            }
                                            if let Some((px, bww, bhh)) =
                                                theme.bottom_strip(bw, active)
                                            {
                                                render_list.push(RenderItem::Shm {
                                                    pixels: px,
                                                    x: frame_x,
                                                    y: loc.y + ch,
                                                    width: bww, height: bhh,
                                                    scale: 1.0, is_cursor: false,
                                                    opaque: false, cache: 0,
                                                    stretch: None, damage: None,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    let is_shm = !bar_square;
                    if !is_shm {
                        if let Some(item) = Self::try_get_dmabuf_render_item(&buffer, wl_surface, draw_x, draw_y, logical, false, None) {
                            // STG=push for window dmabuf (DIAG-ONLY).
                            {
                                let (ix, iy, iw, ih, isc) = match &item {
                                    RenderItem::Shm { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                    RenderItem::DmaBuf { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                    RenderItem::EvictTexture(_) => (0, 0, -1, -1, -1.0),
                                };
                                let z = render_list.len();
                                Self::stg_push_diag(
                                    "window-dmabuf", wl_surface, None,
                                    ix, iy, iw, ih, iw, ih, isc, z, None,
                                );
                            }
                            render_list.push(item);
                        } else if log_this {
                            log::warn!("  space[{}]: non-SHM and dmabuf read failed", idx);
                        }
                        continue;
                    }
                    // P0-subtree: parent draw pos for the splice below. Set
                    // only where the parent item is pushed.
                    let mut parent_draw: Option<(i32, i32, i32, i32, f32)> = None;
                    match with_buffer_contents(&buffer, |ptr, len, info| {
                        let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                            return;
                        };
                        let width = info.width as i32;
                        let height = info.height as i32;
                        let stride = info.stride as usize;
                        let offset = info.offset as usize;
                        let fmt = format!("{:?}", info.format);

                        // Cache hit: skip the CPU row-copy; GL rebinds.
                        let cache_key = frame_keys.get(wl_surface).copied().unwrap_or(0);
                        let already = cache_key != 0 && sent_keys.get(wl_surface) == Some(&cache_key);
                        // P0 damage: sub-update reuses the live texture key.
                        // SSD clip needs full pixels (mask runs on full frame).
                        let force_full = self.ssd_eligible_window(wl_surface);
                        let (mut send_key, mut damage_box) = (cache_key, None);
                        let mut pixels = Vec::new();
                        if !already {
                            let (k, dmg) = self.plan_upload(
                                wl_surface,
                                buffer.id(),
                                width,
                                height,
                                cache_key,
                                force_full,
                            );
                            send_key = k;
                            damage_box = dmg;
                            if let Some((dx, dy, dw, dh)) = dmg {
                                let t0 = std::time::Instant::now();
                                if let Some(sub) = Self::copy_shm_rows_range(
                                    slice, stride, offset, dx, dy, dy + dh, dw,
                                ) {
                                    pixels = sub;
                                } else if log_this {
                                    log::warn!(
                                        "  space[{}]: SHM sub-copy rejected, hole-then-heal",
                                        idx
                                    );
                                }
                                self.up_cpu_sample("sub", pixels.len(), t0);
                            } else {
                                let t0 = std::time::Instant::now();
                                if let Some(copied) = Self::copy_shm_rows_checked(
                                    slice, width, height, stride, offset,
                                ) {
                                    pixels = copied;
                                } else if log_this {
                                    log::warn!(
                                        "  space[{}]: SHM copy rejected ({}x{} stride={})",
                                        idx, width, height, stride
                                    );
                                }
                                self.up_cpu_sample("full", pixels.len(), t0);
                            }
                        }

                        if log_this {
                            let sample = if pixels.len() >= 8 {
                                format!(
                                    "p0=({},{},{},{}) p1=({},{},{},{})",
                                    pixels[0],
                                    pixels[1],
                                    pixels[2],
                                    pixels[3],
                                    pixels[4],
                                    pixels[5],
                                    pixels[6],
                                    pixels[7]
                                )
                            } else if pixels.len() >= 4 {
                                format!(
                                    "p0=({},{},{},{})",
                                    pixels[0], pixels[1], pixels[2], pixels[3]
                                )
                            } else {
                                "empty".to_string()
                            };
                            log::info!(
                                "  space[{}]: buf={}x{} stride={} offset={} format={} pixels={} loc={},{} draw={},{} slice_len={} sample={}",
                                idx, width, height, stride, offset, fmt, pixels.len(), loc.x, loc.y, draw_x, draw_y, slice.len(), sample,
                            );
                        }

                        if !pixels.is_empty() || already {
                            let mut opaque = !matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888);
                            if !already {
                                newly_sent.push((wl_surface.clone(), send_key));
                                // SSD content clip: round the window's own top
                                // corners to the bar's R so square client pixels
                                // don't poke out behind the rounded bar. Forces
                                // blending for the clipped window (masked alpha
                                // requires it, like the bar itself).
                                // R is converted to BUFFER pixels: the bar's R
                                // is logical, the mask runs on buffer rows, and
                                // at fractional scales they differ (that delta
                                // is exactly the arc-gap artifact).
                                if self.ssd_eligible_window(wl_surface) {
                                    let scale = self
                                        .output
                                        .current_scale()
                                        .fractional_scale()
                                        .max(0.1);
                                    let r_logical = (32.0 * scale).round() / 4.0;
                                    let geo_w = self
                                        .wl_to_window
                                        .get(wl_surface)
                                        .map(|w| w.geometry().size.w)
                                        .unwrap_or(0);
                                    if geo_w > 0 {
                                        let r_buf =
                                            (r_logical * width as f64 / geo_w as f64).max(1.0);
                                        ssd_clip_content_corners(
                                            &mut pixels,
                                            width,
                                            height,
                                            r_buf,
                                        );
                                        opaque = false;
                                    }
                                }
                            }
                            // RenderWatch: the ACTUAL rect pushed to the GL
                            // thread — compare against WinSpace computed
                            // values (draw=L-G, buf dims). Collected here,
                            // logged at successful channel send below (so a
                            // logged line means the GL thread really got it).
                            // STG-Diag: value from the untouched authority;
                            // source classified + I1 inside the wrapper.
                            let (push_scale, _) = self.effective_scale_diag(
                                wl_surface,
                                width,
                                height,
                                logical,
                            );
                            let watch = (
                                draw_x,
                                draw_y,
                                width,
                                height,
                                push_scale.to_bits(),
                                send_key,
                                already,
                            );
                            if self.render_watch.get(wl_surface) != Some(&watch) {
                                watch_pending.push((wl_surface.clone(), watch));
                            }
                            parent_draw = Some((draw_x, draw_y, width, height, push_scale));
                            // Committed Maximized flag (what the client acked),
                            // not the pending request — distinguishes a real
                            // maximized window from a full-size floating one.
                            let is_max = self
                                .wl_to_window
                                .get(wl_surface)
                                .and_then(|w| w.toplevel().cloned())
                                .map(|t| {
                                    t.with_committed_state(|s| {
                                        s.map(|st| {
                                            st.states.contains(
                                                smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized,
                                            )
                                        })
                                        .unwrap_or(false)
                                    })
                                })
                                .unwrap_or(false);
                            render_list.push(RenderItem::Shm { pixels, x: draw_x, y: draw_y, width, height, scale: push_scale, is_cursor: false, opaque, cache: send_key, stretch: None, damage: damage_box });
                            log::debug!(
                                "PUSHPATH path=space wl={:?} pos={},{} size={}x{} maximized={}",
                                wl_surface.id(), draw_x, draw_y, width, height, is_max
                            );
                            // STG=push + I8 + I10 (DIAG-ONLY; zero behavior).
                            {
                                let z = render_list.len().saturating_sub(1);
                                Self::stg_push_diag(
                                    "window", wl_surface, None,
                                    draw_x, draw_y, width, height,
                                    width, height, push_scale, z, None,
                                );
                                // I10: opaque=true on Argb8888 would paint
                                // over content below (cursors excluded by
                                // construction: they bypass this site).
                                if opaque
                                    && matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888)
                                {
                                    Self::stg_inv(
                                        "I10",
                                        format!(
                                            "frame={} id={:?} pass=window opaque-Argb8888",
                                            Self::stg_frame(), wl_surface.id()
                                        ),
                                    );
                                }
                                // I8: content+geometry must fit the buffer.
                                if let Some(w) = self.wl_to_window.get(wl_surface) {
                                    let g = w.geometry();
                                    if g.loc.x + g.size.w > width || g.loc.y + g.size.h > height {
                                        Self::stg_inv(
                                            "I8",
                                            format!(
                                                "frame={} id={:?} pass=window content=({},{})+{}x{} buf={}x{}",
                                                Self::stg_frame(), wl_surface.id(),
                                                g.loc.x, g.loc.y, g.size.w, g.size.h, width, height
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }) {
                        Ok(_) => {}
                        Err(e) => {
                            if log_this {
                                log::warn!(
                                    "  space[{}]: with_buffer_contents failed: {:?}",
                                    idx,
                                    e
                                );
                            }
                        }
                    }
                    // Subsurface tree (libdecor bar/shadow): collect members
                    // in draw order WITHOUT data reads (borrow-safe), then
                    // resolve positions via parent chains and splice below
                    // + above the parent item (which is render_list.last()).
                    // SUBTREE diagnostic: kids = linked children server-side,
                    // members = what the walk visited. kids>0 + members==0
                    // means the walk itself misses them (API misuse); kids==0
                    // means the link isn't established (timing/wrong root).
                    let nkids =
                        smithay::wayland::compositor::get_children(wl_surface).len();
                    if parent_draw.is_some() && nkids > 0 {
                        use smithay::wayland::compositor::{
                            with_surface_tree_upward, TraversalAction,
                        };
                        let mut members: Vec<(WlSurface, bool)> = Vec::new();
                        let mut seen_parent = false;
                        with_surface_tree_upward(
                            wl_surface,
                            (),
                            |_, _, _| TraversalAction::DoChildren(()),
                            |wl, _, _| {
                                if wl == wl_surface {
                                    seen_parent = true;
                                } else {
                                    members.push((wl.clone(), !seen_parent));
                                }
                            },
                            |_, _, _| true,
                        );
                        log::debug!(
                            "SUBTREE wl={:?} kids={} members={}",
                            wl_surface.id(), nkids, members.len()
                        );
                        if !members.is_empty() {
                            let (pdx, pdy, _pw, _ph, pscale) =
                                parent_draw.unwrap();
                            let mut below_items = Vec::new();
                            let mut above_items = Vec::new();
                            let mut seq = 0u32;
                            for (sub, is_below) in &members {
                                // Resolve absolute pos by climbing to the
                                // window root (bounded; skip if detached).
                                let mut ax = pdx;
                                let mut ay = pdy;
                                let mut cur = sub.clone();
                                let mut rooted = false;
                                for _ in 0..16 {
                                    match smithay::wayland::compositor::get_parent(&cur) {
                                        Some(p) => {
                                            let (rx, ry) = Self::subsurface_offset(&cur);
                                            ax += rx;
                                            ay += ry;
                                            cur = p;
                                        }
                                        None => {
                                            rooted = cur == *wl_surface;
                                            break;
                                        }
                                    }
                                }
                                if !rooted {
                                    log::debug!(
                                        "SUBSKIP wl={:?} reason=unrooted",
                                        sub.id()
                                    );
                                    continue;
                                }
                                if Self::get_surface_buffer(sub).is_none() {
                                    log::debug!(
                                        "SUBSKIP wl={:?} reason=no-buffer",
                                        sub.id()
                                    );
                                    continue;
                                }
                                if let Some((item, (rx, ry, rw, rh))) = self.build_subsurface_item(
                                    sub,
                                    ax,
                                    ay,
                                    pscale,
                                    &frame_keys,
                                    &sent_keys,
                                    &mut newly_sent,
                                    log_this,
                                ) {
                                    let above = !*is_below;
                                    self.subsurface_rects.insert(
                                        sub.clone(),
                                        (rx, ry, rw, rh, above, wl_surface.clone(), seq),
                                    );
                                    seq += 1;
                                    if *is_below {
                                        below_items.push(item);
                                    } else {
                                        above_items.push(item);
                                    }
                                } else {
                                    log::debug!(
                                        "SUBSKIP wl={:?} reason=build-fail",
                                        sub.id()
                                    );
                                }
                            }
                            if !below_items.is_empty() || !above_items.is_empty() {
                                if let Some(parent_item) = render_list.pop() {
                                    render_list.extend(below_items);
                                    render_list.push(parent_item);
                                    render_list.extend(above_items);
                                } else {
                                    render_list.extend(below_items);
                                    render_list.extend(above_items);
                                }
                            }
                        }
                    }
                } else if log_this {
                    log::info!("  space[{}]: no buffer yet", idx);
                }

                // Composition pre-pass (root-first): resolve each popup's
                // TOTAL visual shift so grandchildren inherit their drawn
                // parent's shift. Pure reads only; the draw loop below keeps
                // its original order untouched.
                let mut vshift_map: std::collections::HashMap<WlSurface, (i32, i32)> =
                    std::collections::HashMap::new();
                {
                    let pre: Vec<_> = PopupManager::popups_for_surface(wl_surface).collect();
                    // Single origin source for window popups (fix-2): raw loc
                    // from window_frame_geom (already the content corner),
                    // same as hit path (all_popup_rects) and
                    // popup_parent_origin:"window". loc+g double-counts (+G).
                    // Scope: via=window depth-1 only — nested popups resolve
                    // their own origin inside nested_popup_frame via the chain
                    // helper, ignoring this value, so popup-chain stays intact.
                    let (pop_ox, pop_oy) = self
                        .window_frame_geom(wl_surface)
                        .map(|((ox, oy), _)| (ox, oy))
                        .unwrap_or((draw_x, draw_y));
                    for (popup, popup_loc) in pre.into_iter().rev() {
                        let ((ox, oy), tree_loc) = self.nested_popup_frame(
                            &popup,
                            popup_loc,
                            wl_surface,
                            (pop_ox, pop_oy),
                        );
                        let popup_loc = self.constrained_popup_loc(&popup, tree_loc);
                        let content = popup.geometry().loc;
                        let s = popup.geometry().size;
                        let (ax, ay) = (
                            ox + popup_loc.x - content.x,
                            oy + popup_loc.y - content.y,
                        );
                        let total = self.submenu_visual_shift(
                            &popup, wl_surface, popup_loc, s.w, s.h, ax, ay,
                            content.x, content.y, &vshift_map,
                        );
                        vshift_map.insert(popup.wl_surface().clone(), total);
                    }
                }
                // smithay yields child-first; reverse to root-first so
                // submenus paint over parents (mirrors the layer pass).
                let ordered: Vec<_> = PopupManager::popups_for_surface(wl_surface).collect();
                for (popup, popup_loc) in ordered.into_iter().rev() {
                    // Direct-parent frame for nested popups (submenus): the
                    // manager loc is ROOT-accumulated there, so it needs the
                    // direct parent's screen origin + direct-relative loc.
                    // Depth-1 popups pass through untouched.
                    // Popup origin is raw loc (already the content corner,
                    // measured live) — NOT draw (loc-g). Window buffer
                    // itself stays at draw; only this popup frame uses loc.
                    let ((ox, oy), tree_loc) =
                        self.nested_popup_frame(&popup, popup_loc, wl_surface, (loc.x, loc.y));
                    // Same constrained preference as the layer pass: first
                    // frame already slid.
                    let popup_loc = self.constrained_popup_loc(&popup, tree_loc);
                    let popup_surface = popup.wl_surface();
                    // Surface (0,0) = parent content origin + offset - popup
                    // content offset (niri/cosmic-comp pattern), so popups
                    // track hit exactly (drawn==hit).
                    let content = popup.geometry().loc;
                    let mut abs_loc = Point::<i32, Logical>::from((
                        ox + popup_loc.x - content.x,
                        oy + popup_loc.y - content.y,
                    ));
                    // Visual-only nested-submenu alignment (same helper as
                    // the layer pass + hit-test; no protocol change).
                    // Pre-resolved in the composition pre-pass above, so the
                    // draw loop itself stays byte-identical otherwise.
                    // (sdx,sdy) is kept for the shift-aware I6 check below.
                    let (sdx, sdy) = {
                        let s = popup.geometry().size;
                        let (dx, dy) = vshift_map
                            .get(popup.wl_surface())
                            .copied()
                            .unwrap_or((0, 0));
                        // Paranoia: zero-size popups never shift (helper
                        // guarantees this; re-checked: geometry may have
                        // changed between passes only via client commit,
                        // in which case no shift is the safe choice).
                        if s.w > 0 && s.h > 0 {
                            abs_loc.x += dx;
                            abs_loc.y += dy;
                            (dx, dy)
                        } else {
                            (0, 0)
                        }
                    };
                    let buffer_info = Self::get_surface_buffer(popup_surface);

                    let popup_geo = popup.geometry().size;
                    let popup_logical = if popup_geo.w > 0 && popup_geo.h > 0 {
                        Some((popup_geo.w, popup_geo.h))
                    } else {
                        None
                    };
                    // DIAG-ONLY (change-gated, space pass): pushed quad +
                    // actual buffer dims, mirroring the layer pass. Window
                    // popups previously had NO render logging, so draw/hit
                    // could only be compared by pixel forensics.
                    {
                        let mut dims = (0, 0);
                        if let Some(b) = buffer_info.as_ref() {
                            let _ = with_buffer_contents(b, |_, _, info| {
                                dims = (info.width as i32, info.height as i32)
                            });
                        }
                        let pushed = (abs_loc.x, abs_loc.y, popup_geo.w, popup_geo.h);
                        // RSEQ (DIAG-ONLY): space-pass entry with parent+src.
                        rseq.push(format!(
                            "{:?}<-{:?}:window",
                            popup_surface.id(),
                            wl_surface.id()
                        ));
                        if self.popup_push_watch.get(popup_surface) != Some(&pushed) {
                            self.popup_push_watch.insert(popup_surface.clone(), pushed);
                            log::debug!(
                                "PopupDiag: render_push_space id={:?} parent_origin=({},{}) pushed=({},{})+{}x{} buf={}x{}",
                                popup_surface.id(),
                                ox,
                                oy,
                                abs_loc.x,
                                abs_loc.y,
                                popup_geo.w,
                                popup_geo.h,
                                dims.0,
                                dims.1,
                            );
                        }
                    }

                    if let Some(buffer) = buffer_info {
                        if buffer
                            .data::<smithay::wayland::shm::ShmBufferUserData>()
                            .is_none()
                        {
                            if let Some(item) = Self::try_get_dmabuf_render_item(&buffer, popup_surface, abs_loc.x, abs_loc.y, popup_logical, false, None) {
                                // STG=push for dmabuf popups (DIAG-ONLY).
                                {
                                    let (ix, iy, iw, ih, isc) = match &item {
                                        RenderItem::Shm { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                        RenderItem::DmaBuf { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                        RenderItem::EvictTexture(_) => (0, 0, -1, -1, -1.0),
                                    };
                                    let z = render_list.len();
                                    let par = match &popup {
                                        PopupKind::Xdg(ps) => ps.get_parent_surface(),
                                        _ => None,
                                    };
                                    Self::stg_push_diag(
                                        "popup-dmabuf", popup_surface, par,
                                        ix, iy, iw, ih, iw, ih, isc, z, None,
                                    );
                                }
                                render_list.push(item);
                            }
                            continue;
                        }
                        let _ = with_buffer_contents(&buffer, |ptr, len, info| {
                            let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                                return;
                            };
                            let width = info.width as i32;
                            let height = info.height as i32;
                            let stride = info.stride as usize;
                            let offset = info.offset as usize;

                            let Some(pixels) =
                                Self::copy_shm_rows_checked(slice, width, height, stride, offset)
                            else {
                                return;
                            };

                            if !pixels.is_empty() {
                                let opaque = !matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888);
                                render_list.push(RenderItem::Shm { pixels, x: abs_loc.x, y: abs_loc.y, width, height, scale: Self::effective_render_scale(popup_surface, width, height, popup_logical), is_cursor: false, opaque, cache: 0, stretch: None, damage: None });
                            log::debug!(
                                "PUSHPATH path=popup wl={:?} pos={},{} size={}x{}",
                                popup_surface.id(), abs_loc.x, abs_loc.y, width, height
                            );
                            }
                        });
                    }
                }
            }
        }

        // P0: snapshot first (same rationale as the window loop above).
        let unmg_surfs: Vec<WlSurface> = self.unmanaged_surfaces.iter().cloned().collect();
        for (idx, s) in unmg_surfs.iter().enumerate() {
            // Skip cursor surfaces — rendered separately by cursor overlay code at cursor_pos
            let is_cursor = with_states(s, |states| {
                states.data_map.get::<CursorImageSurfaceData>().is_some()
            });
            if is_cursor {
                if log_this {
                    log::info!(
                        "  unmanaged[{}]: skip — cursor surface (rendered as overlay)",
                        idx
                    );
                }
                continue;
            }
            // Guard 1: a surface with a window record renders via its own
            // pass (space/popup/layer) — drawing it here too ghosts it at
            // the (0,top) fallback. Early commits before role assignment
            // land here and are never removed on later mapping otherwise.
            // Guard 2: a subsurface whose root is a window renders inside
            // its parent's tree now — same ghost otherwise. Panel/layer
            // trees (root NOT in wl_to_window) keep this path.
            if self.wl_to_window.contains_key(s) || self.subsurface_of_window(s) {
                continue;
            }
            // Skip the DnD icon — render-only via the dedicated icon pass
            // at pointer+offset (drawing it here too ghosts it at (0,top)).
            if self
                .dnd_icon
                .as_ref()
                .map(|(icon, _)| icon == s)
                .unwrap_or(false)
            {
                continue;
            }

            // Session lock surface renders in the dedicated lock pass
            // below (fullscreen at 0,0); drawing it here too creates a
            // ghost duplicate at the fallback origin.
            if let Some(lock) = self.lock_surface.as_ref() {
                if lock.wl_surface() == s {
                    continue;
                }
            }

            // XDG popups render via the popup passes (space/layer loops);
            // drawing them here too creates a ghost duplicate at the
            // fallback origin. IME popups keep this path.
            if matches!(
                self.popups.find_popup(s),
                Some(smithay::desktop::PopupKind::Xdg(_))
            ) {
                // Lazily evict: commit() no longer pushes them, this drains
                // entries accumulated before the fix.
                continue;
            }

            // Layer surfaces draw at their layout position (Background and
            // Bottom were already drawn in the pre-pass below everything).
            if let Some(kind) = self.layer_kind_of(s) {
                if matches!(
                    kind,
                    smithay::wayland::shell::wlr_layer::Layer::Background
                        | smithay::wayland::shell::wlr_layer::Layer::Bottom
                ) {
                    continue;
                }
            } else if log_this {
                // Not a layer surface and not a cursor: genuinely unmanaged
                // (e.g. drag icons). Worth one line for bug tracking.
                log::debug!("  unmanaged[{}]: non-layer surface without layout", idx);
            }
            // Layer surfaces draw at their LayerMap geometry; anything else
            // keeps the legacy fallback slot below the top bar (single
            // source: unmanaged_origin — must match hit-test and focus).
            let (dx, dy) = self.unmanaged_origin(s);

            let buffer_info = Self::get_surface_buffer(s);

            let surface_scale = with_states(s, |states| {
                let mut attrs = states.cached_state.get::<SurfaceAttributes>();
                attrs.current().buffer_scale.max(1)
            }) as f32;

            if let Some(buffer) = buffer_info {
                let is_shm = buffer
                    .data::<smithay::wayland::shm::ShmBufferUserData>()
                    .is_some();
                if !is_shm {
                    if let Some(item) = Self::try_get_dmabuf_render_item(&buffer, s, dx, dy, None, false, self.layer_geometry_for_wl(s).and_then(|(_, _, w, h)| if w > 0 && h > 0 { Some((w, h)) } else { None })) {
                        // STG=push for unmanaged dmabuf (DIAG-ONLY).
                        {
                            use crate::android::backend::smithay_backend::RenderItem as RI;
                            let (ix, iy, iw, ih, isc) = match &item {
                                RI::Shm { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                RI::DmaBuf { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                RI::EvictTexture(_) => (0, 0, -1, -1, -1.0),
                            };
                            let z = render_list.len();
                            Self::stg_push_diag(
                                "unmg-dmabuf", s, None,
                                ix, iy, iw, ih, iw, ih, isc, z, None,
                            );
                        }
                        render_list.push(item);
                    } else if log_this {
                        log::warn!("  unmanaged[{}]: non-SHM and dmabuf read failed", idx);
                    }
                    continue;
                }
                match with_buffer_contents(&buffer, |ptr, len, info| {
                    let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                        return;
                    };
                    let width = info.width as i32;
                    let height = info.height as i32;
                    let stride = info.stride as usize;
                    let offset = info.offset as usize;
                    let fmt = format!("{:?}", info.format);

                    let cache_key = frame_keys.get(s).copied().unwrap_or(0);
                    let already = cache_key != 0 && sent_keys.get(s) == Some(&cache_key);
                    // P0 damage: sub-update reuses the live texture key.
                    let (mut send_key, mut damage_box) = (cache_key, None);
                    let mut pixels = Vec::new();
                    if !already {
                        let (k, dmg) = self.plan_upload(
                            s,
                            buffer.id(),
                            width,
                            height,
                            cache_key,
                            false,
                        );
                        send_key = k;
                        damage_box = dmg;
                        if let Some((dx, dy, dw, dh)) = dmg {
                            if let Some(sub) = Self::copy_shm_rows_range(
                                slice, stride, offset, dx, dy, dy + dh, dw,
                            ) {
                                pixels = sub;
                            } else if log_this {
                                log::warn!(
                                    "  unmanaged[{}]: SHM sub-copy rejected, hole-then-heal",
                                    idx
                                );
                            }
                        } else if let Some(copied) =
                            Self::copy_shm_rows_checked(slice, width, height, stride, offset)
                        {
                            pixels = copied;
                        } else if log_this {
                            log::warn!(
                                "  unmanaged[{}]: SHM copy rejected ({}x{} stride={})",
                                idx,
                                width,
                                height,
                                stride
                            );
                        }
                    }

                    if log_this {
                        let sample = if pixels.len() >= 8 {
                            format!(
                                "p0=({},{},{},{}) p1=({},{},{},{})",
                                pixels[0],
                                pixels[1],
                                pixels[2],
                                pixels[3],
                                pixels[4],
                                pixels[5],
                                pixels[6],
                                pixels[7]
                            )
                        } else if pixels.len() >= 4 {
                            format!(
                                "p0=({},{},{},{})",
                                pixels[0], pixels[1], pixels[2], pixels[3]
                            )
                        } else {
                            "empty".to_string()
                        };
                        log::info!(
                            "  unmanaged[{}]: buf={}x{} stride={} offset={} format={} pixels={} loc={},{} slice_len={} sample={}",
                            idx, width, height, stride, offset, fmt, pixels.len(), dx, dy, slice.len(), sample,
                        );
                    }

                    if !pixels.is_empty() || already {
                        let opaque = !matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888);
                        if !already {
                            newly_sent.push((s.clone(), send_key));
                        }
                        // Layers stretch to arranged geometry (post-swap
                        // transition); plain unmanaged surfaces keep natural
                        // buffer size. Zero-area guard: degenerate arranged
                        // geometry must not produce a zero quad.
                        let stretch = self.layer_geometry_for_wl(s).and_then(
                            |(_, _, w, h)| {
                                if w > 0 && h > 0 {
                                    Some((w, h))
                                } else {
                                    None
                                }
                            },
                        );
                        // Clamp pushed quad to logical output bounds (stale
                        // arrange can exceed after rotation); skip
                        // fully-off-screen (invisible anyway, saves upload).
                        let (qw0, qh0) = stretch.unwrap_or((width, height));
                        if let Some((qx, qy, qw, qh)) = self.clamp_layer_quad(s, dx, dy, qw0, qh0) {
                            let stretch2 = if (qw, qh) == (width, height) {
                                stretch
                            } else {
                                Some((qw, qh))
                            };
                            render_list.push(RenderItem::Shm { pixels, x: qx, y: qy, width, height, scale: surface_scale, is_cursor: false, opaque, cache: send_key, stretch: stretch2, damage: damage_box });
                            log::debug!(
                                "PUSHPATH path=unmanaged wl={:?} pos={},{} size={}x{}",
                                s.id(), qx, qy, width, height
                            );
                            // STG=push + I10 for unmanaged SHM (DIAG-ONLY).
                            // I8 skipped: unmanaged content offset unknown
                            // (documented gap; windows/popups cover it).
                            {
                                let z = render_list.len().saturating_sub(1);
                                let (qw2, qh2) = stretch2.unwrap_or((width, height));
                                Self::stg_push_diag(
                                    "unmg", s, None,
                                    qx, qy, qw2, qh2,
                                    width, height, surface_scale, z, None,
                                );
                                if opaque
                                    && matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888)
                                {
                                    Self::stg_inv(
                                        "I10",
                                        format!(
                                            "frame={} id={:?} pass=unmg opaque-Argb8888",
                                            Self::stg_frame(), s.id()
                                        ),
                                    );
                                }
                            }
                            // LayerWatch: pushed quad is the stretch target when
                            // arranged, else the buffer dims. `s` clones to an
                            // owned key exactly like newly_sent below.
                            self.queue_layer_watch(
                                s, qx, qy, qw, qh, width, height, surface_scale,
                                send_key, already, "unmg", &mut layer_pending,
                            );
                        }
                    }
                }) {
                    Ok(_) => {}
                    Err(e) => {
                        if log_this {
                            log::warn!(
                                "  unmanaged[{}]: with_buffer_contents failed: {:?}",
                                idx,
                                e
                            );
                        }
                    }
                }
            } else if log_this {
                log::info!("  unmanaged[{}]: no buffer yet", idx);
            }
        }

        // ── Layer-shell popups (panel menus) via LayerMap ──
        // Space-window popups render in the loop above; layer surfaces need
        // their own pass or panel menus stay invisible.
        {
            // Collect wl handles first, THEN resolve origins after the
            // guard is dropped: layer_origin_for_wl re-locks the same
            // (non-reentrant) LayerMap mutex — resolving inside the
            // iteration deadlocks render on the first mapped layer.
            let wls: Vec<WlSurface> = {
                let map = layer_map_for_output(&self.output);
                map.layers().map(|layer| layer.wl_surface().clone()).collect()
            };
            // Clamped parent origin: the menu must hang off the VISIBLE
            // panel quad, not the stale arranged one (mid-screen menus).
            // Matches all_popup_rects hit exactly (same helper).
            let origins: Vec<(WlSurface, (i32, i32))> = wls
                .into_iter()
                .filter_map(|wl| self.layer_origin_for_wl(&wl).map(|o| (wl, o)))
                .collect();
            let mut frame_popup_diag: Vec<String> = Vec::new();
            // POPM/OVL (DIAG-ONLY): parent pushed/content/geo by surface
            // (root-first push order guarantees the parent is recorded
            // before its child in the same frame). rseq/popm_emitted live
            // at render_all scope (space pass pushes first). Locals only —
            // no struct fields, no behavior change.
            let mut popm_parents: HashMap<WlSurface, (i32, i32, i32, i32, i32, i32)> =
                HashMap::new();
            // Per-pass visual-shift composition map (own surface -> adopted
            // TOTAL shift). The loop below runs root-first, so each nested
            // popup finds its direct parent already resolved. Local only:
            // no shared Maps mutated, order/p envelop unchanged.
            let mut vshift_map: std::collections::HashMap<WlSurface, (i32, i32)> =
                std::collections::HashMap::new();
            for (wl, (ox, oy)) in origins {
                // smithay yields child-first; reverse to root-first so
                // submenus paint over parents (hit path keeps child-first).
                let ordered: Vec<_> = PopupManager::popups_for_surface(&wl).collect();
                for (popup, popup_loc) in ordered.into_iter().rev() {
                    // Resolve this popup's own frame FIRST: nested popups
                    // (submenus) arrive with a ROOT-accumulated manager loc,
                    // so they need their DIRECT parent's screen origin
                    // (shared chain helper) plus the direct-relative loc.
                    // Depth-1 popups return the layer origin + loc unchanged.
                    let ((ox, oy), tree_loc) =
                        self.nested_popup_frame(&popup, popup_loc, &wl, (ox, oy));
                    // Anatomy first (DIAG-ONLY): needs the pre-constraint
                    // tree loc AND the post-constraint loc to expose which
                    // source won, so it reads constrained_popup_loc itself
                    // rather than taking an already-computed value.
                    self.log_popup_anatomy(
                        &popup,
                        &wl,
                        tree_loc,
                        (ox, oy),
                        &mut frame_popup_diag,
                    );
                    // Prefer the IMPOSE-constrained loc (first frame already
                    // slid, no raw-then-jump); falls back to the tree loc.
                    let popup_loc = self.constrained_popup_loc(&popup, tree_loc);
                    let pwl = popup.wl_surface();
                    let content = popup.geometry().loc;
                    // Constrain popup position into the logical output
                    // (shift, never squish menu content). Unknown size
                    // passes through unclamped; fully-off-screen popups
                    // are skipped (invisible anyway).
                    let pgs = popup.geometry().size;
                    // Unclamped intent (parent origin + popup offset - content).
                    let (ux, uy) = (ox + popup_loc.x - content.x, oy + popup_loc.y - content.y);
                    // I6 composition data (DIAG-ONLY): only meaningful on the
                    // slide path (the clamp fallback legitimately diverges).
                    // Filled in the slide arm below; None keeps I6 silent.
                    let mut i6data: Option<((i32, i32, i32, i32), (i32, i32), (i32, i32), (i32, i32), (i32, i32))> =
                        None;
                    // Unified slide (slide_popup_into_usable): menus that fit
                    // are shifted whole into the usable area instead of being
                    // trimmed mid-text by the legacy clamp. Shadow margins
                    // ride along via content.x/y. Oversized popups fall back
                    // to the legacy trim/skip path below (unchanged).
                    let (px, py) = if pgs.w > 0 && pgs.h > 0 {
                        match self.slide_popup_into_usable(ux, uy, pgs.w, pgs.h, content.x, content.y) {
                            Some((sx0, sy0)) => {
                                // Visual-only nested-submenu alignment (no
                                // protocol change): same helper as hit-test.
                                let (dx, dy) = self.submenu_visual_shift(
                                    &popup, &wl, popup_loc, pgs.w, pgs.h, sx0, sy0,
                                    content.x, content.y, &vshift_map,
                                );
                                vshift_map.insert(popup.wl_surface().clone(), (dx, dy));
                                // I6 inputs: parent drawn quad + own shift
                                // only (parent drawn already carries its own).
                                if let Some(decl) = match &popup {
                                    PopupKind::Xdg(ps) => ps.get_parent_surface(),
                                    _ => None,
                                } {
                                    if let Some(pp) = self.popup_push_watch.get(&decl) {
                                        let ccp = self
                                            .popups
                                            .find_popup(&decl)
                                            .map(|k| {
                                                let g = k.geometry().loc;
                                                (g.x, g.y)
                                            })
                                            .unwrap_or((0, 0));
                                        let ptot = vshift_map
                                            .get(&decl)
                                            .copied()
                                            .unwrap_or((0, 0));
                                        i6data = Some((
                                            (pp.0, pp.1, pp.2, pp.3),
                                            (popup_loc.x, popup_loc.y),
                                            ccp,
                                            (content.x, content.y),
                                            (dx - ptot.0, dy - ptot.1),
                                        ));
                                    }
                                }
                                (sx0 + dx, sy0 + dy)
                            }
                            None => match self.clamp_layer_quad(
                                pwl,
                                ux,
                                uy,
                                pgs.w,
                                pgs.h,
                            ) {
                                Some((qx, qy, _, _)) => {
                                    // Shadow tolerance (legacy fallback only):
                                    // restore overhang covered by the content
                                    // margin; genuine off-screen stays clamped.
                                    let rx = if qx == 0 && ux < 0 && ux + content.x >= 0 {
                                        ux
                                    } else {
                                        qx
                                    };
                                    let ry = if qy == 0 && uy < 0 && uy + content.y >= 0 {
                                        uy
                                    } else {
                                        qy
                                    };
                                    (rx, ry)
                                }
                                None => continue,
                            },
                        }
                    } else {
                        (ux, uy)
                    };
                    // DIAG-ONLY (change-gated): pushed vs committed intent.
                    // A persistent shift here + centered visuals = stale
                    // parent origin feeding the clamp.
                    let pushed = (px, py, pgs.w, pgs.h);
                    // ---- POPM/OVL (DIAG-ONLY, stability-gated, once per value).
                    // Reads only: committed/constrained/origin/policy/anchor
                    // plus the frame-local parent map. Emits at most one
                    // POPM (+OVL when the direct parent is a popup) per
                    // value, once the same fp holds for 2 consecutive frames
                    // (settled_popups is NOT a gate — only the settled=
                    // discriminator). TAG change re-emits via the key.
                    popm_parents.insert(
                        pwl.clone(),
                        (px, py, content.x, content.y, pgs.w, pgs.h),
                    );
                    rseq.push(format!("{:?}<-{:?}:layer", pwl.id(), wl.id()));
                    let decl_parent: Option<WlSurface> = match &popup {
                        PopupKind::Xdg(ps) => ps.get_parent_surface(),
                        _ => None,
                    };
                    let links: usize = decl_parent
                        .as_ref()
                        .map(|p| self.popup_chain_len(p))
                        .unwrap_or(0);
                    let depth = links;
                    let parent_frame = decl_parent.clone().and_then(|ppar| {
                        if self.popups.find_popup(&ppar).is_none() {
                            return None;
                        }
                        popm_parents.get(&ppar).copied().map(|v| (ppar, v))
                    });
                    // Content rects (pushed + content, geo size — shadow
                    // margins excluded by construction).
                    let (cl, ct) = (px + content.x, py + content.y);
                    let (have_parent, ppx, ppy, pcx, pcy, pgw, pgh, parent_s) =
                        match &parent_frame {
                            Some((ppar, v)) => {
                                let (a, b, c, d, e, f) = *v;
                                (true, a, b, c, d, e, f, format!("{:?}", ppar.id()))
                            }
                            None => (false, 0, 0, 0, 0, 0, 0, "-".to_string()),
                        };
                    let (pl, pt) = (ppx + pcx, ppy + pcy);
                    let (side, ovl_x) = if !have_parent {
                        ("root", 0)
                    } else if cl >= pl {
                        ("right", (pl + pgw) - cl)
                    } else {
                        ("left", (cl + pgs.w) - pl)
                    };
                    let anchor_top =
                        pt + anchor_of(&popup).map(|a| a.loc.y).unwrap_or(0);
                    let pgeo_s = if have_parent {
                        format!("({},{})+{}x{}", pcx, pcy, pgw, pgh)
                    } else {
                        "-".to_string()
                    };
                    let (comx, comy) = match &popup {
                        PopupKind::Xdg(ps) => ps
                            .with_committed_state(|s| {
                                s.map(|st| (st.geometry.loc.x, st.geometry.loc.y))
                            })
                            .unwrap_or((i32::MIN, i32::MIN)),
                        _ => (tree_loc.x, tree_loc.y),
                    };
                    let source = self.popup_loc_source(&popup, tree_loc);
                    let kind = self.popup_origin_kind(&popup, &wl, (ox, oy));
                    let geo = popup.geometry();
                    let (bufw, bufh, _, _, _) = Self::popup_buffer_probe(&popup);
                    let anchor_s = anchor_of(&popup)
                        .map(|a| {
                            format!(
                                "({},{})+{}x{}",
                                a.loc.x, a.loc.y, a.size.w, a.size.h
                            )
                        })
                        .unwrap_or_else(|| "-".to_string());
                    // expect with client loc AND with constrained loc: in a
                    // flipped popup they differ exactly by the flip move.
                    let (exp_c, exp_k, d_c, d_k, dy_top, bufm) = if have_parent {
                        let (ex, ey) = (ppx + pcx, ppy + pcy);
                        let ec = (ex + comx - content.x, ey + comy - content.y);
                        let ek = (
                            ex + popup_loc.x - content.x,
                            ey + popup_loc.y - content.y,
                        );
                        (
                            ec,
                            ek,
                            (px - ec.0, py - ec.1),
                            (px - ek.0, py - ek.1),
                            ct - anchor_top,
                            bufw - pgs.w,
                        )
                    } else {
                        ((0, 0), (0, 0), (0, 0), (0, 0), 0, bufw - pgs.w)
                    };
                    let flip_x = i32::from(side == "left");
                    let flip_y = i32::from(have_parent && ct < pt);
                    let tag = diag_test_tag().unwrap_or_else(|| {
                        format!(
                            "AUTO-d{}-{}",
                            depth,
                            if depth <= 1 { "root" } else { side }
                        )
                    });
                    // settled= is a discriminator only (frozen == imposed via
                    // settled_popups, natural == fits as committed), never a
                    // gate: natural layer popups must report too.
                    let settled_s: &'static str = if self.settled_popups.contains(pwl) {
                        "frozen"
                    } else {
                        "natural"
                    };
                    let fp = format!(
                        "{}|{}|{}|{},{}|{},{}|{},{}|{},{}|{}|{}|{},{}|{},{}|{}|{}|{}|{}|{}|{}|{},{}|{},{}|{}",
                        parent_s,
                        links,
                        side,
                        comx,
                        comy,
                        popup_loc.x,
                        popup_loc.y,
                        geo.loc.x,
                        geo.loc.y,
                        geo.size.w,
                        geo.size.h,
                        bufw,
                        bufh,
                        content.x,
                        content.y,
                        px,
                        py,
                        kind,
                        source,
                        anchor_s,
                        pgeo_s,
                        ovl_x,
                        dy_top,
                        d_c.0,
                        d_c.1,
                        d_k.0,
                        d_k.1,
                        settled_s
                    );
                    // Stability gate (replaces settled_popups): the same fp
                    // on 2 consecutive frames with non-empty geometry fires
                    // once per value. A moving menu resets the counter, so
                    // no per-frame spam. The pre-commit evaluation frame
                    // (buf=0x0, loc_c=i32::MIN) must not emit: its OVL
                    // numbers are garbage (e.g. d_c in the billions).
                    let emit_now =
                        if pgs.w > 0 && pgs.h > 0 && bufw > 0 && comx != i32::MIN {
                        let key = format!("{}|{:?}", tag, pwl.id());
                        let st_lock = POPM_STATE.get_or_init(|| {
                            std::sync::Mutex::new(std::collections::HashMap::new())
                        });
                        let mut st = st_lock.lock().unwrap();
                        let e = st
                            .entry(key)
                            .or_insert((String::new(), 0u32, String::new()));
                        if e.0 == fp {
                            e.1 = e.1.saturating_add(1);
                        } else {
                            e.0 = fp.clone();
                            e.1 = 0;
                        }
                        let fire = e.1 >= 1 && e.2 != fp;
                        if fire {
                            e.2 = fp.clone();
                        }
                        fire
                    } else {
                        false
                    };
                    if emit_now {
                            let path = match &popup {
                                PopupKind::Xdg(ps) => self.evaluate_popup_placement(ps).1,
                                _ => "non-xdg",
                            };
                            log::debug!(
                                "PopupDiag: TAG={} frame={} POPM id={:?} parent={} links={} depth={} settled={} flip=({},{}) path={} loc_src={} loc_c=({},{}) loc_k=({},{}) geo=({},{})+{}x{} buf={}x{} content=({},{}) pushed=({},{})+{}x{} origin={} anchor={} pgeo={}",
                                tag,
                                frame,
                                pwl.id(),
                                parent_s,
                                links,
                                depth,
                                settled_s,
                                flip_x,
                                flip_y,
                                path,
                                source,
                                comx,
                                comy,
                                popup_loc.x,
                                popup_loc.y,
                                geo.loc.x,
                                geo.loc.y,
                                geo.size.w,
                                geo.size.h,
                                bufw,
                                bufh,
                                content.x,
                                content.y,
                                px,
                                py,
                                pgs.w,
                                pgs.h,
                                format!("({},{})", ox, oy),
                                anchor_s,
                                pgeo_s,
                            );
                            if have_parent {
                                log::debug!(
                                    "PopupDiag: TAG={} frame={} OVL id={:?} parent={} side={} ovl_x={} dy_top={} expect_c=({},{}) expect_k=({},{}) d_c=({},{}) d_k=({},{}) bufm={}",
                                    tag,
                                    frame,
                                    pwl.id(),
                                    parent_s,
                                    side,
                                    ovl_x,
                                    dy_top,
                                    exp_c.0,
                                    exp_c.1,
                                    exp_k.0,
                                    exp_k.1,
                                    d_c.0,
                                    d_c.1,
                                    d_k.0,
                                    d_k.1,
                                    bufm,
                                );
                            }
                            popm_emitted = true;
                    }
                    // Popups are transient/small: always full-upload (key 0),
                    // natural size (no stretch target).
                    let mut watch = None;
                    Self::blit_layer_surface(
                        &mut render_list,
                        pwl,
                        px,
                        py,
                        None,
                        0,
                        false,
                        &mut newly_sent,
                        &mut watch,
                    );
                    // No stretch target: pushed quad == buffer dims.
                    // buf=WxH is the ACTUAL drawn buffer: when it exceeds
                    // the xdg geometry (shadow margins), a flush-right
                    // slide clips (buf-geo) pixels off-screen — the reason
                    // flip-left is the correct placement.
                    let (bw, bh) = if let Some((bw, bh, sc)) = watch {
                        self.queue_layer_watch(pwl, px, py, bw, bh, bw, bh, sc, 0, false, "popup", &mut layer_pending);
                        (bw, bh)
                    } else {
                        (0, 0)
                    };
                    // STG=push + I6 + I8 for layer popups (DIAG-ONLY).
                    // blit pushed exactly one item iff watch is Some, so z
                    // is len-1. I10 skipped here (format lives inside blit;
                    // covered at the SHM sites + blit itself below).
                    if watch.is_some() {
                        let z = render_list.len().saturating_sub(1);
                        let sc = watch.map(|t| t.2).unwrap_or(1.0);
                        let par = match &popup {
                            PopupKind::Xdg(ps) => ps.get_parent_surface(),
                            _ => None,
                        };
                        Self::stg_push_diag(
                            "popup", pwl, par,
                            px, py, pgs.w, pgs.h,
                            bw, bh, sc, z, i6data,
                        );
                        if bw > 0
                            && (content.x + pgs.w > bw || content.y + pgs.h > bh)
                        {
                            Self::stg_inv(
                                "I8",
                                format!(
                                    "frame={} id={:?} pass=popup content=({},{})+{}x{} buf={}x{}",
                                    Self::stg_frame(), pwl.id(),
                                    content.x, content.y, pgs.w, pgs.h, bw, bh
                                ),
                            );
                        }
                    }
                    if self.popup_push_watch.get(pwl) != Some(&pushed) {
                        self.popup_push_watch.insert(pwl.clone(), pushed);
                        log::debug!(
                            "PopupDiag: render_push id={:?} parent_origin=({},{}) intent=({},{}) pushed=({},{})+{}x{} buf={}x{}",
                            pwl.id(),
                            ox,
                            oy,
                            ux,
                            uy,
                            px,
                            py,
                            pgs.w,
                            pgs.h,
                            bw,
                            bh,
                        );
                    }
                }
            }
            // Anatomy block: one line per popup whose anatomy changed this
            // frame. Drained here (outside the popup loops) so log ordering
            // cannot interleave with the per-popup render_push lines.
            for line in frame_popup_diag.drain(..) {
                log::debug!("{}", line);
            }
            // RSEQ (DIAG-ONLY): push-order ids of this frame's layer-pass
            // popups. Emitted only when a POPM fired or the order changed
            // (no 60Hz spam); the sole arbiter of render double-push.
            if !rseq.is_empty() {
                let order = rseq.join(" ");
                let rlast = RSEQ_LAST.get_or_init(|| std::sync::Mutex::new(String::new()));
                let mut rlast = rlast.lock().unwrap();
                if popm_emitted || *rlast != order {
                    *rlast = order.clone();
                    drop(rlast);
                    let rtag = diag_test_tag().unwrap_or_else(|| "AUTO".to_string());
                    log::debug!(
                        "PopupDiag: TAG={} frame={} RSEQ n={} :: {}",
                        rtag,
                        frame,
                        rseq.len(),
                        order,
                    );
                }
            }
        }

        // ── Session lock overlay ──
        // A confirmed lock covers all normal content (never the cursor, so
        // a future PIN pad stays usable). No surface/buffer yet: the lock is
        // still honored (input is gated), just nothing to draw.
        if self.session_locked {
            if let Some(lock_wl) = self
                .lock_surface
                .as_ref()
                .map(|l| l.wl_surface().clone())
            {
                if let Some(buffer) = Self::get_surface_buffer(&lock_wl) {
                    let is_shm = buffer
                        .data::<smithay::wayland::shm::ShmBufferUserData>()
                        .is_some();
                    let lock_scale = with_states(&lock_wl, |states| {
                        let mut attrs = states.cached_state.get::<SurfaceAttributes>();
                        attrs.current().buffer_scale.max(1)
                    }) as f32;
                    if is_shm {
                        match with_buffer_contents(&buffer, |ptr, len, info| {
                            let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                                return;
                            };
                            let width = info.width as i32;
                            let height = info.height as i32;
                            let stride = info.stride as usize;
                            let offset = info.offset as usize;
                            let lock_key = frame_keys.get(&lock_wl).copied().unwrap_or(0);
                            let lock_already = lock_key != 0 && sent_keys.get(&lock_wl) == Some(&lock_key);
                            let mut pixels = Vec::new();
                            if !lock_already {
                                if let Some(copied) = Self::copy_shm_rows_checked(
                                    slice, width, height, stride, offset,
                                ) {
                                    pixels = copied;
                                }
                            }
                            if !pixels.is_empty() || lock_already {
                                let opaque = !matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888);
                                if !lock_already {
                                    newly_sent.push((lock_wl.clone(), lock_key));
                                }
                                render_list.push(RenderItem::Shm {
                                    pixels,
                                    x: 0,
                                    y: 0,
                                    width,
                                    height,
                                    scale: lock_scale,
                                    is_cursor: false,
                                    opaque,
                                    cache: lock_key,
                                    stretch: None,
                                    damage: None,
                                });
                                // STG=push + I10 for the lock surface.
                                {
                                    let z = render_list.len().saturating_sub(1);
                                    Self::stg_push_diag(
                                        "lock", &lock_wl, None,
                                        0, 0, width, height,
                                        width, height, lock_scale, z, None,
                                    );
                                    if opaque
                                        && matches!(info.format, smithay::reexports::wayland_server::protocol::wl_shm::Format::Argb8888)
                                    {
                                        Self::stg_inv(
                                            "I10",
                                            format!(
                                                "frame={} id={:?} pass=lock opaque-Argb8888",
                                                Self::stg_frame(), lock_wl.id()
                                            ),
                                        );
                                    }
                                }
                            }
                        }) {
                            Ok(_) => {}
                            Err(e) => {
                                if log_this {
                                    log::warn!("  lock: with_buffer_contents failed: {:?}", e);
                                }
                            }
                        }
                    } else if log_this {
                        log::warn!("  lock: non-SHM lock buffer, skipping");
                    }
                } else if log_this {
                    log::info!("  lock: engaged, no buffer yet");
                }
            }
        }

        // ── Cursor overlay ──
        // C7: dead cursor-surface must clear status so the next motion
        // forces a leave/re-enter (procedural-only, no theme reload).
        // Pre-pass avoids borrow conflict with the overlay match below.
        {
            let dead = match &self.cursor_status {
                Some(CursorImageStatus::Surface(s)) => !s.is_alive(),
                _ => false,
            };
            if dead {
                self.cursor_status = None;
                log::info!("  cursor: surface dead → cleared for re-enter");
            }
        }
        let cursor_pos = self.pointer.current_location();

        // CursorDiag: single diagnostic line (zero behavior) — distinguishes
        // "status reset to None" from "stale current_location" for the
        // invisible-cursor-over-menu symptom.
        log::debug!(
            "CursorDiag: status={} pos=({:.0},{:.0}) mode={:?}",
            match &self.cursor_status {
                None => "None",
                Some(CursorImageStatus::Hidden) => "Hidden",
                Some(CursorImageStatus::Named(_)) => "Named",
                Some(CursorImageStatus::Surface(_)) => "Surface",
            },
            cursor_pos.x,
            cursor_pos.y,
            self.current_input_mode,
        );

        // CursorFlip: transition-only cursor identity (corner-shape audit).
        // Key = variant + icon name / surface id + commit generation, so a
        // client swapping images on one surface still registers as a flip.
        let paint_key = match &self.cursor_status {
            None => "none".to_string(),
            Some(CursorImageStatus::Hidden) => "hidden".to_string(),
            Some(CursorImageStatus::Named(icon)) => format!("named:{}", icon.name()),
            Some(CursorImageStatus::Surface(wl)) => format!(
                "surface:{:?}#{}",
                wl.id(),
                self.commit_seq.get(wl).copied().unwrap_or(0)
            ),
        };
        if paint_key != self.last_cursor_paint_key {
            log::debug!(
                "CursorFlip: {} -> {} at ({:.0},{:.0}) mode={:?}",
                self.last_cursor_paint_key,
                paint_key,
                cursor_pos.x,
                cursor_pos.y,
                self.current_input_mode,
            );
            self.last_cursor_paint_key = paint_key;
        }

        if let Some(ref cursor_status) = self.cursor_status {
            // C6: Touch mode stays deliberately cursorless — skip overlay
            // even for Named (mirrors handlers.rs Touch gate).
            if self.current_input_mode == WinlandInputMode::Touch {
                return;
            }
            match cursor_status {
                CursorImageStatus::Hidden => {}
                CursorImageStatus::Named(icon) => {
                    // C1+C8: procedural dispatch per icon name + output-scale
                    // nearest-neighbor upscale (no theme/xcursor import).
                    let scale = self.output.current_scale().fractional_scale().max(0.1);
                    let icon_name = icon.name();
                    // Theme-first: real theme bitmap + true per-cursor
                    // hotspot; procedural fallback (legacy −1 hotspot).
                    // (cfg split keeps the never-built default-features
                    // target at its pre-existing state: zero new errors.)
                    #[cfg(feature = "smithay_android")]
                    self.poll_cursor_theme();
                    #[cfg(feature = "smithay_android")]
                    let (cursor_pixels, cw, ch, hx, hy, src) = themed_cursor_pixels(
                        self.cursor_theme.as_mut(),
                        icon_name,
                        scale,
                    );
                    #[cfg(not(feature = "smithay_android"))]
                    let (cursor_pixels, cw, ch, hx, hy, src) = {
                        let (p, w, h) = fallback_cursor_pixels_scaled(icon_name, scale);
                        (p, w, h, 1, 1, "procedural")
                    };
                    let cx = cursor_pos.x.round() as i32 - hx;
                    let cy = cursor_pos.y.round() as i32 - hy;
                    if log_this {
                        log::info!(
                            "  cursor: named {} at {},{} size {}x{} hotspot=({},{}) scale={:.2} src={}",
                            icon_name,
                            cx,
                            cy,
                            cw,
                            ch,
                            hx,
                            hy,
                            scale,
                            src,
                        );
                    }
                    render_list.push(RenderItem::Shm { pixels: cursor_pixels, x: cx, y: cy, width: cw, height: ch, scale: scale as f32, is_cursor: true, opaque: true, cache: 0, stretch: None, damage: None });
                }
                CursorImageStatus::Surface(wl_surface) => {
                    if !wl_surface.is_alive() {
                        if log_this {
                            log::warn!("  cursor: surface dead, skipping");
                        }
                    } else {
                        let surface_scale = with_states(wl_surface, |states| {
                            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
                            attrs.current().buffer_scale.max(1)
                        }) as f32;

                        let hotspot = with_states(wl_surface, |states| {
                            states
                                .data_map
                                .get::<CursorImageSurfaceData>()
                                .and_then(|d| d.lock().ok())
                                .map(|guard| guard.hotspot)
                                .unwrap_or(Point::from((0, 0)))
                        });

                        // Hotspot is already Logical (CursorImageAttributes
                        // carries the wl_pointer.set_cursor surface-local
                        // args): subtract as-is. Dividing by the buffer
                        // scale was wrong for fractional-scale clients
                        // (bscale=2 → tip displaced by hotspot/2 SE).
                        let cx = cursor_pos.x.round() as i32 - hotspot.x;
                        let cy = cursor_pos.y.round() as i32 - hotspot.y;

                        let buffer_info = Self::get_surface_buffer(wl_surface);
                        if let Some(buffer) = buffer_info {
                            if buffer
                                .data::<smithay::wayland::shm::ShmBufferUserData>()
                                .is_none()
                            {
                                if let Some(item) = Self::try_get_dmabuf_render_item(&buffer, wl_surface, cx, cy, None, true, None)
                                {
                                    // STG=push for dmabuf cursors (DIAG-ONLY;
                                    // buf unknown so I2 skips; I4 skips cursors).
                                    {
                                        let (ix, iy, iw, ih, isc) = match &item {
                                            RenderItem::Shm { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                            RenderItem::DmaBuf { x, y, width, height, scale, .. } => (*x, *y, *width, *height, *scale),
                                            RenderItem::EvictTexture(_) => (0, 0, -1, -1, -1.0),
                                        };
                                        let z = render_list.len();
                                        Self::stg_push_diag(
                                            "cursor", wl_surface, None,
                                            ix, iy, iw, ih, -1, -1, isc, z, None,
                                        );
                                    }
                                    render_list.push(item);
                                } else if log_this {
                                    log::warn!("  cursor: non-SHM and dmabuf read failed");
                                }
                            } else {
                                let _ = with_buffer_contents(&buffer, |ptr, len, info| {
                                    let Some(slice) = Self::shm_slice(ptr, len, &info) else {
                                        return;
                                    };
                                    let width = info.width as i32;
                                    let height = info.height as i32;
                                    let stride = info.stride as usize;
                                    let offset = info.offset as usize;

                                    let cur_key = frame_keys.get(wl_surface).copied().unwrap_or(0);
                                    let cur_already = cur_key != 0 && sent_keys.get(wl_surface) == Some(&cur_key);
                                    let mut pixels = Vec::new();
                                    if !cur_already {
                                        if let Some(copied) = Self::copy_shm_rows_checked(
                                            slice, width, height, stride, offset,
                                        ) {
                                            pixels = copied;
                                        }
                                    }

                                    if !pixels.is_empty() || cur_already {
                                        if log_this && !pixels.is_empty() {
                                            log::info!(
                                                "  cursor: surface {}x{} at {},{} scale={}",
                                                width,
                                                height,
                                                cx,
                                                cy,
                                                surface_scale
                                            );
                                        }
                                        if !cur_already {
                                            newly_sent.push((wl_surface.clone(), cur_key));
                                        }
                                        render_list.push(RenderItem::Shm { pixels, x: cx, y: cy, width, height, scale: surface_scale, is_cursor: true, opaque: true, cache: cur_key, stretch: None, damage: None });
                                        // STG=push for surface cursors
                                        // (DIAG-ONLY; buf unknown here so I2
                                        // skips via (-1,-1); I4 skips cursors;
                                        // I10 excludes cursors by design).
                                        {
                                            let z = render_list.len().saturating_sub(1);
                                            Self::stg_push_diag(
                                                "cursor", wl_surface, None,
                                                cx, cy, width, height,
                                                -1, -1, surface_scale, z, None,
                                            );
                                        }
                                    }
                                });
                            }
                        } else if log_this {
                            log::info!("  cursor: no buffer yet");
                        }
                    }
                }
            }
        }

        // ── DnD icon overlay (anvil pattern: cursor_pos + accumulated
        // hotspot offset, ABOVE the cursor, render-only — never layout,
        // hit-test, or focus). Dead-surface check here too (destroyed()
        // covers protocol destroy; this covers any gap): never draw dead.
        if let Some((icon_wl, icon_off)) = self.dnd_icon.clone() {
            if !icon_wl.is_alive() {
                self.dnd_icon = None;
            } else {
                let ix = cursor_pos.x.round() as i32 + icon_off.x;
                let iy = cursor_pos.y.round() as i32 + icon_off.y;
                let mut watch = None;
                Self::blit_layer_surface(
                    &mut render_list,
                    &icon_wl,
                    ix,
                    iy,
                    None,
                    0,
                    false,
                    &mut newly_sent,
                    &mut watch,
                );
                if log_this {
                    log::info!(
                        "  dnd-icon: at {},{} offset=({},{})",
                        ix,
                        iy,
                        icon_off.x,
                        icon_off.y
                    );
                }
            }
        }

        // Pending texture evictions ride at the head of this frame (FIFO
        // order vs items is preserved: evicts were queued before this
        // frame was built). Restored below if the send fails.
        let pending_ev = std::mem::take(&mut self.pending_evicts);
        if !pending_ev.is_empty() {
            let mut v = Vec::with_capacity(pending_ev.len() + render_list.len());
            for idx in &pending_ev {
                v.push(crate::android::backend::smithay_backend::RenderItem::EvictTexture(*idx));
            }
            v.append(&mut render_list);
            render_list = v;
        }
        // (T2b) Dispatch proof: the ONLY evidence render_all() handed
        // pixels toward the GL thread (vs empty-list skip or full-queue
        // drop). debug-level (fires per call); the swap itself is proven
        // by composite_multi's eglSwapBuffers/frames_presented info lines.
        let n_items = render_list.len();
        // STG end-of-frame verification (DIAG-ONLY): I4 dup-quad scan +
        // I5 z-order check over this frame's push records.
        self.stg_frame_verify(&render_list);
        if !render_list.is_empty() {
            // Bounded channel: drop (stale) frames when the consumer lags
            // instead of growing memory unboundedly; the next spin renders
            // fresh anyway.
            // Only record texture uploads on SUCCESSFUL send: a dropped
            // frame never reached the GL thread, so its keys must resend
            // full pixels next frame (else windows go missing). Pending
            // evicts are likewise restored for retry.
            if self.render_sender.try_send(render_list).is_ok() {
                log::debug!("RenderSend: queued items={}", n_items);
                for (wl, k) in newly_sent {
                    self.tex_sent_key.insert(wl, k);
                }
                for (wl, k) in watch_pending {
                    self.render_watch.insert(wl.clone(), k);
                    log::info!(
                        "RenderWatch wl={:?} push={},{}+{}x{} scale={:.4} cache={} hit={}",
                        wl.id(),
                        k.0,
                        k.1,
                        k.2,
                        k.3,
                        f32::from_bits(k.4),
                        k.5,
                        k.6,
                    );
                }
                for (wl, k) in layer_pending {
                    self.layer_watch.insert(wl.clone(), k);
                    let (ex, an, cm) = self.layer_watch_info(&wl);
                    log::info!(
                        "LayerWatch wl={:?} path={} push={},{}+{}x{} buf={}x{} scale={:.4} cache={} hit={} excl={} anchor={} commit={}",
                        wl.id(),
                        k.9,
                        k.0,
                        k.1,
                        k.2,
                        k.3,
                        k.4,
                        k.5,
                        f32::from_bits(k.6),
                        k.7,
                        k.8,
                        ex,
                        an,
                        cm,
                    );
                }
            } else {
                log::debug!("RenderSend: dropped (queue full) items={}", n_items);
                // Restore evicts not yet delivered (filtered first so the
                // immutable read ends before the mutable splice).
                let retry: Vec<u32> = pending_ev
                    .into_iter()
                    .filter(|i| !self.pending_evicts.contains(i))
                    .collect();
                self.pending_evicts.splice(..0, retry);
            }
        } else if !pending_ev.is_empty() {
            // Nothing else to send; hold evicts for the next frame.
            self.pending_evicts = pending_ev;
        } else {
            log::debug!("RenderSend: skipped (empty list)");
        }

        for elem in self.space.elements() {
            if let Some(wl_surface) = elem.0.wl_surface() {
                Self::send_frame_callback(wl_surface.as_ref());
                for (popup, _) in PopupManager::popups_for_surface(wl_surface.as_ref()) {
                    Self::send_frame_callback(popup.wl_surface());
                }
            }
        }
        for s in &self.unmanaged_surfaces {
            Self::send_frame_callback(s);
        }
    }
}

// ── Fallback cursor bitmap ──────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
/// SSD corner coverage shared by the titlebar generator and the content
/// clip: 1.0 inside, 0.0 outside the top arcs, fractional on the 1px AA
/// band. Caller supplies R in the pixel space being painted (logical px
/// for the bar, buffer px for content) so both arcs coincide on screen.
/// R = 0 disables arcs (square corners).
fn ssd_corner_coverage(x: i32, y: i32, w: i32, r: f64) -> f64 {
    for (cx, cy) in [(r, r), (w as f64 - r, r)] {
        let ex = (x as f64 + 0.5) - cx;
        let ey = (y as f64 + 0.5) - cy;
        // Pixels above the center within one radius sideways can be
        // outside the arc on either side (left and right corners).
        if ey < 0.0 && ey > -(r + 1.0) && ex.abs() <= r + 1.0 {
            let d = (ex * ex + ey * ey).sqrt();
            if d >= r + 0.5 {
                return 0.0;
            }
            if d > r - 0.5 {
                return (r + 0.5 - d).clamp(0.0, 1.0);
            }
        }
    }
    1.0
}

/// Clip the top corners of an SSD window's own content to the same R as
/// the titlebar, so square client pixels don't poke out behind the rounded
/// bar. SHM path only (dmabuf has no CPU access — documented limitation).
/// Idempotent per commit (masked output is a pure function of the input).
/// r is in BUFFER pixels (content space), unlike the bar's logical R.
fn ssd_clip_content_corners(pixels: &mut [u8], w: i32, h: i32, r: f64) {
    if w <= 0 || h <= 0 || r <= 0.0 {
        return;
    }
    let rows = h.min(r as i32 + 1);
    for y in 0..rows {
        for x in 0..w {
            let coverage = ssd_corner_coverage(x, y, w, r);
            if coverage < 1.0 {
                let i = ((y * w + x) * 4) as usize;
                if i + 3 < pixels.len() {
                    let old = pixels[i + 3] as f64 / 255.0;
                    pixels[i + 3] = ((old * coverage).round() as u8).max(0);
                }
            }
        }
    }
}
/// rounded top corners (R = title_h/4, coverage antialiased) + Close (X) /
/// Max (square) / Min (dash) cells right-aligned in soft dark gray.
/// Grays only, so channel order is irrelevant. Alpha: 255 body, 0 outside
/// the corner arcs (requires opaque:false at push time for real blending).
/// Returns (pixels, w, h).
fn ssd_titlebar_pixels(w: i32, title_h: i32, rounded: bool) -> (Vec<u8>, i32, i32) {
    if w <= 0 || title_h <= 0 {
        return (Vec::new(), 0, 0);
    }
    // Q5 (crescent gap): no unilateral width cap — the content path has
    // none, so any bar-only cap re-opens a right-edge gap on wide windows.
    let title_h = title_h.min(256);
    let mut pixels = vec![0u8; (w * title_h * 4) as usize];
    let bg = [214u8, 214, 214, 255];
    let hi = [232u8, 232, 232, 255];
    let glyph = [44u8, 44, 44, 255];
    let sep = [180u8, 180, 180, 255];
    // Corner radius scales with the bar (8px @1.0x where title_h=32);
    // square bars (rounded=false) skip arcs entirely.
    let r = if rounded {
        (title_h / 4).max(2) as f64
    } else {
        0.0
    };
    let coverage_at = |x: i32, y: i32| -> f64 { ssd_corner_coverage(x, y, w, r) };
    for y in 0..title_h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let coverage = coverage_at(x, y);
            if coverage <= 0.0 {
                pixels[i + 3] = 0;
                continue;
            }
            let c = if y == 0 { hi } else if y >= title_h - 2 { sep } else { bg };
            pixels[i] = c[0];
            pixels[i + 1] = c[1];
            pixels[i + 2] = c[2];
            pixels[i + 3] = (coverage * 255.0).round() as u8;
        }
    }
    // Button cells right-aligned: Close | Max | Min, each title_h wide
    // (square buttons, right-to-left priority like the hit zones).
    let btn = title_h;
    let mut dot = |x: i32, y: i32| {
        if x >= 0 && x < w && y >= 0 && y < title_h {
            let i = ((y * w + x) * 4) as usize;
            pixels[i] = glyph[0];
            pixels[i + 1] = glyph[1];
            pixels[i + 2] = glyph[2];
            pixels[i + 3] = glyph[3];
        }
    };
    let t = (btn / 12).max(2); // stroke thickness, scales with the bar
    let pad = btn / 4;
    // Close (X): two diagonals in [w-btn, w).
    if w >= btn {
        let x0 = w - btn;
        // X = pixels near either diagonal within the padded square.
        for yy in pad..(btn - pad) {
            for xx in (x0 + pad)..w {
                let dx = xx - (x0 + pad);
                let dy = yy - pad;
                let span = (btn - 2 * pad).max(1);
                if dx >= 0 && dx <= span && dy >= 0 && dy <= span
                    && ((dx - dy).abs() * 2 < t * 2 || (dx + dy - span).abs() * 2 < t * 2)
                {
                    dot(xx, yy);
                }
            }
        }
    }
    // Max (square outline): cell [w-2*btn, w-btn).
    if w >= 2 * btn {
        let x0 = w - 2 * btn;
        for xx in (x0 + pad)..(x0 + btn - pad) {
            for k in 0..t {
                dot(xx, pad + k);
                dot(xx, btn - pad - 1 - k);
            }
        }
        for yy in pad..(btn - pad) {
            for k in 0..t {
                dot(x0 + pad + k, yy);
                dot(x0 + btn - pad - 1 - k, yy);
            }
        }
    }
    // Min (dash): cell [w-3*btn, w-2*btn).
    if w >= 3 * btn {
        let x0 = w - 3 * btn;
        let ym = btn / 2;
        for xx in (x0 + pad)..(x0 + btn - pad) {
            for k in -(t / 2)..=(t / 2) {
                dot(xx, ym + k);
            }
        }
    }
    (pixels, w, title_h)
}

/// Theme-first cursor pixels for a Named icon: real theme bitmap +
/// true per-cursor hotspot when a theme is installed; otherwise the
/// procedural bitmap with the legacy −1 hotspot preserved.
/// Returns `(pixels, w, h, hotspot_x, hotspot_y, source_tag)`.
#[cfg(feature = "smithay_android")]
fn themed_cursor_pixels(
    theme: Option<&mut CursorThemeManager>,
    name: &str,
    scale: f64,
) -> (Vec<u8>, i32, i32, i32, i32, &'static str) {
    if let Some(mgr) = theme {
        if let Some(t) = mgr.pixels_for(name, engine_timing::now_ms_u32()) {
            return (t.pixels.clone(), t.w, t.h, t.hx, t.hy, "theme");
        }
    }
    let (pixels, w, h) = fallback_cursor_pixels_scaled(name, scale);
    // Procedural arrow bitmap tip lives at (0,0); other glyphs keep the
    // legacy centered (1,1) until the theme supplies true hotspots.
    let (hx, hy) = if name == "default" { (0, 0) } else { (1, 1) };
    (pixels, w, h, hx, hy, "procedural")
}

/// Generated 16x16 classic arrow cursor (pre-existing, untouched).
fn fallback_cursor_pixels() -> (Vec<u8>, i32, i32) {
    // 16x16 classic arrow cursor: tip at (0,0), white fill with black outline
    const W: i32 = 16;
    const H: i32 = 16;
    let mut pixels = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        // expanding arrow head (upper triangle: y <= x)
        // then tapered back edge
        let rightmost = if y < 12 {
            y
        } else if y < 14 {
            12 - (y - 12) * 2
        } else if y < 16 {
            8 - (y - 14) * 2
        } else {
            0
        };
        for x in 0..=rightmost.min(W - 1) {
            // outline: outer edge pixels are black, inner are white
            let is_outline = x == 0 || x == rightmost || y == x || (y >= 12 && x == rightmost);
            let i = ((y * W + x) * 4) as usize;
            if is_outline || rightmost == 0 || x == y {
                pixels[i] = 0;
                pixels[i + 1] = 0;
                pixels[i + 2] = 0;
            } else {
                pixels[i] = 255;
                pixels[i + 1] = 255;
                pixels[i + 2] = 255;
            }
            pixels[i + 3] = 255;
        }
    }
    (pixels, W, H)
}

/// C1: procedural dispatcher per cursor icon name (no theme/xcursor).
/// text/grab/resize generated programmatically; unknown → arrow.
fn fallback_cursor_pixels_for(name: &str) -> (Vec<u8>, i32, i32) {
    match name {
        "text" | "vertical-text" => procedural_ibeam_pixels(),
        "grab" | "grabbing" | "move" | "all-scroll" | "all-resize" | "dnd-ask" => {
            procedural_grab_pixels()
        }
        "e-resize" | "w-resize" | "ew-resize" | "col-resize" => procedural_resize_h_pixels(),
        "n-resize" | "s-resize" | "ns-resize" | "row-resize" => procedural_resize_v_pixels(),
        "ne-resize" | "sw-resize" | "nesw-resize" => procedural_resize_d1_pixels(),
        "nw-resize" | "se-resize" | "nwse-resize" => procedural_resize_d2_pixels(),
        "crosshair" | "cell" => procedural_cross_pixels(),
        "wait" | "progress" | "not-allowed" | "no-drop" => procedural_wait_pixels(),
        _ => fallback_cursor_pixels(),
    }
}

/// C8: scale procedural 16px glyph by output scale (nearest-neighbor,
/// no blur). scale<=1.5 → 16px, <=2.5 → 32px, else 48px.
fn fallback_cursor_pixels_scaled(name: &str, scale: f64) -> (Vec<u8>, i32, i32) {
    let (base, w, h) = fallback_cursor_pixels_for(name);
    let factor: i32 = if scale <= 1.5 { 1 } else if scale <= 2.5 { 2 } else { 3 };
    if factor == 1 {
        return (base, w, h);
    }
    let nw = w * factor;
    let nh = h * factor;
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let sx = x / factor;
            let sy = y / factor;
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((y * nw + x) * 4) as usize;
            out[di..di + 4].copy_from_slice(&base[si..si + 4]);
        }
    }
    (out, nw, nh)
}

fn proc_canvas() -> (Vec<u8>, i32, i32) {
    (vec![0u8; (16 * 16 * 4) as usize], 16, 16)
}

fn proc_dot(pixels: &mut [u8], x: i32, y: i32, c: [u8; 4]) {
    if x < 0 || y < 0 || x >= 16 || y >= 16 {
        return;
    }
    let i = ((y * 16 + x) * 4) as usize;
    pixels[i..i + 4].copy_from_slice(&c);
}

fn procedural_ibeam_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    let blk = [0u8, 0, 0, 255];
    for y in 2..14 {
        proc_dot(&mut p, 8, y, wht);
        proc_dot(&mut p, 7, y, blk);
    }
    for x in 5..=10 {
        proc_dot(&mut p, x, 2, wht);
        proc_dot(&mut p, x, 13, wht);
    }
    (p, w, h)
}

fn procedural_grab_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    let blk = [0u8, 0, 0, 255];
    for x in 3..=12 {
        proc_dot(&mut p, x, 4, blk);
        proc_dot(&mut p, x, 11, blk);
        for y in 5..=10 {
            proc_dot(&mut p, x, y, wht);
        }
    }
    for y in 4..=11 {
        proc_dot(&mut p, 3, y, blk);
        proc_dot(&mut p, 12, y, blk);
    }
    (p, w, h)
}

fn procedural_resize_h_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for x in 2..14 {
        proc_dot(&mut p, x, 7, wht);
        proc_dot(&mut p, x, 8, wht);
    }
    for (x, y) in [(2, 5), (2, 10), (13, 5), (13, 10)] {
        proc_dot(&mut p, x, y + 2, wht);
        proc_dot(&mut p, x, y + 1, wht);
    }
    // arrowheads
    for k in 0..3 {
        proc_dot(&mut p, 2 + k, 6 + k, wht);
        proc_dot(&mut p, 2 + k, 9 - k, wht);
        proc_dot(&mut p, 13 - k, 6 + k, wht);
        proc_dot(&mut p, 13 - k, 9 - k, wht);
    }
    (p, w, h)
}

fn procedural_resize_v_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for y in 2..14 {
        proc_dot(&mut p, 7, y, wht);
        proc_dot(&mut p, 8, y, wht);
    }
    for k in 0..3 {
        proc_dot(&mut p, 6 + k, 2 + k, wht);
        proc_dot(&mut p, 9 - k, 2 + k, wht);
        proc_dot(&mut p, 6 + k, 13 - k, wht);
        proc_dot(&mut p, 9 - k, 13 - k, wht);
    }
    (p, w, h)
}

fn procedural_resize_d1_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for k in 2..14 {
        proc_dot(&mut p, k, k, wht);
        proc_dot(&mut p, k, k + 1, wht);
    }
    (p, w, h)
}

fn procedural_resize_d2_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for k in 2..14 {
        proc_dot(&mut p, k, 15 - k, wht);
        proc_dot(&mut p, k, 14 - k, wht);
    }
    (p, w, h)
}

fn procedural_cross_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for k in 2..14 {
        proc_dot(&mut p, k, 8, wht);
        proc_dot(&mut p, 8, k, wht);
    }
    (p, w, h)
}

fn procedural_wait_pixels() -> (Vec<u8>, i32, i32) {
    let (mut p, w, h) = proc_canvas();
    let wht = [255u8, 255, 255, 255];
    for (x, y) in [(8, 3), (11, 5), (12, 8), (11, 11), (8, 12), (5, 11), (4, 8), (5, 5)] {
        proc_dot(&mut p, x, y, wht);
    }
    (p, w, h)
}

// ── IME notification ─────────────────────────────────────────────────────────

#[cfg(feature = "smithay_android")]
fn notify_android_ime(show: bool) {
    use std::sync::atomic::Ordering;
    static LAST_IME_STATE: AtomicBool = AtomicBool::new(false);
    if LAST_IME_STATE.swap(show, Ordering::Relaxed) == show {
        return;
    }
    crate::android::bridge_clipboard::set_ime_visible(show);
}
