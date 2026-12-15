use crate::android::backend::wayland::engine_timing;
#[cfg(feature = "smithay_android")]
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::input::{RoutedInputEvent, TouchPoint};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::{AndroidSeatRuntime, TouchMoveGrab, WinlandInputMode};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::shell::WindowElement;
#[cfg(feature = "smithay_android")]
use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState};
#[cfg(feature = "smithay_android")]
use smithay::desktop::space::SpaceElement;
use smithay::desktop::PopupManager;
#[cfg(feature = "smithay_android")]
use smithay::input::keyboard::{FilterResult, Layout};
#[cfg(feature = "smithay_android")]
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, MotionEvent as PointerMotionEvent,
    RelativeMotionEvent,
};
#[cfg(feature = "smithay_android")]
use smithay::input::touch::{DownEvent, MotionEvent as TouchMotionEvent, UpEvent};
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_server::Resource;
#[cfg(feature = "smithay_android")]
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
#[cfg(feature = "smithay_android")]
use smithay::wayland::shell::xdg::SurfaceCachedState;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};
#[cfg(feature = "smithay_android")]
use smithay::wayland::compositor;
use smithay::wayland::seat::WaylandFocus;
#[cfg(feature = "smithay_android")]
use smithay::wayland::xwayland_shell::XWAYLAND_SHELL_ROLE;

#[cfg(feature = "smithay_android")]
fn is_xwayland_surface(surface: &WlSurface) -> bool {
    compositor::get_role(surface) == Some(XWAYLAND_SHELL_ROLE)
}

// ── Public re-exports (used externally from smithay_runtime) ─────────────────

#[cfg(feature = "smithay_android")]
pub use xkbcommon::xkb::{
    Context as XkbContext, Keymap as XkbKeymap, KeymapCompileFlags as XkbKeymapCompileFlags,
};

// ── Input routing and focus management ───────────────────────────────────────

/// Last pointer-clamp bounds already logged (packed w/h). The clamp log
/// below fires only when the live output size actually changes (e.g.
/// rotation) — never per mouse-move.
#[cfg(feature = "smithay_android")]
static LAST_CLAMP_BOUNDS: AtomicU64 = AtomicU64::new(u64::MAX);

/// SSD titlebar/button zones for server-decorated X11 windows (Phase-A
/// hit-test only). Right-to-left priority so narrow windows degrade
/// gracefully instead of producing negative zones.
#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SsdHit {
    Close,
    Max,
    Min,
    Move,
    None,
}

#[cfg(feature = "smithay_android")]
impl SsdHit {
    /// Theme button letter for the pressed-variant lookup (v1 set).
    pub(crate) fn theme_letter(self) -> Option<char> {
        match self {
            SsdHit::Close => Some('C'),
            SsdHit::Max => Some('M'),
            SsdHit::Min => Some('H'),
            _ => None,
        }
    }
}

#[cfg(feature = "smithay_android")]
impl AndroidSeatRuntime {
    /// Focus next/previous alive window.
    pub(crate) fn cycle_window_focus(&mut self, direction: i32) {
        let alive: Vec<WlSurface> = self
            .space
            .elements()
            .filter_map(|elem| elem.0.wl_surface().map(|s| s.as_ref().clone()))
            .collect();

        if alive.len() < 2 {
            return;
        }

        let current_idx = self
            .focused_surface
            .as_ref()
            .and_then(|f| alive.iter().position(|s| s == f))
            .unwrap_or(0);

        let next_idx = if direction >= 0 {
            (current_idx + 1) % alive.len()
        } else {
            (current_idx + alive.len() - 1) % alive.len()
        };

        let _ = self.apply_focus_candidate("gesture_swipe_cycle", Some(alive[next_idx].clone()));
    }

    /// Current output scale: divide raw touch/pointer pixels by this to get Logical coords.
    fn output_scale(&self) -> f64 {
        self.output.current_scale().fractional_scale().max(0.1)
    }

    /// C3: server-side hover resize glyph (procedural-only).
    /// Only when no grab, no pressed button, non-Touch, and no live
    /// client Surface cursor. Sets Named resize/Default; never touches
    /// Surface. ±2px hysteresis via EDGE band to avoid ping-pong.
    fn update_hover_cursor(&mut self, location: Point<f64, Logical>) {
        if self.current_input_mode == WinlandInputMode::Touch {
            return;
        }
        if self.touch_move_grab.is_some() || self.pointer_move_grab.is_some() {
            return;
        }
        if self.pointer_button_pressed {
            return;
        }
        if matches!(self.cursor_status, Some(CursorImageStatus::Surface(_))) {
            return;
        }
        let hit = self.space.element_under(location).and_then(|(elem, _)| {
            let wl = elem.0.wl_surface().map(|s| s.as_ref().clone())?;
            if !self.wl_to_window.contains_key(&wl) {
                return None;
            }
            let geo = self.space.element_geometry(elem)?;
            Some((wl, geo.loc, geo.size))
        });
        let Some((wl, origin, size)) = hit else {
            // Not over a window: reset a stale resize glyph to Default.
            if let Some(CursorImageStatus::Named(icon)) = &self.cursor_status {
                let n = icon.name();
                if n.contains("resize") || n == "all-scroll" {
                    self.cursor_status = Some(CursorImageStatus::Named(CursorIcon::Default));
                    self.last_cursor_mode = "hover:default".to_string();
                }
            }
            return;
        };
        let rel_x = location.x as i32 - origin.x;
        let rel_y = location.y as i32 - origin.y;
        let (ext_l, ext_t, ext_r, ext_b) = self.resize_margin_extents(&wl);
        if rel_x < -ext_l || rel_y < -ext_t || rel_x >= size.w + ext_r || rel_y >= size.h + ext_b {
            return;
        }
        // Unified narrow band (Phase-A): same zones as the arm paths.
        let (left, right, top, bottom) = self.frame_zones(rel_x, rel_y, size.w, size.h, ext_l, ext_t, ext_r, ext_b);
        let icon = if (left && top) || (right && bottom) {
            CursorIcon::NwseResize
        } else if (right && top) || (left && bottom) {
            CursorIcon::NeswResize
        } else if left || right {
            CursorIcon::EwResize
        } else if top || bottom {
            CursorIcon::NsResize
        } else {
            // Interior: reset stale resize glyph only.
            if let Some(CursorImageStatus::Named(cur)) = &self.cursor_status {
                let n = cur.name();
                if n.contains("resize") {
                    self.cursor_status = Some(CursorImageStatus::Named(CursorIcon::Default));
                    self.last_cursor_mode = "hover:default".to_string();
                }
            }
            return;
        };
        let need = match &self.cursor_status {
            Some(CursorImageStatus::Named(cur)) => *cur != icon,
            _ => true,
        };
        if need {
            self.cursor_status = Some(CursorImageStatus::Named(icon));
            self.last_cursor_mode = format!("hover:{:?}", icon);
        }
    }

    /// Convert raw Android pixel coordinates to smithay Logical coordinates using current output scale.
    fn logical_pt(&self, x: f32, y: f32) -> Point<f64, Logical> {
        let s = self.output_scale();
        ((x as f64) / s, (y as f64) / s).into()
    }

    pub(crate) fn choose_focus_candidate(&self) -> Option<WlSurface> {
        self.space
            .elements()
            .rev()
            .filter_map(|elem| elem.0.wl_surface().map(|s| s.as_ref().clone()))
            .find(|s| s.is_alive())
            .or_else(|| {
                self.focused_surface
                    .as_ref()
                    .filter(|s| s.is_alive())
                    .cloned()
            })
    }

    /// Layer-shell surface under a point via LayerMap (single source of
    /// truth). Returns (surface, position, above_windows): Overlay/Top sit
    /// above windows, Bottom/Background below them. Unified render/input
    /// order: Overlay→Top→windows→Bottom→Background.
    /// Hit rect == render rect: the CLAMPED arranged quad (not bbox, not
    /// unclamped geometry). Stale arrange output otherwise leaves a ghost
    /// hot zone where the widget used to be (right-side panel drift) while
    /// the visible widget is dead — and vice versa. Fully-skipped layers
    /// (off-screen) are untouchable, same as render.
    fn layer_surface_at(
        &self,
        pt: Point<f64, Logical>,
    ) -> Option<(WlSurface, (i32, i32), bool)> {
        use smithay::desktop::layer_map_for_output;
        use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;
        let (lx, ly) = (pt.x as i32, pt.y as i32);
        // No nested LayerMap lock (std Mutex, non-reentrant): collect the
        // wl list per kind FIRST, drop the guard, THEN clamp each entry.
        // Holding `map` while clamped_layer_rect_for_wl re-locks the same
        // mutex deadlocks the thread on the first mapped layer.
        // Above-windows layers first (topmost wins: layers_on().rev(),
        // the same order layer_under uses internally).
        for layer_kind in [WlrLayer::Overlay, WlrLayer::Top] {
            let wls: Vec<WlSurface> = {
                let map = layer_map_for_output(&self.output);
                map.layers_on(layer_kind).rev().map(|l| l.wl_surface().clone()).collect()
            };
            for wl in wls {
                if let Some((qx, qy, qw, qh)) = self.clamped_layer_rect_for_wl(&wl) {
                    if lx >= qx && lx < qx + qw && ly >= qy && ly < qy + qh {
                        return Some((wl, (qx, qy), true));
                    }
                }
            }
        }
        // Below-windows fallback: Top-most Bottom, then Background.
        for layer_kind in [WlrLayer::Bottom, WlrLayer::Background] {
            let wls: Vec<WlSurface> = {
                let map = layer_map_for_output(&self.output);
                map.layers_on(layer_kind).rev().map(|l| l.wl_surface().clone()).collect()
            };
            for wl in wls {
                if let Some((qx, qy, qw, qh)) = self.clamped_layer_rect_for_wl(&wl) {
                    if lx >= qx && lx < qx + qw && ly >= qy && ly < qy + qh {
                        return Some((wl, (qx, qy), false));
                    }
                }
            }
        }
        None
    }

    /// Surface origin for pointer-focus tuples: popups first (they live
    /// in neither wl_to_window nor desktop_layers, and their origin
    /// includes the content-offset correction), then space windows,
    /// then LayerMap geometry, else (0,0). Without the popup branch,
    /// clicks on menus land offset by the content margin client-side.
    /// Without the layer fallback, clicks on panels land wrong too.
    fn surface_origin_of(&self, wl: &WlSurface) -> Option<Point<f64, Logical>> {
        // Window subsurfaces (bar/shadow in the parent's tree): absolute
        // origin straight from the rect map (hit-test focuses them directly).
        if let Some((x, y, _, _, _, _, _)) = self.subsurface_rects.get(wl) {
            return Some((*x as f64, *y as f64).into());
        }
        // Unknown origin must be explicit None, never silent (0,0).
        if !wl.is_alive() {
            log::debug!("OriginDrop: dead wl={:?}", wl.id());
            return None;
        }
        if let Some((_, r)) = self
            .all_popup_rects()
            .into_iter()
            .find(|(w, _)| w == wl)
        {
            return Some((r.loc.x as f64, r.loc.y as f64).into());
        }
        if let Some(window) = self.wl_to_window.get(wl).cloned() {
            if let Some(loc) = self.space.element_location(&WindowElement(window.clone())) {
                // Render origin = element_location − geometry.loc (عقد smithay:
                // surface-local = global − offset، وoffset هو أصل السطح لا L).
                // geoloc==0 → مطابق bit-for-bit للسلوك الحالي (كل 9/9 آمنة).
                let geo = window.geometry().loc;
                let origin: Point<f64, Logical> =
                    ((loc.x - geo.x) as f64, (loc.y - geo.y) as f64).into();
                return Some(origin);
            }
        }
        if let Some((x, y)) = self.layer_origin_for_wl(wl) {
            // Stale-zone guard: only trust geometry for a still-mapped layer.
            if self.desktop_layers.contains_key(wl) {
                return Some((x as f64, y as f64).into());
            }
        }
        // Unmanaged branch (X11 menus/tooltips/drag icons): same single
        // source as render+hit. Without this, motion focus is None (leave),
        // smithay drops the button, and menus are visible-but-untouchable.
        // Empty desktop still falls through to None (Gap-1 intact).
        if self.unmanaged_surfaces.contains(wl) {
            let (x, y) = self.unmanaged_origin(wl);
            return Some((x as f64, y as f64).into());
        }
        log::debug!("OriginDrop: unknown wl={:?} desc={}", wl.id(), self.describe_surface(wl));
        None
    }

    /// Hit-test focus at an already-logical point. Takes LOGICAL units
    /// (divide once at the call site with logical_pt); dividing again
    /// here drifted focus by raw/scale^2 at scale != 1.0.
    /// Topmost above-subsurface of a space window containing pt (draw
    /// order among above-subs = later seq on top). Input-transparent
    /// regions (shadow) never win. None = the window itself / fallthrough.
    fn window_subsurface_at(
        &self,
        root: &WlSurface,
        pt: Point<f64, Logical>,
    ) -> Option<WlSurface> {
        let mut best: Option<(u32, WlSurface)> = None;
        for (sub, rect) in &self.subsurface_rects {
            let (rx, ry, rw, rh, above, rroot, seq) = rect;
            if !above || rroot != root {
                continue;
            }
            if *rw <= 0 || *rh <= 0 {
                continue;
            }
            let lx = pt.x as i32 - rx;
            let ly = pt.y as i32 - ry;
            if lx < 0 || ly < 0 || lx >= *rw || ly >= *rh {
                continue;
            }
            // Input-region gate (shadow = empty region → falls through).
            let sensitive =
                smithay::wayland::compositor::with_states(sub, |states| {
                    let mut attrs = states.cached_state.get::<
                        smithay::wayland::compositor::SurfaceAttributes,
                    >();
                    match attrs.current().input_region {
                        None => true,
                        Some(ref region) => region.contains(
                            smithay::utils::Point::<i32, smithay::utils::Logical>::from((lx, ly)),
                        ),
                    }
                });
            if !sensitive {
                continue;
            }
            if best.as_ref().map_or(true, |(s, _)| *seq > *s) {
                best = Some((*seq, sub.clone()));
            }
        }
        best.map(|(_, w)| w)
    }

    pub(crate) fn choose_focus_at_point(&self, pt: Point<f64, Logical>) -> Option<WlSurface> {
        let point = pt;
        // Open menus receive focus before anything beneath them.
        if let Some(wl) = self.popup_surface_at(point) {
            return Some(wl);
        }
        // Floating unmanaged surfaces (X11 tooltips/menus/drag icons):
        // not in Space, so element_under never sees them. They render
        // above windows — test them before windows.
        if let Some(wl) = self.unmanaged_surface_at(point) {
            return Some(wl);
        }
        // A panel overlapping a window wins the tap (Top/Overlay layers
        // render above windows; Bottom/Background below them).
        let layer_hit = self.layer_surface_at(point);
        if let Some((wl, _, true)) = &layer_hit {
            return Some(wl.clone());
        }
        if let Some(hit) = self
            .space
            .element_under(point)
            .and_then(|(elem, _)| elem.0.wl_surface().map(|s| s.as_ref().clone()))
        {
            // Subsurface tree first: an above-decoration (bar) under the
            // point wins over window content; input-transparent regions
            // (shadow) fall through to the window itself below.
            if let Some(sub) = self.window_subsurface_at(&hit, point) {
                return Some(sub);
            }
            return Some(hit);
        }
        // Desktop background / bottom bars last.
        if let Some((wl, _, _)) = layer_hit {
            return Some(wl);
        }
        self.choose_focus_candidate()
    }

    pub(crate) fn apply_forced_focus_at(
        &mut self,
        reason: &str,
        pt: Point<f64, Logical>,
    ) -> Option<WlSurface> {
        let candidate = self.choose_focus_at_point(pt);
        self.apply_focus_candidate(reason, candidate)
    }

    pub(crate) fn apply_forced_focus(&mut self, reason: &str) -> Option<WlSurface> {
        let candidate = self.choose_focus_candidate();
        self.apply_focus_candidate(reason, candidate)
    }

    /// DIAG-ONLY: stamp the last input event kind (called from down/move/
    /// up/cancel entry points). Read inside DndDiag callbacks to tell
    /// "fingers died first" apart from "abort came unprovoked".
    pub(crate) fn note_input(&mut self, kind: &'static str) {
        self.dnd_last_input = (kind, std::time::Instant::now());
    }

    /// DIAG-ONLY: one-line DnD abort context. `validated` meaningful for
    /// DROPPED only (passed false from CANCELLED).
    pub(crate) fn dnd_state_line(&self, validated: bool, location: Point<f64, Logical>) -> String {
        let focus = self
            .focused_surface
            .as_ref()
            .map(|wl| self.describe_surface(wl))
            .unwrap_or_else(|| "none".to_string());
        let since_press = self
            .dnd_last_press_at
            .map(|t| format!("{}ms", t.elapsed().as_millis()))
            .unwrap_or_else(|| "never".to_string());
        let (last_kind, last_at) = &self.dnd_last_input;
        format!(
            "validated={} focus={} pressed={} touches={} since_press={} last_input={}({}ms ago) at=({:.0},{:.0})",
            validated,
            focus,
            self.pointer_button_pressed,
            self.active_touch_ids.len(),
            since_press,
            last_kind,
            last_at.elapsed().as_millis(),
            location.x,
            location.y,
        )
    }

    /// Step-1 diagnosis helper: human-readable surface identity for logs.
    pub(crate) fn describe_surface(&self, wl: &WlSurface) -> String {
        if let Some(window) = self.wl_to_window.get(wl) {
            if let Some(x11) = window.x11_surface() {
                format!(
                    "x11 id={} class={:?} title={:?}",
                    x11.window_id(),
                    x11.class(),
                    x11.title()
                )
            } else if window.toplevel().is_some() {
                format!("xdg wl={:?}", wl.id())
            } else {
                format!("other wl={:?}", wl.id())
            }
        } else if self.desktop_layers.contains_key(wl) {
            format!("layer wl={:?}", wl.id())
        } else {
            format!("unknown wl={:?}", wl.id())
        }
    }

    /// Hit-test trace: replicates Space::element_under's two stages per
    /// element (bbox filter, then input-region) so a tap test shows
    /// exactly why an X11 window is missed. Call on tap paths BEFORE
    /// apply_forced_focus_at.
    pub(crate) fn log_hit_test(&self, reason: &str, point: Point<f64, Logical>) {
        log::debug!(
            "HitTest: reason={} point=({:.0},{:.0}) scale={:.2} elements={}",
            reason,
            point.x,
            point.y,
            self.output_scale(),
            self.space.elements().count()
        );
        for elem in self.space.elements() {
            let kind = match elem.0.wl_surface().map(|s| s.as_ref().clone()) {
                Some(wl) => match self.wl_to_window.get(&wl) {
                    Some(w) => {
                        if let Some(x11) = w.x11_surface() {
                            format!(
                                "x11 id={} class={:?}",
                                x11.window_id(),
                                x11.class()
                            )
                        } else if w.toplevel().is_some() {
                            format!("xdg wl={:?}", wl.id())
                        } else {
                            format!("other wl={:?}", wl.id())
                        }
                    }
                    None => format!("untracked wl={:?}", wl.id()),
                },
                None => "no-wl-surface".to_string(),
            };
            let lb = elem.bbox();
            let geo_loc = elem.geometry().loc;
            match self.space.element_location(&elem) {
                Some(loc) => {
                    // Absolute bbox, same formula as InnerElement::bbox.
                    let abs_x = lb.loc.x + loc.x - geo_loc.x;
                    let abs_y = lb.loc.y + loc.y - geo_loc.y;
                    let in_bbox = point.x >= abs_x as f64
                        && point.x < (abs_x + lb.size.w) as f64
                        && point.y >= abs_y as f64
                        && point.y < (abs_y + lb.size.h) as f64;
                    // Stage 2 point, same as element_under:
                    // point - render_location, render_location = loc - geo.loc.
                    let rel: Point<f64, Logical> = (
                        point.x - (loc.x - geo_loc.x) as f64,
                        point.y - (loc.y - geo_loc.y) as f64,
                    )
                        .into();
                    let surf_under = elem.is_in_input_region(&rel);
                    log::debug!(
                        "HitTest:   kind={} lbbox={}x{}+{}+{} loc={}+{} geoloc={}+{} in_bbox={} surf_under={} rel=({:.0},{:.0})",
                        kind,
                        lb.size.w,
                        lb.size.h,
                        lb.loc.x,
                        lb.loc.y,
                        loc.x,
                        loc.y,
                        geo_loc.x,
                        geo_loc.y,
                        in_bbox,
                        surf_under,
                        rel.x,
                        rel.y
                    );
                }
                None => {
                    log::debug!("HitTest:   kind={} UNPOSITIONED", kind);
                }
            }
        }
        // Layer-shell pass (the panel blind spot): arranged vs clamped
        // rect per layer + contains, so a tap test shows exactly why a
        // panel widget is missed. Silent math, debug log here only.
        for (wl, handle) in &self.desktop_layers {
            let arranged = self.layer_geometry_for_wl(wl)
                .map(|(x, y, w, h)| format!("{},{}+{}x{}", x, y, w, h))
                .unwrap_or_else(|| "?".to_string());
            let clamped = self.clamped_layer_rect_for_wl(wl)
                .map(|(x, y, w, h)| format!("{},{}+{}x{}", x, y, w, h))
                .unwrap_or_else(|| "skip".to_string());
            let in_hit = self.clamped_layer_rect_for_wl(wl).map_or(false, |(qx, qy, qw, qh)| {
                let (lx, ly) = (point.x as i32, point.y as i32);
                lx >= qx && lx < qx + qw && ly >= qy && ly < qy + qh
            });
            log::debug!(
                "HitTest:   kind=layer wl={:?} layer={:?} arranged={} clamped={} in_hit={}",
                wl.id(),
                handle.layer(),
                arranged,
                clamped,
                in_hit,
            );
        }
        // DIAG-ONLY popup pass: every live popup rect + contains, so a tap
        // on a misplaced submenu shows whether hit matches the visible menu.
        for (wl, r) in self.all_popup_rects() {
            let (lx, ly) = (point.x as i32, point.y as i32);
            let in_hit = lx >= r.loc.x
                && lx < r.loc.x + r.size.w
                && ly >= r.loc.y
                && ly < r.loc.y + r.size.h;
            log::debug!(
                "PopupDiag: TAG={} hit_test wl={:?} rect={},{}+{}x{} in_hit={}",
                crate::android::backend::wayland::seat::diag_test_tag()
                    .unwrap_or_else(|| "AUTO".to_string()),
                wl.id(),
                r.loc.x,
                r.loc.y,
                r.size.w,
                r.size.h,
                in_hit,
            );
        }
    }

    pub(crate) fn apply_focus_candidate(
        &mut self,
        reason: &str,
        candidate: Option<WlSurface>,
    ) -> Option<WlSurface> {
        let Some(target) = candidate.clone() else {
            self.last_focus_decision = format!(
                "reason={} action=no-surface windows={} had_focus={}",
                reason,
                self.space.elements().count(),
                self.focused_surface.is_some()
            );
            // #2: سطح أخير على مكتب فارغ — مسح تركيز الكيبورد أيضًا
            // (لا تركيز معلق على ميت/غائب).
            if let Some(keyboard) = self.keyboard.clone() {
                keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
            }
            return None;
        };

        // InteractiveMode freeze (labwc seat_focus guard): never switch focus
        // mid move/resize grab. choose_focus_at_point stays untouched.
        if self.has_active_grab()
            && self.focused_surface.as_ref() != Some(&target)
            && !reason.starts_with("popup_")
            && reason != "session_unlock"
        {
            self.last_focus_decision = format!(
                "reason={} action=suppressed_during_grab windows={}",
                reason,
                self.space.elements().count(),
            );
            return self.focused_surface.clone();
        }

        let switched = self.focused_surface.as_ref() != Some(&target);

        let old_focused = self.focused_surface.clone();
        if switched {
            if let Some(old_surface) = &old_focused {
                if let Some(old_window) = self.wl_to_window.get(old_surface) {
                    old_window.set_activated(false);
                    // Flip-only configure: re-sending an unchanged Activated
                    // state on every edge crossing storms fragile clients
                    // (hover jitter at a panel edge = configure ping-pong =
                    // visible flicker as the panel repaints each configure).
                    if let Some(toplevel) = old_window.toplevel() {
                        let was_active = toplevel.with_pending_state(|s| {
                            s.states.contains(xdg_toplevel::State::Activated)
                        });
                        if was_active {
                            toplevel.send_configure();
                        }
                    }
                }
            }
        }

        self.focused_surface = Some(target.clone());

        // Menus always show a cursor (once per focus switch, non-repetitive):
        // X11 menus can't send images and a Hidden inherited from typing
        // elsewhere must not leak onto a newly focused menu. Explicit Hidden
        // sent by the menu's own client afterwards is still honored.
        // Touch mode stays deliberately cursorless.
        if switched
            && self.current_input_mode != WinlandInputMode::Touch
            && self.cursor_status.is_none()
            && (self.popups.find_popup(&target).is_some()
                || self.unmanaged_surfaces.contains(&target))
        {
            self.cursor_status = Some(CursorImageStatus::default_named());
            log::debug!("CursorMenu: default arrow for newly focused menu");
        }

        if let Some(window) = self.wl_to_window.get(&target) {
            window.set_activated(true);
            if let Some(toplevel) = window.toplevel() {
                let is_active = toplevel.with_pending_state(|s| {
                    s.states.contains(xdg_toplevel::State::Activated)
                });
                if !is_active {
                    toplevel.send_configure();
                }
            }
        }

        if let Some(keyboard) = self.keyboard.clone() {
            keyboard.set_focus(self, Some(target.clone()), SERIAL_COUNTER.next_serial());
        }

        // Taskbars track Activated via foreign-toplevel: resend both ends
        // of a focus switch so tasklist buttons update immediately.
        if switched {
            if let Some(old_surface) = &old_focused {
                if old_surface != &target {
                    self.wlr_resend_states(old_surface);
                }
            }
            self.wlr_resend_states(&target);
        }

        self.last_focus_decision = format!(
            "reason={} action=focused switched={} windows={}",
            reason,
            switched,
            self.space.elements().count()
        );
        // Step-1 diagnosis: make focus decisions visible in logcat so a tap
        // test shows exactly which surface took focus (live vs stale X11 wl).
        // Describe the target: X11 id/class/title, xdg app surface, or layer.
        let target_desc = if let Some(window) = self.wl_to_window.get(&target) {
            if let Some(x11) = window.x11_surface() {
                format!(
                    "x11 id={} class={:?} title={:?}",
                    x11.window_id(),
                    x11.class(),
                    x11.title()
                )
            } else if window.toplevel().is_some() {
                format!("xdg wl={:?}", target.id())
            } else {
                format!("other wl={:?}", target.id())
            }
        } else if self.desktop_layers.contains_key(&target) {
            format!("layer wl={:?}", target.id())
        } else {
            format!("unknown wl={:?}", target.id())
        };
        log::debug!("FocusDecision: {} target={}", self.last_focus_decision, target_desc);

        Some(target)
    }

    pub(crate) fn ensure_focus_for_non_pointer(&mut self, reason: &str) {
        if self.focused_surface.is_none() {
            let _ = self.apply_forced_focus(reason);
        }
    }

    pub(crate) fn clear_input_state(&mut self) {
        self.active_touch_ids.clear();
        self.swipe_starts.clear();
        self.swipe_cycle_armed = false;
        self.last_window_cycle_ms = 0;
        self.trackpad_anchor = None;
        self.trackpad_moved = false;
        self.trackpad_dragging = false;
        self.trackpad_tap_fingers.clear();
        self.trackpad_hold_start_ms = 0;
        self.popup_grab_active = false;
        self.popup_grab_surface = None;
        self.primary_touch_id = None;
        self.touch_move_grab = None;
        self.pointer_move_grab = None;
        self.interactive_mode = crate::android::backend::wayland::seat::InteractiveMode::Passthrough;
        self.grab_source = None;
        self.ssd_armed = None;
        log::info!("SmithayRuntime: input state cleared");
    }

    pub(crate) fn update_modifier_state_from_android_key(
        &mut self,
        keycode: i32,
        is_down: bool,
    ) -> bool {
        let before = self.android_modifiers;
        match keycode {
            57 | 58 => self.android_modifiers.alt = is_down,
            59 | 60 => self.android_modifiers.shift = is_down,
            113 | 114 => self.android_modifiers.ctrl = is_down,
            117 | 118 => self.android_modifiers.logo = is_down,
            115 if is_down => self.android_modifiers.caps_lock = !self.android_modifiers.caps_lock,
            143 if is_down => self.android_modifiers.num_lock = !self.android_modifiers.num_lock,
            _ => {}
        }

        self.android_modifiers != before
    }

    pub(crate) fn sync_keyboard_modifiers(&mut self, reason: &str) {
        let Some(keyboard) = self.keyboard.clone() else {
            return;
        };

        let changed_mask = keyboard.set_modifier_state(self.android_modifiers);
        if changed_mask != 0 {
            keyboard.advertise_modifier_state(self);
            self.last_seat_dispatch = format!(
                "mods_sync reason={} mask={} shift={} ctrl={} alt={} logo={} caps={} num={}",
                reason,
                changed_mask,
                self.android_modifiers.shift,
                self.android_modifiers.ctrl,
                self.android_modifiers.alt,
                self.android_modifiers.logo,
                self.android_modifiers.caps_lock,
                self.android_modifiers.num_lock
            );
        }
    }

    fn dispatch_touch_down(&mut self, id: i32, point: &TouchPoint) {
        // Popup dismissal (shared helper also used by tap/click paths,
        // which otherwise never dismiss stale menus).
        let pt = self.logical_pt(point.x, point.y);
        if self.dismiss_popup_if_outside(pt) {
            self.last_seat_dispatch = format!("popup_dismiss id={}", id);
        }

        // Touch-only mode: no gesture_target interception.
        // All touch events pass through the pointer path to labwc,
        // which handles window management (move, resize, SSD) itself.
    }

    /// Absolute on-output rectangles of all live popups (small margin).
    fn popup_hit_rects(&self) -> Vec<Rectangle<i32, Logical>> {
        self.all_popup_rects()
            .into_iter()
            .map(|(_, r)| r)
            .collect()
    }

    /// Every live popup with its absolute rect: space windows (at element
    /// origin) plus layer surfaces (at LayerMap origin). Nested submenus are
    /// included via Smithay's recursive popup trees.
    /// Origin follows the refs (niri/cosmic-comp): surface position is
    /// `parent_origin + popup_offset - popup.geometry().loc` — geometry().loc
    /// is the content offset *inside* the popup surface, not the position.
    pub(crate) fn all_popup_rects(&self) -> Vec<(WlSurface, Rectangle<i32, Logical>)> {
        let mut out = Vec::new();
        let mut parents: Vec<(WlSurface, (i32, i32))> = Vec::new();
        for (wl, window) in &self.wl_to_window {
            if let Some(loc) = self
                .space
                .element_location(&WindowElement(window.clone()))
            {
                // element_location IS already the content corner (measured
                // live: hit rect == pushed rect exactly with raw loc).
                // Layers keep their clamped origin (G=0 there) — untouched.
                parents.push((wl.clone(), (loc.x, loc.y)));
            }
        }
        for (wl, origin) in self
            .desktop_layers
            .keys()
            .filter_map(|wl| self.layer_origin_for_wl(wl).map(|o| (wl.clone(), o)))
        {
            parents.push((wl, origin));
        }
        // Per-pass visual-shift composition map (own surface -> adopted
        // TOTAL shift), filled root-first. Local only; `out` order below
        // is root-first now (was child-first): popup_surface_at picks by
        // smallest area and surface_origin_of matches per-wl, so hit
        // behavior is order-independent (only the diag key order changes).
        let mut vshift_map: std::collections::HashMap<WlSurface, (i32, i32)> =
            std::collections::HashMap::new();
        for (pwl, (ox, oy)) in parents {
            let ordered: Vec<_> = PopupManager::popups_for_surface(&pwl).collect();
            for (popup, popup_loc) in ordered.into_iter().rev() {
                // Same frame resolution as the render passes: nested popups
                // use their direct parent's screen origin + direct-relative
                // loc, so the hit rect equals the drawn quad by construction.
                let ((ox, oy), tree_loc) =
                    self.nested_popup_frame(&popup, popup_loc, &pwl, (ox, oy));
                // Prefer the IMPOSE-constrained loc (same as render passes).
                let popup_loc = self.constrained_popup_loc(&popup, tree_loc);
                let geo = popup.geometry();
                // Exact surface origin; hit box is the content rect.
                // (No margin fudge: refs use the exact rect, and the origin
                // must match pointer.motion's surface origin or highlight
                // shifts by geometry.loc.)
                // Unified slide (same helper as render + reconstrain): hit
                // rect == pushed rect by construction. Falls back to the raw
                // intent for oversized popups (legacy behavior).
                let (rx, ry) = {
                    let ix = ox + popup_loc.x - geo.loc.x;
                    let iy = oy + popup_loc.y - geo.loc.y;
                    let (bx, by) = self.slide_popup_into_usable(
                        ix,
                        iy,
                        geo.size.w.max(1),
                        geo.size.h.max(1),
                        geo.loc.x,
                        geo.loc.y,
                    )
                    .unwrap_or((ix, iy));
                    // Visual-only nested-submenu alignment (same helper as
                    // both render passes; no protocol change). Gate on the
                    // real size so zero-size popups stay untouched, exactly
                    // like the render paths.
                    let (dx, dy) = if geo.size.w > 0 && geo.size.h > 0 {
                        let total = self.submenu_visual_shift(
                            &popup, &pwl, popup_loc, geo.size.w, geo.size.h, bx, by,
                            geo.loc.x, geo.loc.y, &vshift_map,
                        );
                        vshift_map.insert(popup.wl_surface().clone(), total);
                        total
                    } else {
                        (0, 0)
                    };
                    (bx + dx, by + dy)
                };
                out.push((
                    popup.wl_surface().clone(),
                    Rectangle::new(
                        (rx, ry).into(),
                        (geo.size.w.max(1), geo.size.h.max(1)).into(),
                    ),
                ));
            }
        }
        // STG=hit + I3 + I4-hit (DIAG-ONLY, wip-popup-diag): drawn quad
        // (from the render pass watch, possibly a frame stale — noted)
        // vs this hit rect per surface, change-gated; I4 flags the same
        // surface twice in one pass. Zero behavior.
        {
            use crate::android::backend::wayland::seat::AndroidSeatRuntime as SeatRt;
            // I4-hit: duplicate wl in one pass.
            {
                let mut seen: std::collections::HashSet<String> =
                    std::collections::HashSet::new();
                for (wl, _) in &out {
                    let k = format!("{:?}", wl.id());
                    if !seen.insert(k.clone()) {
                        SeatRt::stg_inv(
                            "I4",
                            format!("frame={} dup_hit_wl={}", SeatRt::stg_frame(), k),
                        );
                    }
                }
            }
            for (wl, rect) in &out {
                let drawn = self.popup_push_watch.get(wl).copied();
                SeatRt::stg_emit(
                    format!("hit:{:?}", wl.id()),
                    format!(
                        "id={:?} drawn={} hit=({},{})+{}x{}",
                        wl.id(),
                        drawn.map(|d| format!(
                            "({},{})+{}x{}",
                            d.0, d.1, d.2, d.3
                        )).unwrap_or_else(|| "-".to_string()),
                        rect.loc.x,
                        rect.loc.y,
                        rect.size.w,
                        rect.size.h
                    ),
                    format!(
                        "PopupDiag: STG=hit frame={} id={:?} drawn={} hit=({},{})+{}x{}",
                        SeatRt::stg_frame(),
                        wl.id(),
                        drawn.map(|d| format!(
                            "({},{})+{}x{}",
                            d.0, d.1, d.2, d.3
                        )).unwrap_or_else(|| "-".to_string()),
                        rect.loc.x,
                        rect.loc.y,
                        rect.size.w,
                        rect.size.h
                    ),
                );
                // I3: drawn vs hit must agree within 1px (stale-watch note:
                // the watch may lag one frame behind a just-moved menu).
                if let Some(d) = drawn {
                    if (d.0 - rect.loc.x).abs() > 1
                        || (d.1 - rect.loc.y).abs() > 1
                        || (d.2 - rect.size.w).abs() > 1
                        || (d.3 - rect.size.h).abs() > 1
                    {
                        SeatRt::stg_inv(
                            "I3",
                            format!(
                                "frame={} id={:?} drawn=({},{})+{}x{} hit=({},{})+{}x{}",
                                SeatRt::stg_frame(),
                                wl.id(),
                                d.0, d.1, d.2, d.3,
                                rect.loc.x, rect.loc.y, rect.size.w, rect.size.h
                            ),
                        );
                    }
                }
            }
        }
        // DIAG-ONLY cross-check: the render pass logs the pushed quad per
        // popup (render_push ... pushed=(x,y)+wxh); this logs the hit rect
        // from the SAME popup under the SAME name. Divergence between the
        // two means hit and draw disagree -> clicks land on the wrong menu
        // item even when both rects look plausible. Fired only when the
        // popup set or any rect changes (id-set keyed), so it stays quiet
        // for a steady menu and speaks for every frame a menu is moving.
        // Thread-local rather than a struct field so all_popup_rects keeps
        // its &self: the &mut borrow needed to store the fingerprint would
        // otherwise force &mut on this and its four callers
        // (surface_origin_of, popup_hit_rects, popup_origin_at,
        // log_hit_test), widening the change for a diagnostic.
        thread_local! {
            static POPUP_HIT_KEY: RefCell<Option<String>> = const { RefCell::new(None) };
        }
        {
            let mut key = String::new();
            for (wl, rect) in &out {
                key.push_str(&format!(
                    " {:?}@({},{})+{}x{}",
                    wl.id(),
                    rect.loc.x,
                    rect.loc.y,
                    rect.size.w,
                    rect.size.h
                ));
            }
            POPUP_HIT_KEY.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.as_deref() != Some(key.as_str()) {
                    *slot = Some(key.clone());
                    log::debug!("PopupDiag: TAG={} hit_rects count={} :: {}", crate::android::backend::wayland::seat::diag_test_tag().unwrap_or_else(|| "AUTO".to_string()), out.len(), key);
                }
            });
        }
        out
    }

    /// Topmost popup under a point, if any. Smallest-area match wins so a
    /// nested submenu beats its parent menu.
    fn popup_surface_at(&self, pt: Point<f64, Logical>) -> Option<WlSurface> {
        self.popup_origin_at(pt).map(|(wl, _)| wl)
    }

    /// Popup under a point plus its exact origin for focus tuples.
    /// Origin is the surface (0,0) in output coords (already exact, no margin).
    fn popup_origin_at(&self, pt: Point<f64, Logical>) -> Option<(WlSurface, (i32, i32))> {
        let (lx, ly) = (pt.x as i32, pt.y as i32);
        self.all_popup_rects()
            .into_iter()
            .filter(|(_, r)| {
                lx >= r.loc.x
                    && lx < r.loc.x + r.size.w
                    && ly >= r.loc.y
                    && ly < r.loc.y + r.size.h
            })
            .min_by_key(|(_, r)| r.size.w as i64 * r.size.h as i64)
            .map(|(wl, r)| (wl, (r.loc.x, r.loc.y)))
    }

    /// Dismiss every live popup except `keep` (used when a fresh top-level
    /// menu grabs: stale menus otherwise pile up next to the new one).
    pub(crate) fn dismiss_all_popups_except(&mut self, keep: Option<&WlSurface>) {
        let all: Vec<WlSurface> = self
            .all_popup_rects()
            .into_iter()
            .map(|(wl, _)| wl)
            .collect();
        for wl in all {
            if keep == Some(&wl) {
                continue;
            }
            self.dismiss_popup(&wl);
        }
    }

    /// Motion/press focus with popup priority: an open menu under the
    /// cursor captures hover+press before anything beneath it — single
    /// click opens, hover highlights, second click activates.
    /// Skipped entirely when no menu grab is active (fast path).
    fn motion_focus_with_popups(
        &self,
        location: Point<f64, Logical>,
        fallback: Option<(WlSurface, Point<f64, Logical>)>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if !self.popup_grab_active {
            return fallback;
        }
        if let Some((wl, (ox, oy))) = self.popup_origin_at(location) {
            return Some((wl, (ox as f64, oy as f64).into()));
        }
        fallback
    }

    /// Hover focus for button-free motion: full priority resolve
    /// (popups → top layers → windows → bottom layers → candidate).
    /// Callers must only use this when no button is held; drags keep
    /// sticky focus so the gesture target never changes mid-drag.
    /// Per-motion cost is a few small list walks (popups/layers/windows
    /// are typically <10 items); validate smoothness in manual testing.
    fn hover_focus_at(
        &self,
        pt: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.choose_focus_at_point(pt).and_then(|s| {
            self.surface_origin_of(&s).map(|o| (s, o))
        })
    }

    /// Hit-test unmanaged floating surfaces at their rendered rect:
    /// LayerMap origin for layer surfaces, else the legacy fallback slot
    /// below the top bar — mirroring render_all's unmanaged pass.
    fn unmanaged_surface_at(&self, pt: Point<f64, Logical>) -> Option<WlSurface> {
        use smithay::wayland::compositor::{with_states, SurfaceAttributes};
        use smithay::wayland::shm::with_buffer_contents;
        // Topmost unmanaged first (later entries render on top).
        for s in self.unmanaged_surfaces.iter().rev() {
            if !s.is_alive() {
                continue;
            }
            // Window-rooted subsurfaces render in their parent's tree, not
            // here (same guard as render): else their fallback rect keeps
            // swallowing clicks after the drawing is fixed.
            if self.subsurface_of_window(s) {
                continue;
            }
            // Same guard as render: a surface with a window record is
            // hit-tested via its own pass — otherwise its (0,top) ghost
            // keeps swallowing clicks after the drawing is fixed.
            if self.wl_to_window.contains_key(s) {
                continue;
            }
            // Layer surfaces and cursor images are covered by their own paths.
            if self.desktop_layers.contains_key(s) {
                continue;
            }
            // DnD icon is render-only (dedicated pass at pointer+offset):
            // it must never hit-test, or it would swallow the drop target
            // under the cursor.
            if self
                .dnd_icon
                .as_ref()
                .map(|(icon, _)| icon == s)
                .unwrap_or(false)
            {
                continue;
            }
            let is_cursor = with_states(s, |states| {
                states
                    .data_map
                    .get::<smithay::input::pointer::CursorImageSurfaceData>()
                    .is_some()
            });
            if is_cursor {
                continue;
            }
            // Same single source as render (unmanaged_origin): hit rect must
            // equal the drawn rect or menus are visible-but-untouchable.
            let (dx, dy) = self.unmanaged_origin(s);
            let dims = Self::get_surface_buffer(s).and_then(|buffer| {
                with_buffer_contents(&buffer, |_, _, info| {
                    let scale = with_states(s, |states| {
                        states
                            .cached_state
                            .get::<SurfaceAttributes>()
                            .current()
                            .buffer_scale
                            .max(1)
                    }) as f32;
                    if scale <= 0.0 {
                        return None;
                    }
                    Some((
                        (info.width as f32 / scale) as i32,
                        (info.height as f32 / scale) as i32,
                    ))
                })
                .ok()
                .flatten()
            });
            let (w, h) = match dims {
                Some((w, h)) if w > 0 && h > 0 => (w, h),
                _ => continue,
            };
            if pt.x >= dx as f64
                && pt.x < (dx + w) as f64
                && pt.y >= dy as f64
                && pt.y < (dy + h) as f64
            {
                return Some(s.clone());
            }
        }
        None
    }

    /// Raise the topmost window under a logical point (click-to-front).
    /// Popups/layers untouched; skipped while a menu grab is active.
    /// No focus change here — focus flows keep working as before.
    fn raise_window_at(&mut self, pt: Point<f64, Logical>) {
        if self.popup_grab_active {
            return;
        }
        // Freeze raise during any move/resize grab (InteractiveMode pattern).
        if self.touch_move_grab.is_some() || self.pointer_move_grab.is_some() {
            return;
        }
        let hit = self
            .space
            .element_under(pt)
            .and_then(|(elem, _)| elem.0.wl_surface().map(|s| s.as_ref().clone()));
        if let Some(wl) = hit {
            if let Some(window) = self.wl_to_window.get(&wl) {
                // Fullscreen-sized windows (wallpaper/desktop background)
                // are never raised — clicking the desktop must not cover
                // the apps above it.
                let size = window.bbox().size;
                let (uw, uh) = self.usable_screen_size();
                if size.w >= uw && size.h >= uh {
                    return;
                }
                self.space
                    .raise_element(&WindowElement(window.clone()), false);
            }
        }
    }

    /// Dismiss the grabbed popup when pressing outside every popup.
    /// Returns true if something was dismissed.
    fn dismiss_popup_if_outside(&mut self, pt: Point<f64, Logical>) -> bool {
        if !self.popup_grab_active {
            return false;
        }
        let (lx, ly) = (pt.x as i32, pt.y as i32);
        let inside = self.popup_hit_rects().iter().any(|r| {
            lx >= r.loc.x
                && lx < r.loc.x + r.size.w
                && ly >= r.loc.y
                && ly < r.loc.y + r.size.h
        });
        if inside {
            return false;
        }
        if let Some(grab_surface) = self.popup_grab_surface.clone() {
            self.dismiss_popup(&grab_surface);
        }
        self.popup_grab_active = false;
        self.popup_grab_surface = None;
        true
    }

    fn initialize_trackpad_pointer(&mut self, reason: &str) {
        if self.trackpad_pointer_initialized {
            return;
        }
        let Some(surface) = self.focused_surface.clone() else {
            return;
        };
        let scale = self.output_scale();
        let (phys_w, phys_h) = self.screen_size;
        let center = Point::<f64, Logical>::from((
            phys_w as f64 / scale / 2.0,
            phys_h as f64 / scale / 2.0,
        ));
        let Some(origin) = self.surface_origin_of(&surface) else {
            return;
        };
        let pointer = self.pointer.clone();
        // Focus may predate a client's wl_pointer resource. Smithay cannot send
        // the historical enter to that late-bound object, and a same-focus
        // motion only emits motion. One bounded leave/re-enter at Trackpad
        // initialization synchronizes the resource and provides the valid enter
        // serial required by wl_pointer.set_cursor.
        pointer.motion(
            self,
            None,
            &PointerMotionEvent {
                location: center,
                serial: SERIAL_COUNTER.next_serial(),
                time: engine_timing::now_ms_u32(),
            },
        );
        pointer.frame(self);
        pointer.motion(
            self,
            Some((surface, origin)),
            &PointerMotionEvent {
                location: center,
                serial: SERIAL_COUNTER.next_serial(),
                time: engine_timing::now_ms_u32(),
            },
        );
        pointer.frame(self);
        self.trackpad_pointer_initialized = true;
        self.injected_events += 1;
        self.last_cursor_mode = format!("trackpad:centered:{reason}");
    }

    fn handle_trackpad_down(&mut self, id: i32, point: &TouchPoint) {
        self.note_input("trackpad-down");
        self.trackpad_anchor = Some((point.x, point.y));
        if self.active_touch_ids.is_empty() {
            self.trackpad_moved = false;
            self.trackpad_dragging = false;
            self.trackpad_hold_start_ms = engine_timing::now_ms_u32();
        }
        self.active_touch_ids.insert(id);
        // Do NOT warp the pointer to the touch position. Trackpad should
        // only send relative motion; the cursor stays where it was.
        // Just ensure seat/keyboard focus is established on some surface.
        if self.focused_surface.is_none() {
            self.apply_forced_focus("trackpad_down");
        }
        self.initialize_trackpad_pointer("down");
        self.last_seat_dispatch =
            format!("trackpad_down id={} x={:.0} y={:.0}", id, point.x, point.y);
    }

    fn handle_trackpad_move(&mut self, id: i32, point: &TouchPoint) {
        self.note_input("trackpad-move");
        let Some((last_x, last_y)) = self.trackpad_anchor else {
            self.trackpad_anchor = Some((point.x, point.y));
            return;
        };

        let raw_dx = point.x - last_x;
        let raw_dy = point.y - last_y;
        self.trackpad_anchor = Some((point.x, point.y));

        if raw_dx.abs() < 0.5 && raw_dy.abs() < 0.5 {
            return;
        }

        self.trackpad_moved = true;
        let p = self.pointer.clone();

        // Long-press detection: if finger held still > 350ms, enter drag mode.
        // Drag mode keeps left button pressed so subsequent motion acts as
        // click-and-drag (text selection, window move via titlebar).
        if !self.trackpad_dragging {
            let hold_ms = engine_timing::now_ms_u32() - self.trackpad_hold_start_ms;
            if hold_ms > 350 {
                self.trackpad_dragging = true;
                self.trackpad_tap_fingers.clear();
                // Focus-before-press (tap parity): a drag press must land
                // on the window under the cursor, not a stale focus —
                // otherwise desktop-icon and client drags start on the
                // wrong surface and never recover (sticky focus).
                {
                    let cur = self.pointer.current_location();
                    self.log_hit_test("trackpad_drag_start", cur);
                    let _ = self.apply_forced_focus_at("trackpad_drag_start", cur);
                }
                // SSD bar first (rubber-band rationale): focus/store/arm the
                // bar window before the held button goes down. The Press
                // below still fires for drag mechanics; release verifies.
                let _ = self.press_ssd_bar(-1, self.pointer.current_location(), "pointer");
                p.button(
                    self,
                    &ButtonEvent {
                        serial: SERIAL_COUNTER.next_serial(),
                        time: engine_timing::now_ms_u32(),
                        button: 0x110,
                        state: ButtonState::Pressed,
                    },
                );
                p.frame(self);
                engine_timing::emit_hybrid_trace(
                    "Trackpad long-press → drag mode (button held)".to_string(),
                );
                self.last_seat_dispatch = "trackpad_drag_start".into();
                // A held left button can now drag windows by titlebar/edges.
                self.try_begin_pointer_manipulate();
            }
        }

        // Apply sensitivity and acceleration.
        // Reduced base sensitivity for precise control.
        // Base multiplier 1.5x, acceleration adds up to 3x for fast swipes.
        let speed = (raw_dx * raw_dx + raw_dy * raw_dy).sqrt();
        let accel = 1.0 + (speed / 150.0).min(2.0);
        let s = self.relative_sensitivity;
        let dx = raw_dx * 1.5 * accel * s;
        let dy = raw_dy * 1.5 * accel * s;

        // Clamp to the LIVE output mode, never a stored copy: pointer bounds
        // must always be the full screen. Reserved insets belong to window
        // placement only and must never shrink pointer travel.
        let scale = self.output_scale();
        let (phys_w, phys_h) = self
            .output
            .current_mode()
            .map(|m| (m.size.w, m.size.h))
            .unwrap_or(self.screen_size);
        let logical_w = phys_w as f64 / scale;
        let logical_h = phys_h as f64 / scale;
        // One-shot evidence log: fires only when bounds actually change.
        let key = ((phys_w as u64) << 32) | (phys_h as u64 & 0xffff_ffff);
        if LAST_CLAMP_BOUNDS.swap(key, Ordering::Relaxed) != key {
            log::info!(
                "PointerClamp: live_mode={}x{} scale={} bounds=({:.0},{:.0})",
                phys_w, phys_h, scale, logical_w, logical_h
            );
        }
        let dx_logical = dx / scale as f32;
        let dy_logical = dy / scale as f32;
        let current = p.current_location();
        let new_location = Point::<f64, Logical>::from((
            (current.x + dx_logical as f64).clamp(0.0, logical_w),
            (current.y + dy_logical as f64).clamp(0.0, logical_h),
        ));

        let pointer_focus = if self.trackpad_dragging {
            let sticky = self.focused_surface.as_ref().and_then(|s| {
                self.surface_origin_of(s).map(|o| (s.clone(), o))
            });
            self.motion_focus_with_popups(new_location, sticky)
        } else {
            self.hover_focus_at(new_location)
        };

        // Hover probe snapshot (Step-1 diagnosis): capture BEFORE p.motion
        // moves pointer_focus — owned copy, no hot-path behavior change.
        let hover_probe = pointer_focus
            .as_ref()
            .map(|(s, o)| (self.describe_surface(s), *o));

        p.motion(
            self,
            pointer_focus,
            &PointerMotionEvent {
                location: new_location,
                serial: SERIAL_COUNTER.next_serial(),
                time: engine_timing::now_ms_u32(),
            },
        );

        // Also send relative_motion for relative pointer protocol clients
        let cfocus = self
            .focused_surface
            .as_ref()
            .map(|s| (s.clone(), (0.0, 0.0).into()));
        p.relative_motion(
            self,
            cfocus,
            &RelativeMotionEvent {
                delta: (dx_logical as f64, dy_logical as f64).into(),
                delta_unaccel: (dx_logical as f64, dy_logical as f64).into(),
                utime: (engine_timing::now_ms_u32() as u64) * 1000,
            },
        );

        p.frame(self);

        // Hover probe (Step-1 diagnosis): log exactly what the client
        // receives for this motion — global logical point, focus identity,
        // surface origin, and the forwarded surface-local (sx, sy) — plus
        // who currently owns the visible cursor (Named vs client Surface).
        // Hover-only (no drag): proves cursor provenance and exposes any
        // constant origin/scale offset at window edges/corners.
        if !self.trackpad_dragging {
            if let Some((desc, o)) = hover_probe {
                let cursor_owner = match &self.cursor_status {
                    Some(CursorImageStatus::Surface(_)) => "Surface(client)".to_string(),
                    Some(CursorImageStatus::Named(icon)) => {
                        format!("Named({})", icon.name())
                    }
                    Some(CursorImageStatus::Hidden) => "Hidden".to_string(),
                    None => "None".to_string(),
                };
                log::debug!(
                    "[TrackpadHover] global=({:.1},{:.1}) focus={} origin=({:.1},{:.1}) send_sx_sy=({:.1},{:.1}) cursor={}",
                    new_location.x,
                    new_location.y,
                    desc,
                    o.x,
                    o.y,
                    new_location.x - o.x,
                    new_location.y - o.y,
                    cursor_owner,
                );
            }
        }

        engine_timing::emit_hybrid_trace(format!(
            "Trackpad {} id={} dx={:.1} dy={:.1} speed={:.0}",
            if self.trackpad_dragging {
                "drag_move"
            } else {
                "relative_move"
            },
            id,
            dx,
            dy,
            speed
        ));
        self.last_seat_dispatch = format!(
            "trackpad_{} id={} dx={:.0} dy={:.0}",
            if self.trackpad_dragging {
                "drag"
            } else {
                "move"
            },
            id,
            dx,
            dy
        );
        // Held-button drag applies an armed window manipulation (no-op if none).
        self.apply_pointer_manipulate();
    }

    fn handle_trackpad_up(&mut self, id: i32) {
        self.note_input("trackpad-up");
        let was_moving = self.trackpad_moved;
        let was_dragging = self.trackpad_dragging;
        // Aero snap before disarming (needs the grab + release point).
        if let Some(grab) = self.pointer_move_grab.clone() {
            let loc = self.pointer.current_location();
            self.snap_maximize_on_drop(&grab, loc);
        }
        // Any button release ends a window drag.
        self.disarm_pointer_manipulate();
        self.trackpad_anchor = None;
        self.trackpad_moved = false;
        self.trackpad_dragging = false;
        self.active_touch_ids.remove(&id);

        if was_dragging {
            // SSD release-confirmation first: a stationary long-press on a
            // bar button fires the action instead of a drag-end release.
            if self.fire_ssd_release(id, self.pointer.current_location()) {
                self.trackpad_dragging = false;
                self.trackpad_tap_fingers.clear();
                self.pointer_button_pressed = false;
                return;
            }
            // Release held button from drag mode
            let p = self.pointer.clone();
            p.button(
                self,
                &ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: engine_timing::now_ms_u32(),
                    button: 0x110,
                    state: ButtonState::Released,
                },
            );
            p.frame(self);
            self.trackpad_tap_fingers.clear();
            engine_timing::emit_hybrid_trace("Trackpad drag→release".to_string());
            self.last_seat_dispatch = "trackpad_drag_end".into();
        } else if !was_moving {
            self.trackpad_tap_fingers.push(id);
            if self.active_touch_ids.is_empty() {
                let tap_count = self.trackpad_tap_fingers.len();
                self.trackpad_tap_fingers.clear();
                let p = self.pointer.clone();

                // Differentiate quick tap vs long-press:
                //   Quick tap (< 250ms): tap → left button click
                //   Long press (>= 400ms): hold+lift → right button click
                let hold_ms = engine_timing::now_ms_u32() - self.trackpad_hold_start_ms;
                let is_long_press = tap_count == 1 && hold_ms >= 400;

                let click_time = engine_timing::now_ms_u32();
                let button = if is_long_press || tap_count >= 2 {
                    0x111
                } else {
                    0x110
                };
                // Click-to-focus (layer-aware): panels and desktop icons
                // must receive focus or clicks land on the wrong surface.
                // Motion before button (abs-down parity): pointer focus must
                // land on the tapped surface — popup origin included — or
                // the click inherits stale motion focus and lands offset.
                {
                    let cur = self.pointer.current_location();
                    self.log_hit_test("trackpad_tap", cur);
                    let tapped = self.apply_forced_focus_at(
                        "trackpad_tap",
                        cur,
                    );
                    let pointer_focus = tapped.as_ref().and_then(|s| {
                        self.surface_origin_of(s).map(|o| (s.clone(), o))
                    });
                    let pointer_focus = self.motion_focus_with_popups(cur, pointer_focus);
                    match &pointer_focus {
                        Some((s, o)) => log::debug!(
                            "SendPtr: tap focus={} origin=({:.0},{:.0}) at=({:.0},{:.0}) sx={:.0} sy={:.0}",
                            self.describe_surface(s), o.x, o.y, cur.x, cur.y,
                            cur.x - o.x, cur.y - o.y
                        ),
                        None => log::debug!(
                            "SendPtr: tap focus=NONE at=({:.0},{:.0})",
                            cur.x, cur.y
                        ),
                    }

        p.motion(
                        self,
                        pointer_focus.clone(),
                        &PointerMotionEvent {
                            location: cur,
                            serial: SERIAL_COUNTER.next_serial(),
                            time: click_time,
                        },
                    );
                    p.frame(self);
                    // Gap-1 coverage (labwc cursor.c:1200): motion with None ==
                    // leave is legal, but buttons must never be forwarded,
                    // raised, or armed without focus. Press+Release are
                    // paired below, so dropping both keeps balance.
                    if pointer_focus.is_none() {
                        log::debug!(
                            "DropBtn: trackpad_tap no-focus at=({:.0},{:.0}) (focus=NONE)",
                            cur.x, cur.y
                        );
                        self.last_seat_dispatch =
                            format!("trackpad_tap_dropped_no_focus id={}", id);
                        return;
                    }
                }
                // SSD single-point tap (j): tap without movement means
                // down≈up≈cursor — act directly on a button, skip the click.
                if let Some((wl, zone)) = self.ssd_bar_at_point(self.pointer.current_location()) {
                    self.act_ssd_button(wl, zone, id);
                    return;
                }
                // Click-to-front at the cursor before pressing.
                self.raise_window_at(self.pointer.current_location());
                // Taps outside any popup dismiss a stale menu first.
                self.dismiss_popup_if_outside(self.pointer.current_location());
                p.button(
                    self,
                    &ButtonEvent {
                        serial: SERIAL_COUNTER.next_serial(),
                        time: click_time,
                        button,
                        state: ButtonState::Pressed,
                    },
                );
                p.frame(self);
                p.button(
                    self,
                    &ButtonEvent {
                        serial: SERIAL_COUNTER.next_serial(),
                        time: click_time,
                        button,
                        state: ButtonState::Released,
                    },
                );
                p.frame(self);
                if tap_count >= 2 {
                    engine_timing::emit_hybrid_trace(
                        "Trackpad two-finger tap→right-click".to_string(),
                    );
                    self.last_seat_dispatch = "trackpad_two_finger_tap".into();
                } else if is_long_press {
                    engine_timing::emit_hybrid_trace("Trackpad long-press→right-click".to_string());
                    self.last_seat_dispatch = "trackpad_long_press".into();
                } else {
                    engine_timing::emit_hybrid_trace(format!("Trackpad tap→click id={}", id));
                    self.last_seat_dispatch = format!("trackpad_tap id={}", id);
                }
            }
        } else {
            self.trackpad_tap_fingers.clear();
            self.last_seat_dispatch = format!("trackpad_up id={}", id);
        }
    }

    fn handle_absolute_pointer_down(&mut self, id: i32, point: &TouchPoint, button: Option<u32>) {
        log::debug!("[MOUSE_DIAG] abs_ptr_down id={} x={:.0} y={:.0} button={:?}", id, point.x, point.y, button);
        if self.primary_touch_id.is_some() {
            return;
        }
        self.primary_touch_id = Some(id);
        let logical_xy = self.logical_pt(point.x, point.y);
        self.log_hit_test("abs_down", logical_xy);
        let forced_focus = self.apply_forced_focus_at("abs_mouse_down", logical_xy);
        let pointer = self.pointer.clone();
        let location = logical_xy;
        // Presses outside any popup dismiss a stale menu first.
        self.dismiss_popup_if_outside(location);
        let pointer_focus = forced_focus.as_ref().and_then(|s| {
            self.surface_origin_of(s).map(|o| (s.clone(), o))
        });
        let pointer_focus = self.motion_focus_with_popups(location, pointer_focus);
        match &pointer_focus {
            Some((s, o)) => log::debug!(
                "SendPtr: absdown focus={} origin=({:.0},{:.0}) at=({:.0},{:.0}) sx={:.0} sy={:.0}",
                self.describe_surface(s), o.x, o.y, location.x, location.y,
                location.x - o.x, location.y - o.y
            ),
            None => log::debug!(
                "SendPtr: absdown focus=NONE at=({:.0},{:.0})",
                location.x, location.y
            ),
        }
        let motion_time = engine_timing::now_ms_u32();
        pointer.motion(
            self,
            pointer_focus.clone(),
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: motion_time,
            },
        );
        pointer.frame(self);
        // Gap-1 guard (labwc cursor.c:1200): motion with None == leave is legal,
        // but a button must never be forwarded, raised, or armed without focus.
        if pointer_focus.is_none() {
            log::debug!(
                "DropBtn: absdown no-focus at=({:.0},{:.0}) btn={:?} (focus=NONE)",
                location.x, location.y, button
            );
            self.primary_touch_id = None;
            self.active_touch_ids.remove(&id);
            self.pointer_button_pressed = false;
            self.last_seat_dispatch =
                format!("abs_mouse_down_dropped_no_focus id={}", id);
            return;
        }
        if let Some(btn) = button {
            if btn != 0 {
                // Click-to-front for real mice (touch uses tap path).
                if self.current_input_mode == WinlandInputMode::Mouse {
                    self.raise_window_at(location);
                }
                let press_time = engine_timing::now_ms_u32();
                pointer.button(
                    self,
                    &ButtonEvent {
                        serial: SERIAL_COUNTER.next_serial(),
                        time: press_time,
                        button: btn,
                        state: ButtonState::Pressed,
                    },
                );
                pointer.frame(self);
                self.pointer_button_pressed = true;
                self.mouse_pressed_button = btn;
                // DIAG-ONLY: anchor for DndDiag since_press timing.
                self.dnd_last_press_at = Some(std::time::Instant::now());
                self.note_input("pointer-down");
                engine_timing::emit_hybrid_trace(format!(
                    "AbsoluteMouse pointer_down id={} x={:.1} y={:.1} button=0x{:x} motion_t={} press_t={}",
                    id, point.x, point.y, btn, motion_time, press_time
                ));
            }
        } else {
            if engine_timing::hybrid_trace_enabled() {
                engine_timing::emit_hybrid_trace(format!(
                    "AbsoluteMouse pointer_motion_only id={} x={:.1} y={:.1}",
                    id, point.x, point.y
                ));
            }
        }
        self.last_seat_dispatch =
            format!("abs_mouse_down id={} x={:.0} y={:.0}", id, point.x, point.y);
        self.active_touch_ids.insert(id);
        // Left press in pointer modes arms a window drag (titlebar/edges).
        // Touch mode uses its own finger-driven path instead.
        if self.current_input_mode != WinlandInputMode::Touch && button == Some(0x110) {
            // Alt+Left anywhere drags the window under the cursor —
            // essential for frameless X11 windows with no titlebar/edge.
            if self.android_modifiers.alt {
                if let Some(wl) = forced_focus.clone() {
                    self.arm_protocol_manipulate(wl, false, false, false, false);
                    return;
                }
            }
            self.try_begin_pointer_manipulate();
        }
    }

    fn handle_absolute_pointer_move(
        &mut self,
        id: i32,
        point: &TouchPoint,
        focus: &Option<WlSurface>,
    ) {
        self.note_input("pointer-move");
        log::debug!("[MOUSE_DIAG] abs_ptr_move id={} x={:.0} y={:.0}", id, point.x, point.y);
        if self.primary_touch_id != Some(id) {
            return;
        }
        let pointer = self.pointer.clone();
        let location = self.logical_pt(point.x, point.y);
        // H10 dedup (wlroots wlr_seat_pointer.c:241-248 parity): identical
        // coordinates re-sent need no motion/frame — same spot implies same
        // focus, hover glyph and zero grab delta.
        {
            let cur = pointer.current_location();
            if cur.x == location.x && cur.y == location.y {
                self.last_seat_dispatch = format!("abs_mouse_move_dedup id={}", id);
                return;
            }
        }
        let surface_origin: Option<Point<f64, Logical>> =
            focus.as_ref().and_then(|s| self.surface_origin_of(s));
        // Button-free motion hover-follows (grab/panel/window order);
        // held-button and touch drags keep sticky focus.
        let pointer_focus = if self.current_input_mode == WinlandInputMode::Touch
            || self.pointer_button_pressed
        {
            let sticky = focus.as_ref().zip(surface_origin).map(|(s, o)| (s.clone(), o));
            self.motion_focus_with_popups(location, sticky)
        } else {
            self.hover_focus_at(location)
        };
        let motion_time = engine_timing::now_ms_u32();
        pointer.motion(
            self,
            pointer_focus,
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: motion_time,
            },
        );
        pointer.frame(self);
        // C3: server hover resize glyph (procedural, no grab/button/Touch/Surface).
        self.update_hover_cursor(location);
        if engine_timing::hybrid_trace_enabled() {
            engine_timing::emit_hybrid_trace(format!(
                "AbsoluteMouse pointer_move id={} x={:.1} y={:.1}",
                id, point.x, point.y
            ));
        }
        self.last_seat_dispatch =
            format!("abs_mouse_move id={} x={:.0} y={:.0}", id, point.x, point.y);
        // Pointer drag applies an armed window manipulation (no-op if none).
        self.apply_pointer_manipulate();
    }

    fn handle_absolute_pointer_up(&mut self, id: i32) {
        self.note_input("pointer-up");
        log::debug!("[MOUSE_DIAG] abs_ptr_up id={}", id);
        if self.primary_touch_id != Some(id) {
            return;
        }
        // SSD release-confirmation (j) FIRST: it self-validates (stored
        // id/window/zone vs the release point) and must run even when the
        // down path consumed the press without setting button state
        // (Mouse SSD presses pass button=None, so the orphan guard below
        // would eat the release and the button would never fire).
        if self.fire_ssd_release(id, self.pointer.current_location()) {
            self.pointer_button_pressed = false;
            self.mouse_pressed_button = 0;
            self.primary_touch_id = None;
            self.touch_move_grab = None;
            self.disarm_pointer_manipulate();
            self.sync_interactive_from_grabs();
            return;
        }
        // Orphan release: Press was dropped by the no-focus guard — send nothing.
        if !self.pointer_button_pressed {
            log::debug!("DropBtn: absup orphan-release id={} (no prior Press)", id);
            self.primary_touch_id = None;
            self.last_seat_dispatch = format!("abs_mouse_up_dropped_no_press id={}", id);
            return;
        }
        {
            let pointer = self.pointer.clone();
            let release_time = engine_timing::now_ms_u32();
            let btn = if self.mouse_pressed_button != 0 { self.mouse_pressed_button } else { 0x110 };
            pointer.button(
                self,
                &ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: release_time,
                    button: btn,
                    state: ButtonState::Released,
                },
            );
            pointer.frame(self);
            self.pointer_button_pressed = false;
            self.mouse_pressed_button = 0;
        }
        engine_timing::emit_hybrid_trace(format!("AbsoluteMouse pointer_up id={}", id));
        self.primary_touch_id = None;
        // Aero snap before disarming (needs the grab + release point).
        if let Some(grab) = self.pointer_move_grab.clone() {
            let loc = self.pointer.current_location();
            self.snap_maximize_on_drop(&grab, loc);
        }
        self.disarm_pointer_manipulate();
        self.last_seat_dispatch = format!("abs_mouse_up id={}", id);
    }

    fn handle_touch_down(&mut self, id: i32, point: &TouchPoint, focus: &Option<WlSurface>) {
        self.note_input("touch-down");
        let touch = self.touch.clone();
        let location = self.logical_pt(point.x, point.y);
        let surface_origin: Option<Point<f64, Logical>> =
            focus.as_ref().and_then(|s| self.surface_origin_of(s));
        let touch_focus = self
            .popup_origin_at(location)
            .map(|(s, (ox, oy))| (s, (ox as f64, oy as f64).into()))
            .or_else(|| {
                self.focused_surface
                    .clone()
                    .or_else(|| {
                        self.space
                            .elements()
                            .rev()
                            .filter_map(|elem| {
                                elem.0.wl_surface().map(|s| s.as_ref().clone())
                            })
                            .find(|s| s.is_alive())
                    })
                    .as_ref()
                    .zip(surface_origin)
                    .map(|(s, o)| (s.clone(), o))
            });
        let down_time = engine_timing::now_ms_u32();
        touch.down(
            self,
            touch_focus,
            &DownEvent {
                slot: engine_timing::touch_slot_from_id(id),
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: down_time,
            },
        );
        touch.frame(self);
        engine_timing::emit_hybrid_trace(format!(
            "TouchOnly touch_down id={} x={:.1} y={:.1}",
            id, point.x, point.y
        ));
        self.last_seat_dispatch = format!("touch_down id={} x={:.0} y={:.0}", id, point.x, point.y);
        self.active_touch_ids.insert(id);
        if self.active_touch_ids.len() >= 3 {
            self.swipe_cycle_armed = true;
        }
        self.swipe_starts
            .insert(id, (point.x, point.y, point.x, point.y));
    }

    /// SSD titlebar/button zones, scaled by live output scale (32px base).
    pub(crate) fn ssd_hit(rel_x: i32, rel_y: i32, w: i32, h: i32, scale: f64) -> SsdHit {
        let _ = h;
        // Bar band lives ABOVE the geometry (labwc-style top margin):
        // rel_y in [-title_h, 0). Never inside the client content, so render
        // and hit-test stay aligned by construction.
        let title_h = (32.0 * scale.max(0.1)).round() as i32;
        let btn_w = title_h.max(1);
        if rel_y < -title_h || rel_y >= 0 {
            return SsdHit::None;
        }
        if rel_x < 0 || rel_x >= w {
            return SsdHit::None;
        }
        if rel_x >= w - btn_w {
            return SsdHit::Close;
        }
        if rel_x >= w - 2 * btn_w {
            return SsdHit::Max;
        }
        if rel_x >= w - 3 * btn_w {
            return SsdHit::Min;
        }
        SsdHit::Move
    }

    /// Phase-A unified edge zones: narrow labwc-style grab band
    /// (grab width 8px at scale 1.0, not 32), scaled by live output
    /// scale. Single source for hover glyph + touch arm + pointer arm
    /// so all three agree. `rel` is client-geometry-relative
    /// Zone/grab size from OUR clock: the last acked xdg configure size.
    /// The client draws what it acked. Falls back to None (= keep the
    /// live element geometry) when no ack exists yet (new windows,
    /// X11 surfaces). Isolated measurement helper for WinSpace.
    pub(crate) fn zone_size_for(&self, wl: &WlSurface) -> Option<(i32, i32)> {
        self.wl_to_window.get(wl).and_then(|w| {
            w.toplevel().and_then(|t| {
                t.with_cached_state(|s| {
                    s.last_acked
                        .as_ref()
                        .and_then(|c| c.state.size)
                        .map(|sz| (sz.w, sz.h))
                })
            })
        })
    }

    /// WinSpace unified diagnostic line (measurement only): every
    /// size/position source for one surface read at the SAME instant.
    /// Called from commit() for `open` (first content commit) and
    /// `post_first_resize` (first commit after a resize configure).
    pub(crate) fn emit_winspace(&self, event: &str, surface: &WlSurface) {
        use smithay::wayland::shm::with_buffer_contents;
        let Some(window) = self.wl_to_window.get(surface) else {
            return;
        };
        // Buffer px as received from the client (-1 when none yet).
        let (buf_w, buf_h) = Self::get_surface_buffer(surface)
            .and_then(|buffer| {
                with_buffer_contents(&buffer, |_, _, info| {
                    Some((info.width as i32, info.height as i32))
                })
                .ok()
                .flatten()
            })
            .unwrap_or((-1, -1));
        let bb = window.bbox().size;
        let geo = window.geometry();
        let (lx, ly) = self
            .space
            .element_location(&WindowElement(window.clone()))
            .map(|p| (p.x, p.y))
            .unwrap_or((-1, -1));
        let (ack_w, ack_h, ack_s) = window
            .toplevel()
            .and_then(|t| {
                t.with_cached_state(|s| {
                    s.last_acked.as_ref().map(|c| {
                        let (w, h) = c.state.size.map(|sz| (sz.w, sz.h)).unwrap_or((-1, -1));
                        (w, h, u32::from(c.serial))
                    })
                })
            })
            .unwrap_or((-1, -1, 0));
        let (sent_w, sent_h, sent_s) = self
            .winspace_sent
            .get(surface)
            .copied()
            .unwrap_or((-1, -1, 0));
        let (zone_w, zone_h) = self
            .zone_size_for(surface)
            .unwrap_or((geo.size.w, geo.size.h));
        let (hit_x, hit_y, hit_w, hit_h) = self
            .space
            .element_bbox(&WindowElement(window.clone()))
            .map(|r| (r.loc.x, r.loc.y, r.size.w, r.size.h))
            .unwrap_or((-1, -1, -1, -1));
        log::info!(
            "WinSpace: {} wl={:?} buf={}x{} bbox={}x{} geo={}x{}@{},{} L={},{} draw={},{} ack={}x{}#{} sent={}x{}#{} zone={}x{} hit={},{}+{}x{}",
            event,
            surface.id(),
            buf_w,
            buf_h,
            bb.w,
            bb.h,
            geo.size.w,
            geo.size.h,
            geo.loc.x,
            geo.loc.y,
            lx,
            ly,
            lx - geo.loc.x,
            ly - geo.loc.y,
            ack_w,
            ack_h,
            ack_s,
            sent_w,
            sent_h,
            sent_s,
            zone_w,
            zone_h,
            hit_x,
            hit_y,
            hit_w,
            hit_h,
        );
    }

    /// (origin = element_geometry loc). Returns
    /// (left, right, top_edge, bottom).
    /// Outward resize-margin reach per side (px), clamped to [0,8]:
    /// how far past each window edge our bands extend into the CSD
    /// shadow margin. The client itself treats that margin as resizable
    /// (protocol TopRight arms from shadow presses prove it), and users
    /// aim at the visible outer corner — strict window-rect bands made
    /// those presses total misses. Zero for G=0 (X11/SSD/layers:
    /// bit-identical strict rects).
    fn resize_margin_extents(&self, wl: &WlSurface) -> (i32, i32, i32, i32) {
        let Some(window) = self.wl_to_window.get(wl) else {
            return (0, 0, 0, 0);
        };
        let g = window.geometry().loc;
        let bb = window.bbox().size;
        let geo = window.geometry().size;
        let cl = |v: i32| v.clamp(0, 8);
        (cl(g.x), cl(g.y), cl(bb.w - g.x - geo.w), cl(bb.h - g.y - geo.h))
    }

    fn frame_zones(
        &self,
        rel_x: i32,
        rel_y: i32,
        w: i32,
        h: i32,
        ext_l: i32,
        ext_t: i32,
        ext_r: i32,
        ext_b: i32,
    ) -> (bool, bool, bool, bool) {
        // labwc ssd-extents parity: max(resize_min 8px, border).
        let edge = ((8.0 * self.output_scale().max(0.1)).round() as i32).max(4);
        // Touch-sized corner boxes (bigger than the edge bands): corners
        // win over edges by construction (both axes set). Edges stay at
        // the labwc minimum so client content keeps its taps.
        let corner = (edge * 2).max(20);
        let cw = corner.min(w);
        let ch = corner.min(h);
        // Tiny-CSD fallback (labwc cursor.c:616): w/h < 2*EDGE → half split.
        let left = if w < edge * 2 {
            rel_x < w / 2
        } else {
            (rel_x >= -ext_l && rel_x < edge)
                || (rel_x >= -ext_l
                    && rel_x < cw
                    && ((rel_y >= -ext_t && rel_y < ch)
                        || (rel_y >= h - ch && rel_y < h + ext_b)))
        };
        let right = if w < edge * 2 {
            rel_x >= w / 2
        } else {
            (rel_x >= w - edge && rel_x < w + ext_r)
                || (rel_x >= w - cw
                    && rel_x < w + ext_r
                    && ((rel_y >= -ext_t && rel_y < ch)
                        || (rel_y >= h - ch && rel_y < h + ext_b)))
        };
        let top = if h < edge * 2 {
            rel_y < h / 2
        } else {
            (rel_y >= -ext_t && rel_y < edge)
                || (rel_y >= -ext_t
                    && rel_y < ch
                    && ((rel_x >= -ext_l && rel_x < cw)
                        || (rel_x >= w - cw && rel_x < w + ext_r)))
        };
        let bottom = if h < edge * 2 {
            rel_y >= h / 2
        } else {
            (rel_y >= h - edge && rel_y < h + ext_b)
                || (rel_y >= h - ch
                    && rel_y < h + ext_b
                    && ((rel_x >= -ext_l && rel_x < cw)
                        || (rel_x >= w - cw && rel_x < w + ext_r)))
        };
        (left, right, top, bottom)
    }

    /// Client-area move-strip height: the press height (never smaller
    /// than the drawn bar).
    fn title_strip_h(&self) -> i32 {
        self.ssd_press_height()
    }

    /// SSD press-band height. Decoupled from the DRAWN height: a theme
    /// change (e.g. 29px -> 24px art) must never shrink the touch area
    /// below the 32px usable minimum. The extra strip below a shorter
    /// drawn bar answers Move only (buttons stay in their drawn cells).
    pub(crate) fn ssd_press_height(&self) -> i32 {
        let floor = (32.0 * self.output_scale().max(0.1)).round() as i32;
        if self.ssd_theme.is_some() {
            floor.max(self.ssd_theme_bar_h)
        } else {
            floor
        }
    }

    /// SSD bar height shared by draw + hit: theme height when a theme is
    /// loaded, else the 32px procedural base scaled by live output scale.
    /// (Theme px are device px in v1, matching the push path scale 1.0.)
    pub(crate) fn ssd_bar_height(&self) -> i32 {
        if self.ssd_theme.is_some() {
            self.ssd_theme_bar_h
        } else {
            (32.0 * self.output_scale().max(0.1)).round() as i32
        }
    }

    /// SSD eligibility: managed X11 window wanting server decorations
    /// (!is_decorated — inverted name: true means CSD), not fullscreen.
    /// Maximized windows ARE eligible (theme bar with restore icon, no
    /// borders); only fullscreen takes the full area with no bar.
    pub(crate) fn ssd_eligible_window(&self, wl: &WlSurface) -> bool {
        let managed_frame = self
            .wl_to_window
            .get(wl)
            .and_then(|window| window.x11_surface())
            .map(|x11| !x11.is_decorated())
            .unwrap_or(false);
        managed_frame && !self.fullscreen_restore.contains_key(wl)
    }

    /// Client-top floor: decorated windows must keep room for the SSD bar
    /// ABOVE them (bar at [y-bh, y) must stay below the panel strip), so
    /// their top edge floors at top+bar_h. Barless windows (CSD,
    /// fullscreen, unmanaged) floor at the panel edge itself. Single
    /// source for map/configure/move/restore clamps.
    pub(crate) fn client_top_floor(&self, wl: &WlSurface) -> i32 {
        let top = self.reserved_top();
        if self.ssd_eligible_window(wl) {
            top + self.ssd_bar_height()
        } else {
            top
        }
    }

    /// Topmost SSD bar band under a logical point, painter-correct:
    /// xdg popups win first; then topmost-first walk where each element's
    /// body occludes everything beneath it (transparent parts pass through
    /// because element_under only hits opaque input regions).
    fn ssd_bar_at_point(&self, location: Point<f64, Logical>) -> Option<(WlSurface, SsdHit)> {
        if self.popup_surface_at(location).is_some() {
            return None;
        }
        let occluder = self
            .space
            .element_under(location)
            .and_then(|(elem, _)| elem.0.wl_surface().map(|s| s.as_ref().clone()));
        for elem in self.space.elements().rev() {
            let wl = match elem.0.wl_surface().map(|s| s.as_ref().clone()) {
                Some(w) => w,
                None => continue,
            };
            if Some(&wl) == occluder.as_ref() {
                return None;
            }
            if !self.ssd_eligible_window(&wl) {
                continue;
            }
            let (loc, size) = match self.space.element_geometry(elem) {
                Some(g) => (g.loc, g.size),
                None => continue,
            };
            let press_h = self.ssd_press_height();
            let rel_x = location.x as i32 - loc.x;
            let rel_y = location.y as i32 - loc.y;
            if rel_y < -press_h || rel_y >= 0 || rel_x < 0 || rel_x >= size.w {
                continue;
            }
            // Themed hit cells mirror the drawn layout (single source in
            // SsdTheme::layout_buttons); fallback keeps the square cells.
            // Frame coords: the drawn bar spans `side` px beyond the client
            // on each side (maximized: bar == client), so shift rel_x in.
            let zone = if let Some(theme) = self.ssd_theme.as_ref() {
                let maximized = self.maximize_restore.contains_key(&wl);
                let side = if maximized { 0 } else { theme.side_width() };
                theme.hit_zone(rel_x + side, size.w + 2 * side)
            } else {
                Self::ssd_hit(rel_x, rel_y, size.w, size.h, self.output_scale())
            };
            if zone != SsdHit::None {
                return Some((wl, zone));
            }
        }
        None
    }

    /// SSD bar press (above-geometry band): focus the bar's window, then
    /// either store a button for release-confirmation or arm a titlebar
    /// move via the shared engine. Returns true when consumed (caller
    /// skips the normal geometry-bound flow, which cannot see the band).
    /// Buttons never arm drags here; Move never stores.
    fn press_ssd_bar(&mut self, id: i32, location: Point<f64, Logical>, tag: &str) -> Option<(WlSurface, SsdHit)> {
        let Some((wl, zone)) = self.ssd_bar_at_point(location) else {
            return None;
        };
        if !wl.is_alive() {
            return None;
        }
        let _ = self.apply_focus_candidate("ssd_bar_press", Some(wl.clone()));
        if let Some(window) = self.wl_to_window.get(&wl) {
            self.space
                .raise_element(&WindowElement(window.clone()), false);
        }
        let (origin, size) = match self
            .wl_to_window
            .get(&wl)
            .and_then(|w| {
                self.space
                    .element_location(&WindowElement(w.clone()))
                    .map(|loc| (loc, w.geometry().size))
            }) {
            Some(v) => v,
            None => return None,
        };
        match zone {
            SsdHit::Close | SsdHit::Max | SsdHit::Min => {
                log::info!(
                    "ARM ssd={:?} bar size={}x{} scale={:.2} {}",
                    zone, size.w, size.h, self.output_scale(), tag
                );
                self.ssd_armed = Some((id, wl.clone(), zone));
                return Some((wl, zone));
            }
            SsdHit::Move => {
                log::info!(
                    "ARM ssd=Move bar size={}x{} scale={:.2} {}",
                    size.w, size.h, self.output_scale(), tag
                );
                let grab = TouchMoveGrab {
                    id: if tag == "touch" { id } else { -1 },
                    wl: wl.clone(),
                    dx: location.x - origin.x as f64,
                    dy: location.y - origin.y as f64,
                    start_fx: location.x,
                    start_fy: location.y,
                    orig_x: origin.x,
                    orig_y: origin.y,
                    orig_w: size.w,
                    orig_h: size.h,
                    anchor_rx: origin.x + size.w,
                    anchor_by: origin.y + size.h,
                    left: false,
                    right: false,
                    top_edge: false,
                    bottom: false,
                };
                if tag == "touch" {
                    self.touch_move_grab = Some(grab);
                } else {
                    self.pointer_move_grab = Some(grab);
                }
                self.sync_interactive_from_grabs();
                return Some((wl, SsdHit::Move));
            }
            SsdHit::None => None,
        }
    }

    /// Fire a pending SSD button on release: stored (id, window, zone) must
    /// match the release (same finger — or pointer-stream wildcard -1 — same
    /// live window, same button under the release point). Fires
    /// close/maximize/minimize via the existing engines. Returns true when
    /// fired (caller skips the normal click/drag tail).
    fn fire_ssd_release(&mut self, id: i32, location: Point<f64, Logical>) -> bool {
        let Some((aid, wl, zone)) = self.ssd_armed.take() else {
            return false;
        };
        if aid != id && aid != -1 {
            return false;
        }
        if !wl.is_alive() {
            return false;
        }
        let matched = self
            .ssd_bar_at_point(location)
            .map(|(wl2, z2)| wl2 == wl && z2 == zone)
            .unwrap_or(false);
        if !matched {
            return false;
        }
        match zone {
            SsdHit::Close | SsdHit::Max | SsdHit::Min => {
                self.act_ssd_button(wl, zone, id);
            }
            SsdHit::Move | SsdHit::None => return false,
        }
        self.last_seat_dispatch = format!("ssd_button_fired id={}", id);
        true
    }

    /// Execute an SSD button action via the existing engines (close,
    /// maximize-toggle, minimize). Shared by release-confirmation and
    /// single-point taps (trackpad/touch-click) so all paths act identically.
    fn act_ssd_button(&mut self, wl: WlSurface, zone: SsdHit, id: i32) {
        match zone {
            SsdHit::Close => {
                log::info!("SSD action=Close wl={:?}", wl.id());
                self.close_surface(wl);
            }
            SsdHit::Max => {
                log::info!("SSD action=Max toggle wl={:?}", wl.id());
                self.toggle_maximize(wl);
            }
            SsdHit::Min => {
                log::info!("SSD action=Min wl={:?}", wl.id());
                self.toggle_minimize(wl);
            }
            SsdHit::Move | SsdHit::None => {}
        }
        self.last_seat_dispatch = format!("ssd_button_fired id={}", id);
    }

    /// Interactive move (titlebar drag) and resize (edge/corner drag) for
    /// touch on floating windows. Arms on touch-down, applies on touch-move,
    /// releases on touch-up/cancel. Plain taps are unaffected.
    fn try_begin_touch_manipulate(&mut self, id: i32, point: &TouchPoint) {
        if self.popup_grab_active || self.touch_two_finger_tap_active {
            return;
        }
        if self.active_touch_ids.len() != 1 {
            return;
        }
        if self.swallow_touch_up_ids.contains(&id) {
            return;
        }
        let loc = self.logical_pt(point.x, point.y);
        let (uw, uh) = self.usable_screen_size();
        // SSD bar (above geometry) is invisible to element_under: check it
        // first. Consumed presses skip the geometry-bound flow below.
        if self.press_ssd_bar(id, loc, "touch").is_some() {
            return;
        }
        // Drag clamps in logical units (uw/uh): screen_size is physical
        // pixels and was 25% too generous at fractional scales.
        let hit = self.space.element_under(loc).and_then(|(elem, _)| {
            let wl = elem.0.wl_surface().map(|s| s.as_ref().clone())?;
            if !self.wl_to_window.contains_key(&wl) {
                return None;
            }
            // Unified hit frame: element_geometry() == (L, geometry.size).
            // element_under() returns render_location (L minus the
            // CSD-shadow offset G); using it shifted rel_x/rel_y past the
            // content size and made right/bottom edges and corners
            // unhittable on Wayland windows while left/top worked.
            // (X11 windows have G == (0,0): unchanged behavior.)
            let geo = self.space.element_geometry(elem)?;
            Some((wl, geo.loc, geo.size))
        });
        if let Some((wl, origin, size)) = hit {
            let lx = loc.x as i32;
            let ly = loc.y as i32;
            // Fullscreen safety exit (touch): no bar exists to tap, so a
            // tap in the top-left corner zone restores the window. Never
            // arm move/resize on fullscreen windows. Armed here, fired on
            // a tap-release in handle_touch_up.
            if self.fullscreen_restore.contains_key(&wl) {
                let rel_x = lx - origin.x;
                let rel_y = ly - origin.y;
                let cz = 64; // touch-sized corner, fixed logical px
                if rel_x >= 0 && rel_x < cz && rel_y >= 0 && rel_y < cz {
                    self.fs_exit_candidate.insert(id, wl.clone());
                    log::info!("FS-EXIT armed wl={:?}", wl.id());
                }
                return;
            }
            // Maximized windows: titlebar drag unmaximizes first
            // (labwc-style drag-to-restore), then moves normally.
            // Flag covers bar-aware maximized geometry (h-bh < uh);
            // the size heuristic covers overflow-maximized without a
            // restore record.
            if self.maximize_restore.contains_key(&wl) || (size.w >= uw && size.h >= uh) {
                let rel_y = ly - origin.y;
                if rel_y < 0 || rel_y >= self.title_strip_h() {
                    return;
                }
                let (nw, nh) = self.natural_size.get(&wl).copied().unwrap_or((
                    (uw * 3 / 4).max(200),
                    (uh * 3 / 4).max(150),
                ));
                let rel = ((lx - origin.x) as f64 / size.w.max(1) as f64).clamp(0.0, 1.0);
                let mut nx = (lx as f64 - rel * nw as f64) as i32;
                let mut ny = (ly as f64 - 24.0) as i32;
                nx = nx.clamp(80 - nw, (uw - 80).max(80 - nw));
                // P2: drag-restore unmaximizes into a decorated window, so
                // its floor keeps bar room (client_top_floor).
                ny = ny.clamp(
                    self.client_top_floor(&wl),
                    (uh - 40).max(self.client_top_floor(&wl)),
                );
                if let Some(window) = self.wl_to_window.get(&wl) {
                    self.space
                        .raise_element(&WindowElement(window.clone()), false);
                    self.space.map_element(
                        WindowElement(window.clone()),
                        Point::<i32, Logical>::from((nx, ny)),
                        false,
                    );
                    // (B) Unconditional flag clear: X11 drag-restore took the
                    // same path without dropping maximize_restore, leaving
                    // toggle semantics lying for X11 only.
                    self.maximize_restore.remove(&wl);
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.with_pending_state(|state| {
                            state.states.unset(xdg_toplevel::State::Maximized);
                            state.states.set(xdg_toplevel::State::Activated);
                            state.size = Some((nw, nh).into());
                        });
                        toplevel.send_configure();
                    } else if let Some(x11) = window.x11_surface() {
                        let _ = x11.configure(Rectangle::new(
                            (nx, ny).into(),
                            (nw, nh).into(),
                        ));
                    }
                    log::info!(
                        "SmithayRuntime: drag-to-restore {}x{} at {},{}",
                        nw,
                        nh,
                        nx,
                        ny
                    );
                }
                self.touch_move_grab = Some(TouchMoveGrab {
                    id,
                    wl,
                    dx: loc.x - nx as f64,
                    dy: loc.y - ny as f64,
                    start_fx: loc.x,
                    start_fy: loc.y,
                    orig_x: nx,
                    orig_y: ny,
                    orig_w: nw,
                    orig_h: nh,
                    anchor_rx: nx + nw,
                    anchor_by: ny + nh,
                    left: false,
                    right: false,
                    top_edge: false,
                    bottom: false,
                });
                return;
            }
            let rel_x = lx - origin.x;
            let rel_y = ly - origin.y;
            let (ext_l, ext_t, ext_r, ext_b) = self.resize_margin_extents(&wl);
            if rel_x < -ext_l || rel_y < -ext_t || rel_x >= size.w + ext_r || rel_y >= size.h + ext_b {
                return;
            }
            // (Bar-band presses were consumed earlier by press_ssd_bar.)
            // Edge/corner zones resize (corners set both axes naturally);
            // the remaining titlebar strip moves (touch keeps title-drag;
            // pointer move comes from SSD bar / Alt+drag / client header).
            let (left, right, top_edge, bottom) =
                self.frame_zones(rel_x, rel_y, size.w, size.h, ext_l, ext_t, ext_r, ext_b);
            let resize = left || right || top_edge || bottom;
            let titlebar = !resize && rel_y < self.title_strip_h();
            if !resize && !titlebar {
                return;
            }
            if let Some(window) = self.wl_to_window.get(&wl) {
                self.space
                    .raise_element(&WindowElement(window.clone()), false);
            }
            // ARM discrimination log (persistent, one line per arm).
            let arm_g = self.wl_to_window.get(&wl).map(|w| w.geometry().loc);
            let (lmin_w, lmin_h, lmax_w, lmax_h) = self.client_size_limits(&wl);
            log::info!(
                "ARM tch rel=({},{}) size={}x{} G=({},{}) edges={}{}{}{} lim={},{}/{},{} mode={:?}",
                rel_x,
                rel_y,
                size.w,
                size.h,
                arm_g.map(|p| p.x).unwrap_or(-999),
                arm_g.map(|p| p.y).unwrap_or(-999),
                if left { "L" } else { "-" },
                if right { "R" } else { "-" },
                if top_edge { "T" } else { "-" },
                if bottom { "B" } else { "-" },
                lmin_w,
                lmin_h,
                lmax_w,
                lmax_h,
                self.current_input_mode,
            );
            self.touch_move_grab = Some(TouchMoveGrab {
                id,
                wl,
                dx: loc.x - origin.x as f64,
                dy: loc.y - origin.y as f64,
                start_fx: loc.x,
                start_fy: loc.y,
                orig_x: origin.x,
                orig_y: origin.y,
                orig_w: size.w,
                orig_h: size.h,
                anchor_rx: origin.x + size.w,
                anchor_by: origin.y + size.h,
                left: resize && left,
                right: resize && right,
                top_edge: resize && top_edge,
                bottom: resize && bottom,
            });
            log::info!("SmithayRuntime: touch manipulate armed resize={}", resize);
            self.sync_interactive_from_grabs();
        }
    }

    /// Client-declared min/max size (0 = unconstrained per axis).
    /// X11 windows report ICCCM WM_NORMAL_HINTS; xdg uses the committed
    /// surface state. Used to keep resize grabs inside client limits so
    /// a first touch never clamp-snaps the window (visible shrink +
    /// cursor/edge gap).
    fn client_size_limits(&self, wl: &WlSurface) -> (i32, i32, i32, i32) {
        if let Some(window) = self.wl_to_window.get(wl) {
            if let Some(x11) = window.x11_surface() {
                let min = x11.min_size();
                let max = x11.max_size();
                return (
                    min.map(|s| s.w).unwrap_or(0),
                    min.map(|s| s.h).unwrap_or(0),
                    max.map(|s| s.w).unwrap_or(0),
                    max.map(|s| s.h).unwrap_or(0),
                );
            }
        }
        use smithay::wayland::compositor::with_states;
        with_states(wl, |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let cur = cached.current();
            (
                cur.min_size.w,
                cur.min_size.h,
                cur.max_size.w,
                cur.max_size.h,
            )
        })
    }

    /// Applies an active move/resize grab. Returns true when consumed
    /// (client touch-motion is skipped to avoid accidental selections).
    fn handle_touch_manipulate(&mut self, id: i32, point: &TouchPoint) -> bool {
        let grab = match &self.touch_move_grab {
            Some(g) if g.id == id => g.clone(),
            _ => return false,
        };
        if self.active_touch_ids.len() != 1 {
            self.touch_move_grab = None;
            self.sync_interactive_from_grabs();
            return false;
        }
        let loc = self.logical_pt(point.x, point.y);
        // Dead-zone: sub-12px jitter never moves windows, so taps can't
        // nudge them (motion is still consumed to avoid selections).
        let dist =
            ((loc.x - grab.start_fx).powi(2) + (loc.y - grab.start_fy).powi(2)).sqrt();
        if dist < 12.0 {
            return true;
        }
        let (sw, sh) = self.usable_screen_size();
        if !grab.is_resize() {
            let (ww, wh) = match self.wl_to_window.get(&grab.wl) {
                Some(w) => {
                    let s = w.bbox().size;
                    (s.w, s.h)
                }
                None => {
                    self.touch_move_grab = None;
                    self.sync_interactive_from_grabs();
                    return false;
                }
            };
            if ww <= 0 || wh <= 0 {
                return true;
            }
            let mut nx = (loc.x - grab.dx) as i32;
            let mut ny = (loc.y - grab.dy) as i32;
            nx = nx.clamp((80 - ww).min(sw - 80), (sw - 80).max(80 - ww));
            // P2: move floor keeps bar room for decorated windows.
            ny = ny.clamp(
                self.client_top_floor(&grab.wl),
                (sh - 40).max(self.client_top_floor(&grab.wl)),
            );
            if let Some(window) = self.wl_to_window.get(&grab.wl) {
                self.space.map_element(
                    WindowElement(window.clone()),
                    Point::<i32, Logical>::from((nx, ny)),
                    false,
                );
            }
            return true;
        }
        // Resize: anchor the opposite edge, grow/shrink from the finger delta.
        let dfx = (loc.x - grab.start_fx) as i32;
        let dfy = (loc.y - grab.start_fy) as i32;
        let mut nx = grab.orig_x;
        let mut ny = grab.orig_y;
        let mut nw = grab.orig_w;
        let mut nh = grab.orig_h;
        if grab.left {
            nx = grab.orig_x + dfx;
            nw = grab.orig_w - dfx;
        }
        if grab.right {
            nw = grab.orig_w + dfx;
        }
        if grab.top_edge {
            ny = grab.orig_y + dfy;
            nh = grab.orig_h - dfy;
        }
        if grab.bottom {
            nh = grab.orig_h + dfy;
        }
        // Output-frame screen clamp first (top = reserved panel edge),
        // re-derive size from the opposite anchor, then client limits,
        // then re-anchor — committed size == visible position.
        let top = self.reserved_top();
        nx = nx.clamp(80 - nw, (sw - 80).max(80 - nw));
        ny = ny.clamp(top, (top + sh - 40).max(top));
        if grab.left {
            nw = grab.anchor_rx - nx;
        }
        if grab.top_edge {
            nh = grab.anchor_by - ny;
        }
        let (cmin_w, cmin_h, cmax_w, cmax_h) = self.client_size_limits(&grab.wl);
        let max_w = if cmax_w > 0 { cmax_w.min(sw) } else { sw };
        let max_h = if cmax_h > 0 { cmax_h.min(sh) } else { sh };
        nw = nw.clamp(cmin_w.max(200).min(max_w), max_w);
        nh = nh.clamp(cmin_h.max(150).min(max_h), max_h);
        if grab.left {
            nx = grab.anchor_rx - nw;
        }
        if grab.top_edge {
            ny = grab.anchor_by - nh;
        }
        nx = nx.clamp(80 - nw, (sw - 80).max(80 - nw));
        ny = ny.clamp(top, (top + sh - 40).max(top));
        if let Some(window) = self.wl_to_window.get(&grab.wl) {
            self.space.map_element(
                WindowElement(window.clone()),
                Point::<i32, Logical>::from((nx, ny)),
                false,
            );
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.states.set(xdg_toplevel::State::Activated);
                    state.size = Some((nw, nh).into());
                });
                let serial = toplevel.send_configure();
                // WinSpace measurement: remember what WE sent + arm the
                // post_first_resize line for the next commit (resize only).
                self.winspace_sent
                    .insert(grab.wl.clone(), (nw, nh, u32::from(serial)));
                if grab.is_resize() {
                    self.winspace_armed.insert(grab.wl.clone());
                }
            } else if let Some(x11) = window.x11_surface() {
                let _ = x11.configure(Rectangle::new(
                    (nx, ny).into(),
                    (nw, nh).into(),
                ));
            }
        }
        // (4) Flag follows reality: a resize away from the usable size
        // clears a stale maximized flag (e.g. corner-shrunk after
        // snap-maximize). Otherwise the SSD bar — and toggle semantics —
        // stay suppressed forever on a visibly floating window.
        // The xdg protocol flag is unset too (A): HashMap-only clearing
        // would split-brain taskbar state vs compositor truth.
        {
            let (uw, uh) = self.usable_screen_size();
            if (nw != uw || nh != uh) && self.maximize_restore.remove(&grab.wl).is_some() {
                log::debug!(
                    "MaximizeFlag: cleared by touch-resize to {}x{} (usable {}x{})",
                    nw, nh, uw, uh
                );
                if let Some(window) = self.wl_to_window.get(&grab.wl) {
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.with_pending_state(|state| {
                            state.states.unset(xdg_toplevel::State::Maximized);
                        });
                        toplevel.send_configure();
                    }
                }
            }
        }
        true
    }

    /// Shared drag-to-restore used by finger + pointer grabs: shrink a
    /// maximized window to its natural (or 75%) size keeping the finger
    /// ratio, reposition under the cursor, and return an armed move grab.
    fn restore_unmaximized_at(
        &mut self,
        wl: &WlSurface,
        origin: Point<i32, Logical>,
        size: (i32, i32),
        loc: Point<f64, Logical>,
        id: i32,
        uw: i32,
        uh: i32,
        _top: i32,
    ) -> Option<TouchMoveGrab> {
        let (sw, sh) = self.usable_screen_size();
        let (nw, nh) = self.natural_size.get(wl).copied().unwrap_or((
            (uw * 3 / 4).max(200),
            (uh * 3 / 4).max(150),
        ));
        let rel = ((loc.x as i32 - origin.x) as f64 / size.0.max(1) as f64).clamp(0.0, 1.0);
        let mut nx = (loc.x - rel * nw as f64) as i32;
        let mut ny = (loc.y - 24.0) as i32;
        nx = nx.clamp(80 - nw, (sw - 80).max(80 - nw));
        // P2: drag-restore lands a decorated window: keep bar room.
        ny = ny.clamp(
            self.client_top_floor(wl),
            (sh - 40).max(self.client_top_floor(wl)),
        );
        let window = self.wl_to_window.get(wl)?.clone();
        self.space
            .raise_element(&WindowElement(window.clone()), false);
        self.space.map_element(
            WindowElement(window.clone()),
            Point::<i32, Logical>::from((nx, ny)),
            false,
        );
        if let Some(toplevel) = window.toplevel() {
            // Leaving maximized state: drop the unified restore record so a
            // later toggle_maximize maximizes anew instead of restoring a
            // stale pre-maximize position.
            self.maximize_restore.remove(wl);
            toplevel.with_pending_state(|state| {
                state.states.unset(xdg_toplevel::State::Maximized);
                state.states.set(xdg_toplevel::State::Activated);
                state.size = Some((nw, nh).into());
            });
            toplevel.send_configure();
        } else if let Some(x11) = window.x11_surface() {
            let _ = x11.configure(Rectangle::new((nx, ny).into(), (nw, nh).into()));
        }
        log::info!(
            "SmithayRuntime: drag-to-restore {}x{} at {},{}",
            nw,
            nh,
            nx,
            ny
        );
        Some(TouchMoveGrab {
            id,
            wl: wl.clone(),
            dx: loc.x - nx as f64,
            dy: loc.y - ny as f64,
            start_fx: loc.x,
            start_fy: loc.y,
            orig_x: nx,
            orig_y: ny,
            orig_w: nw,
            orig_h: nh,
            anchor_rx: nx + nw,
            anchor_by: ny + nh,
            left: false,
            right: false,
            top_edge: false,
            bottom: false,
        })
    }

    /// Arm a pointer-button (trackpad/mouse) drag. Touch mode uses the
    /// finger-driven path instead; exactly one system is ever armed.
    fn try_begin_pointer_manipulate(&mut self) {
        if self.current_input_mode == WinlandInputMode::Touch {
            return;
        }
        if self.popup_grab_active || self.pointer_move_grab.is_some() {
            return;
        }
        let loc = self.pointer.current_location();
        let (uw, uh) = self.usable_screen_size();
        // SSD bar (above geometry) is invisible to element_under: check it
        // first. Consumed presses skip the geometry-bound flow below.
        if self.press_ssd_bar(-1, loc, "pointer").is_some() {
            return;
        }
        let top = self.reserved_top();
        let hit = self.space.element_under(loc).and_then(|(elem, _)| {
            let wl = elem.0.wl_surface().map(|s| s.as_ref().clone())?;
            if !self.wl_to_window.contains_key(&wl) {
                return None;
            }
            // Same unified frame as the touch path: element_geometry() ==
            // (L, geometry.size). render_location (L−G) made right/bottom
            // edges and corners unhittable on CSD Wayland windows.
            let geo = self.space.element_geometry(elem)?;
            Some((wl, geo.loc, geo.size))
        });
        let (wl, origin, size) = match hit {
            Some(h) => h,
            None => {
                // ARM-try: press reached no input region. Distinguish a
                // shadow/decoration press (inside some window's bbox but
                // outside its input region — dead to both our zones and
                // the client, which never receives the press) from a true
                // desktop miss.
                let mut shadow_of: Option<String> = None;
                for elem in self.space.elements() {
                    if let Some(b) = self.space.element_bbox(elem) {
                        if (loc.x as i32) >= b.loc.x
                            && (loc.x as i32) < b.loc.x + b.size.w
                            && (loc.y as i32) >= b.loc.y
                            && (loc.y as i32) < b.loc.y + b.size.h
                        {
                            shadow_of = elem.0.wl_surface().map(|s| format!("{:?}", s.id()));
                            break;
                        }
                    }
                }
                log::info!(
                    "ARM-try ptr loc=({:.0},{:.0}) outcome={}",
                    loc.x,
                    loc.y,
                    shadow_of
                        .map(|s| format!("shadow-of={}", s))
                        .unwrap_or_else(|| "desktop".to_string()),
                );
                return;
            }
        };
        let lx = loc.x as i32;
        let ly = loc.y as i32;
        // Fullscreen: never arm pointer move/resize (touch owns the
        // corner-tap safety exit; pointer exit is a follow-up).
        if self.fullscreen_restore.contains_key(&wl) {
            return;
        }
        if self.maximize_restore.contains_key(&wl) || (size.w >= uw && size.h >= uh) {
            let rel_y = ly - origin.y;
            if rel_y < 0 || rel_y >= self.title_strip_h() {
                return;
            }
            if let Some(grab) =
                self.restore_unmaximized_at(&wl, origin, (size.w, size.h), loc, -1, uw, uh, top)
            {
                self.pointer_move_grab = Some(grab);
            }
            return;
        }
        let rel_x = lx - origin.x;
        let rel_y = ly - origin.y;
        // Outward margin reach (shadow): bands extend past the window
        // rect where the client itself accepts resizes; zero for G=0.
        let (ext_l, ext_t, ext_r, ext_b) = self.resize_margin_extents(&wl);
        if rel_x < -ext_l || rel_y < -ext_t || rel_x >= size.w + ext_r || rel_y >= size.h + ext_b {
            // ARM-try: press fell outside the computed rect entirely —
            // proves a gross frame mismatch (aim vs origin/size) when the
            // user pressed a visible corner/edge.
            log::info!(
                "ARM-try ptr rel=({},{}) size={}x{} origin=({},{}) ext={},{},{},{} outcome=outside",
                rel_x, rel_y, size.w, size.h, origin.x, origin.y, ext_l, ext_t, ext_r, ext_b,
            );
            return;
        }
        // (Bar-band presses were consumed earlier by press_ssd_bar.)
        // Phase-A: pointer move comes from the SSD bar / Alt+drag /
        // client headerbar — never from a client-content strip (that
        // stole CSD headerbar controls). Only edge/corner resize arms
        // here; title-move stays touch-only.
        let (left, right, top_edge, bottom) =
            self.frame_zones(rel_x, rel_y, size.w, size.h, ext_l, ext_t, ext_r, ext_b);
        let resize = left || right || top_edge || bottom;
        if !resize {
            // ARM-try: press landed inside the rect but on no edge/corner
            // band — shows exactly where the aim fell relative to the 8px
            // bands (proves band-vs-aim mismatch at attempt time, not
            // after the fact).
            log::info!(
                "ARM-try ptr rel=({},{}) size={}x{} origin=({},{}) ext={},{},{},{} outcome=interior",
                rel_x, rel_y, size.w, size.h, origin.x, origin.y, ext_l, ext_t, ext_r, ext_b,
            );
            return;
        }
        if let Some(window) = self.wl_to_window.get(&wl) {
            self.space
                .raise_element(&WindowElement(window.clone()), false);
        }
        // ARM discrimination log (persistent, one line per arm).
        let arm_g = self.wl_to_window.get(&wl).map(|w| w.geometry().loc);
        let (lmin_w, lmin_h, lmax_w, lmax_h) = self.client_size_limits(&wl);
        log::info!(
            "ARM ptr rel=({},{}) size={}x{} G=({},{}) edges={}{}{}{} lim={},{}/{},{} mode={:?} origin=({},{})",
            rel_x,
            rel_y,
            size.w,
            size.h,
            arm_g.map(|p| p.x).unwrap_or(-999),
            arm_g.map(|p| p.y).unwrap_or(-999),
            if left { "L" } else { "-" },
            if right { "R" } else { "-" },
            if top_edge { "T" } else { "-" },
            if bottom { "B" } else { "-" },
            lmin_w,
            lmin_h,
            lmax_w,
            lmax_h,
            self.current_input_mode,
            origin.x,
            origin.y,
        );
        self.pointer_move_grab = Some(TouchMoveGrab {
            id: -1,
            wl,
            dx: loc.x - origin.x as f64,
            dy: loc.y - origin.y as f64,
            start_fx: loc.x,
            start_fy: loc.y,
            orig_x: origin.x,
            orig_y: origin.y,
            orig_w: size.w,
            orig_h: size.h,
            anchor_rx: origin.x + size.w,
            anchor_by: origin.y + size.h,
            left: resize && left,
            right: resize && right,
            top_edge: resize && top_edge,
            bottom: resize && bottom,
        });
        log::info!(
            "SmithayRuntime: pointer manipulate armed resize={}",
            resize
        );
        self.sync_interactive_from_grabs();
    }

    /// Arm a pointer move/resize grab for a known surface (protocol-driven:
    /// xdg_toplevel.move/resize, X11 moveresize, Alt+drag). Reuses the
    /// TouchMoveGrab engine — callers only translate their edge convention.
    /// left/right/top/bottom = resize edges (corners set two); all false =
    /// titlebar move.
    pub(crate) fn arm_protocol_manipulate(
        &mut self,
        wl: WlSurface,
        left: bool,
        right: bool,
        top: bool,
        bottom: bool,
    ) {
        // labwc interactive_begin guard: never overwrite a live grab.
        if self.pointer_move_grab.is_some() || self.touch_move_grab.is_some() {
            log::debug!("DropArm: protocol manipulate suppressed during active grab");
            return;
        }
        let Some(window) = self.wl_to_window.get(&wl).cloned() else {
            return;
        };
        let loc = self.pointer.current_location();
        let origin = self
            .space
            .element_location(&WindowElement(window.clone()))
            .unwrap_or(Point::from((0, 0)));
        // Same unified frame as manual arming: (L, geometry.size).
        // bbox().size (shadows/popups) inflated orig_w/h and detached L
        // from what the client can commit.
        let size = window.geometry().size;
        self.space
            .raise_element(&WindowElement(window.clone()), false);
        self.pointer_move_grab = Some(TouchMoveGrab {
            id: -1,
            wl,
            dx: loc.x - origin.x as f64,
            dy: loc.y - origin.y as f64,
            start_fx: loc.x,
            start_fy: loc.y,
            orig_x: origin.x,
            orig_y: origin.y,
            orig_w: size.w,
            orig_h: size.h,
            anchor_rx: origin.x + size.w,
            anchor_by: origin.y + size.h,
            left,
            right,
            top_edge: top,
            bottom,
        });
        log::info!(
            "SmithayRuntime: protocol manipulate armed resize={}",
            left || right || top || bottom
        );
        self.sync_interactive_from_grabs();
    }

    /// Apply an armed pointer drag at the current cursor position.
    /// Pointer motion itself is always forwarded (the cursor must move).
    fn apply_pointer_manipulate(&mut self) {
        if self.current_input_mode == WinlandInputMode::Touch {
            return;
        }
        let grab = match &self.pointer_move_grab {
            Some(g) => g.clone(),
            None => return,
        };
        let loc = self.pointer.current_location();
        let (sw, sh) = self.usable_screen_size();
        // Dead-zone (touch parity, ~1980): sub-12px jitter never mutates
        // windows — the grab stays armed for a real drag, motion is still
        // forwarded to the client, so near-edge clicks can't resize.
        let dist =
            ((loc.x - grab.start_fx).powi(2) + (loc.y - grab.start_fy).powi(2)).sqrt();
        if dist < 12.0 {
            return;
        }
        if !grab.is_resize() {
            let (ww, wh) = match self.wl_to_window.get(&grab.wl) {
                Some(w) => {
                    let s = w.bbox().size;
                    (s.w, s.h)
                }
                None => {
                    self.pointer_move_grab = None;
                    return;
                }
            };
            if ww <= 0 || wh <= 0 {
                return;
            }
            let mut nx = (loc.x - grab.dx) as i32;
            let mut ny = (loc.y - grab.dy) as i32;
            nx = nx.clamp((80 - ww).min(sw - 80), (sw - 80).max(80 - ww));
            // P2: move floor keeps bar room for decorated windows.
            ny = ny.clamp(
                self.client_top_floor(&grab.wl),
                (sh - 40).max(self.client_top_floor(&grab.wl)),
            );
            if let Some(window) = self.wl_to_window.get(&grab.wl) {
                self.space.map_element(
                    WindowElement(window.clone()),
                    Point::<i32, Logical>::from((nx, ny)),
                    false,
                );
            }
            return;
        }
        let dfx = (loc.x - grab.start_fx) as i32;
        let dfy = (loc.y - grab.start_fy) as i32;
        let mut nx = grab.orig_x;
        let mut ny = grab.orig_y;
        let mut nw = grab.orig_w;
        let mut nh = grab.orig_h;
        if grab.left {
            nx = grab.orig_x + dfx;
            nw = grab.orig_w - dfx;
        }
        if grab.right {
            nw = grab.orig_w + dfx;
        }
        if grab.top_edge {
            ny = grab.orig_y + dfy;
            nh = grab.orig_h - dfy;
        }
        if grab.bottom {
            nh = grab.orig_h + dfy;
        }
        // Output-frame screen clamp first (top = reserved panel edge),
        // re-derive size from the opposite anchor, then client limits,
        // then re-anchor — committed size == visible position.
        let top = self.reserved_top();
        nx = nx.clamp(80 - nw, (sw - 80).max(80 - nw));
        ny = ny.clamp(top, (top + sh - 40).max(top));
        if grab.left {
            nw = grab.anchor_rx - nx;
        }
        if grab.top_edge {
            nh = grab.anchor_by - ny;
        }
        let (cmin_w, cmin_h, cmax_w, cmax_h) = self.client_size_limits(&grab.wl);
        let max_w = if cmax_w > 0 { cmax_w.min(sw) } else { sw };
        let max_h = if cmax_h > 0 { cmax_h.min(sh) } else { sh };
        nw = nw.clamp(cmin_w.max(200).min(max_w), max_w);
        nh = nh.clamp(cmin_h.max(150).min(max_h), max_h);
        if grab.left {
            nx = grab.anchor_rx - nw;
        }
        if grab.top_edge {
            ny = grab.anchor_by - nh;
        }
        nx = nx.clamp(80 - nw, (sw - 80).max(80 - nw));
        ny = ny.clamp(top, (top + sh - 40).max(top));
        if let Some(window) = self.wl_to_window.get(&grab.wl) {
            self.space.map_element(
                WindowElement(window.clone()),
                Point::<i32, Logical>::from((nx, ny)),
                false,
            );
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.states.set(xdg_toplevel::State::Activated);
                    state.size = Some((nw, nh).into());
                });
                let serial = toplevel.send_configure();
                // WinSpace measurement: remember what WE sent + arm the
                // post_first_resize line for the next commit (resize only).
                self.winspace_sent
                    .insert(grab.wl.clone(), (nw, nh, u32::from(serial)));
                if grab.is_resize() {
                    self.winspace_armed.insert(grab.wl.clone());
                }
            } else if let Some(x11) = window.x11_surface() {
                let _ = x11.configure(Rectangle::new((nx, ny).into(), (nw, nh).into()));
            }
        }
        // (4) Same flag-reality sync as the touch path: a pointer resize
        // away from usable clears stale maximized state (HashMap + xdg
        // protocol flag together — never one without the other).
        {
            let (uw, uh) = self.usable_screen_size();
            if (nw != uw || nh != uh) && self.maximize_restore.remove(&grab.wl).is_some() {
                log::debug!(
                    "MaximizeFlag: cleared by pointer-resize to {}x{} (usable {}x{})",
                    nw, nh, uw, uh
                );
                if let Some(window) = self.wl_to_window.get(&grab.wl) {
                    if let Some(toplevel) = window.toplevel() {
                        toplevel.with_pending_state(|state| {
                            state.states.unset(xdg_toplevel::State::Maximized);
                        });
                        toplevel.send_configure();
                    }
                }
            }
        }
    }

    /// Aero-style snap: dropping a *move* (never resize) grab with the
    /// pointer/finger within SNAP_PX of the usable top edge maximizes the
    /// window instead of parking it under the panel. Returns true when it
    /// snapped (caller: normal drop handling already superseded).
    /// Already-maximized windows are left alone (never toggles off).
    fn snap_maximize_on_drop(&mut self, grab: &TouchMoveGrab, loc: Point<f64, Logical>) -> bool {
        const SNAP_PX: f64 = 10.0;
        if grab.is_resize() {
            return false;
        }
        if loc.y > self.reserved_top() as f64 + SNAP_PX {
            return false;
        }
        let wl = grab.wl.clone();
        let Some(window) = self.wl_to_window.get(&wl).cloned() else {
            return false;
        };
        let already = window
            .toplevel()
            .map(|t| t.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Maximized)))
            .unwrap_or(false)
            || self.maximize_restore.contains_key(&wl);
        if already {
            return false;
        }
        let (uw, uh) = self.usable_screen_size();
        let top = self.reserved_top();
        if let Some(toplevel) = window.toplevel() {
            if let Some(pos) = self.space.element_location(&WindowElement(window.clone())) {
                self.maximize_restore.insert(wl.clone(), pos);
            }
            let target = smithay::utils::Size::from((uw, uh));
            toplevel.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Activated);
                state.states.set(xdg_toplevel::State::Maximized);
                state.size = Some(target);
                state.bounds = Some(target);
            });
            toplevel.send_configure();
        } else if let Some(x11) = window.x11_surface() {
            if let Some(pos) = self.space.element_location(&WindowElement(window.clone())) {
                self.maximize_restore.insert(wl.clone(), pos);
            }
            let _ = x11.set_maximized(true);
            let rect = Rectangle::new((0, top).into(), (uw, uh).into());
            let _ = x11.configure(rect);
        } else {
            return false;
        }
        self.space
            .relocate_element(&WindowElement(window.clone()), (0, top));
        self.wlr_resend_states(&wl);
        self.render_all();
        // (C) Follow-up frame insurance (see set_maximized): a silently
        // dropped direct send must not stall the snap visual.
        engine_timing::note_commit();
        log::info!(
            "snap_maximize_on_drop: maximized wl={:?} at drop y={:.0}",
            wl.id(),
            loc.y
        );
        log::debug!(
            "MAXPOS snap target=0,{} {}x{} G={:?} wl={:?}",
            top,
            uw,
            uh,
            window.geometry().loc,
            wl.id()
        );
        true
    }

    fn disarm_pointer_manipulate(&mut self) {
        self.pointer_move_grab = None;
        self.sync_interactive_from_grabs();
    }

    fn handle_touch_move(&mut self, id: i32, point: &TouchPoint, focus: &Option<WlSurface>) {
        self.note_input("touch-move");
        let touch = self.touch.clone();
        let location = self.logical_pt(point.x, point.y);
        let surface_origin: Option<Point<f64, Logical>> =
            focus.as_ref().and_then(|s| self.surface_origin_of(s));
        let touch_focus = self
            .popup_origin_at(location)
            .map(|(s, (ox, oy))| (s, (ox as f64, oy as f64).into()))
            .or_else(|| {
                focus
                    .as_ref()
                    .zip(surface_origin)
                    .map(|(s, o)| (s.clone(), o))
            });
        let move_time = engine_timing::now_ms_u32();
        touch.motion(
            self,
            touch_focus,
            &TouchMotionEvent {
                slot: engine_timing::touch_slot_from_id(id),
                location,
                time: move_time,
            },
        );
        touch.frame(self);
        if engine_timing::hybrid_trace_enabled() {
            engine_timing::emit_hybrid_trace(format!(
                "TouchOnly touch_move id={} x={:.1} y={:.1}",
                id, point.x, point.y
            ));
        }
        self.last_seat_dispatch = format!("touch_move id={} x={:.0} y={:.0}", id, point.x, point.y);
        if let Some(entry) = self.swipe_starts.get_mut(&id) {
            entry.2 = point.x;
            entry.3 = point.y;
        }
    }

    fn handle_touch_click(&mut self, id: i32, point: &TouchPoint) {
        // Complete click: motion → press → release at the same point
        if self.primary_touch_id.is_some() {
            return;
        }
        self.primary_touch_id = Some(id);
        let logical_xy = self.logical_pt(point.x, point.y);
        // Click-to-front (skipped automatically while a menu is grabbed).
        self.raise_window_at(logical_xy);
        // Hit-test trace BEFORE focus: shows per-element bbox/input result.
        self.log_hit_test("touch_click", logical_xy);
        // Taps outside any popup dismiss a stale menu first (taps inside
        // the menu proceed to activate its item normally).
        self.dismiss_popup_if_outside(logical_xy);
        let forced_focus = self.apply_forced_focus_at("touch_click", logical_xy);
        let pointer = self.pointer.clone();
        let location = logical_xy;
        let pointer_focus = forced_focus.as_ref().and_then(|s| {
            self.surface_origin_of(s).map(|o| (s.clone(), o))
        });
        let pointer_focus = self.motion_focus_with_popups(location, pointer_focus);
        // Send-point log: hit-test RESULT before wl_pointer.motion. None =
        // hit-test failed (state 2); Some(dead/unknown wl) = stale mapping.
        match &pointer_focus {
            Some((s, o)) => log::debug!(
                "SendPtr: click focus={} origin=({:.0},{:.0}) at=({:.0},{:.0})",
                self.describe_surface(s), o.x, o.y, location.x, location.y
            ),
            None => log::debug!(
                "SendPtr: click focus=NONE at=({:.0},{:.0})",
                location.x, location.y
            ),
        }
        // SSD single-point tap (j): completed tap means down≈up≈location —
        // act directly on a button, skip the click entirely.
        if let Some((wl, zone)) = self.ssd_bar_at_point(location) {
            self.primary_touch_id = None;
            self.act_ssd_button(wl, zone, id);
            return;
        }
        let click_time = engine_timing::now_ms_u32();
        pointer.motion(
            self,
            pointer_focus.clone(),
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: click_time,
            },
        );
        pointer.frame(self);
        // Gap-1 coverage: motion with None == leave is legal, but the paired
        // Press+Release below must never be forwarded without focus.
        if pointer_focus.is_none() {
            log::debug!(
                "DropBtn: click no-focus at=({:.0},{:.0}) (focus=NONE)",
                location.x, location.y
            );
            self.primary_touch_id = None;
            self.last_seat_dispatch = format!("touch_click_dropped_no_focus id={}", id);
            return;
        }
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: click_time,
                button: 0x110,
                state: ButtonState::Pressed,
            },
        );
        pointer.frame(self);
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: click_time,
                button: 0x110,
                state: ButtonState::Released,
            },
        );
        pointer.frame(self);
        self.primary_touch_id = None;
        engine_timing::emit_hybrid_trace(format!(
            "TouchClick id={} x={:.1} y={:.1}",
            id, point.x, point.y
        ));
        self.last_seat_dispatch = format!("touch_click id={} x={:.0} y={:.0}", id, point.x, point.y);
    }

    fn handle_touch_right_click(&mut self, id: i32, point: &TouchPoint) {
        // If a left-button selection drag is in progress, release it first
        if self.pointer_button_pressed {
            let pointer = self.pointer.clone();
            pointer.button(
                self,
                &ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: engine_timing::now_ms_u32(),
                    button: 0x110,
                    state: ButtonState::Released,
                },
            );
            pointer.frame(self);
            self.pointer_button_pressed = false;
            self.primary_touch_id = None;
        }
        if self.primary_touch_id.is_some() {
            return;
        }
        self.primary_touch_id = Some(id);
        let logical_xy = self.logical_pt(point.x, point.y);
        let _ = self.apply_forced_focus_at("touch_right_click", logical_xy);
        let pointer = self.pointer.clone();
        let location = logical_xy;
        let focus = self.focused_surface.as_ref().and_then(|s| {
            self.surface_origin_of(s).map(|o| (s.clone(), o))
        });
        let ct = engine_timing::now_ms_u32();
        pointer.motion(
            self,
            focus,
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
            },
        );
        pointer.frame(self);
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
                button: 0x111,
                state: ButtonState::Pressed,
            },
        );
        pointer.frame(self);
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
                button: 0x111,
                state: ButtonState::Released,
            },
        );
        pointer.frame(self);
        self.primary_touch_id = None;
        log::debug!(
            "TouchRightClick id={} x={:.1} y={:.1}",
            id, point.x, point.y
        );
        self.last_seat_dispatch = format!("touch_right_click id={} x={:.0} y={:.0}", id, point.x, point.y);
    }

    fn handle_touch_middle_click(&mut self, id: i32, point: &TouchPoint) {
        // Mirror of right-click with the middle button (0x112). Releases an
        // in-progress left-button drag first, like right-click does.
        if self.pointer_button_pressed {
            let pointer = self.pointer.clone();
            pointer.button(
                self,
                &ButtonEvent {
                    serial: SERIAL_COUNTER.next_serial(),
                    time: engine_timing::now_ms_u32(),
                    button: 0x110,
                    state: ButtonState::Released,
                },
            );
            pointer.frame(self);
            self.pointer_button_pressed = false;
            self.primary_touch_id = None;
        }
        if self.primary_touch_id.is_some() {
            return;
        }
        self.primary_touch_id = Some(id);
        let logical_xy = self.logical_pt(point.x, point.y);
        let _ = self.apply_forced_focus_at("touch_middle_click", logical_xy);
        let pointer = self.pointer.clone();
        let location = logical_xy;
        let focus = self.focused_surface.as_ref().and_then(|s| {
            self.surface_origin_of(s).map(|o| (s.clone(), o))
        });
        let ct = engine_timing::now_ms_u32();
        pointer.motion(
            self,
            focus,
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
            },
        );
        pointer.frame(self);
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
                button: 0x112,
                state: ButtonState::Pressed,
            },
        );
        pointer.frame(self);
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time: ct,
                button: 0x112,
                state: ButtonState::Released,
            },
        );
        pointer.frame(self);
        self.primary_touch_id = None;
        log::debug!(
            "TouchMiddleClick id={} x={:.1} y={:.1}",
            id, point.x, point.y
        );
        self.last_seat_dispatch = format!("touch_middle_click id={} x={:.0} y={:.0}", id, point.x, point.y);
    }

    fn handle_touch_up(&mut self, id: i32) {
        self.note_input("touch-up");
        let touch = self.touch.clone();
        let up_time = engine_timing::now_ms_u32();
        touch.up(
            self,
            &UpEvent {
                slot: engine_timing::touch_slot_from_id(id),
                serial: SERIAL_COUNTER.next_serial(),
                time: up_time,
            },
        );
        touch.frame(self);
        engine_timing::emit_hybrid_trace(format!("TouchOnly touch_up id={}", id));

        // Swipe-to-cycle-window gesture
        // Fullscreen corner-tap exit: the press armed the candidate; fire
        // only on a real tap (no drag beyond slop, still single-touch,
        // live surface). Tap slop mirrors the manipulate dead-zone (12px).
        let fs_tap = self
            .swipe_starts
            .get(&id)
            .map(|(sx, sy, lx, ly)| (lx - sx).hypot(ly - sy) < 12.0)
            .unwrap_or(true);
        if let Some((start_x, start_y, last_x, last_y)) = self.swipe_starts.remove(&id) {
            let (screen_w, screen_h) = self.usable_screen_size();
            let dx = last_x - start_x;
            let dy = last_y - start_y;
            let now = engine_timing::now_ms_u32();
            let cooldown_ready = self.last_window_cycle_ms == 0
                || now.wrapping_sub(self.last_window_cycle_ms) >= self.window_cycle_cooldown_ms;
            if self.swipe_cycle_armed
                && cooldown_ready
                && dx.abs() > screen_w as f32 * 0.35
                && dy.abs() < screen_h as f32 * 0.18
            {
                let direction = if dx > 0.0 { 1 } else { -1 };
                self.cycle_window_focus(direction);
                self.last_window_cycle_ms = now;
            }
        }
        self.active_touch_ids.remove(&id);
        if let Some(wl) = self.fs_exit_candidate.remove(&id) {
            // is_empty after removing id == was single-touch throughout.
            if fs_tap && self.active_touch_ids.is_empty() && wl.is_alive() {
                log::info!("FS-EXIT fired wl={:?}", wl.id());
                self.wlr_set_fullscreen(&wl, false);
            }
        }
        if self.active_touch_ids.is_empty() {
            self.swipe_cycle_armed = false;
        }
        self.last_seat_dispatch = format!("touch_up id={}", id);
    }

    pub(crate) fn inject_trackpad_relative(&mut self, dx: f32, dy: f32, time: u32) {
        if self.current_input_mode != WinlandInputMode::Trackpad {
            return;
        }
        // Ensure pointer has a target surface for the cursor to appear on.
        if self.focused_surface.is_none() {
            self.apply_forced_focus("trackpad_rel");
        }
        let p = self.pointer.clone();

        // Clamp to the LIVE output mode, never a stored copy: pointer bounds
        // must always be the full screen. Reserved insets belong to window
        // placement only and must never shrink pointer travel.
        let scale = self.output_scale();
        let (phys_w, phys_h) = self
            .output
            .current_mode()
            .map(|m| (m.size.w, m.size.h))
            .unwrap_or(self.screen_size);
        let logical_w = phys_w as f64 / scale;
        let logical_h = phys_h as f64 / scale;
        // One-shot evidence log: fires only when bounds actually change.
        let key = ((phys_w as u64) << 32) | (phys_h as u64 & 0xffff_ffff);
        if LAST_CLAMP_BOUNDS.swap(key, Ordering::Relaxed) != key {
            log::info!(
                "PointerClamp: live_mode={}x{} scale={} bounds=({:.0},{:.0})",
                phys_w, phys_h, scale, logical_w, logical_h
            );
        }
        let current = p.current_location();
        let new_location = Point::<f64, Logical>::from((
            (current.x + dx as f64 / scale).clamp(0.0, logical_w),
            (current.y + dy as f64 / scale).clamp(0.0, logical_h),
        ));

        let pointer_focus = if self.trackpad_dragging {
            let sticky = self.focused_surface.as_ref().and_then(|s| {
                self.surface_origin_of(s).map(|o| (s.clone(), o))
            });
            self.motion_focus_with_popups(new_location, sticky)
        } else {
            self.hover_focus_at(new_location)
        };

        p.motion(
            self,
            pointer_focus,
            &PointerMotionEvent {
                location: new_location,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );

        let cfocus = self
            .focused_surface
            .as_ref()
            .map(|s| (s.clone(), (0.0, 0.0).into()));
        p.relative_motion(
            self,
            cfocus,
            &RelativeMotionEvent {
                delta: (dx as f64 / scale, dy as f64 / scale).into(),
                delta_unaccel: (dx as f64 / scale, dy as f64 / scale).into(),
                utime: (time as u64) * 1000,
            },
        );
        p.frame(self);
        self.injected_events += 1;
        engine_timing::emit_hybrid_trace(format!(
            "Trackpad relative_motion dx={:.1} dy={:.1} t={}",
            dx, dy, time
        ));
        self.last_seat_dispatch = format!("trackpad_rel dx={:.0} dy={:.0}", dx, dy);
        // Held physical-button drag applies an armed manipulation (no-op if none).
        self.apply_pointer_manipulate();
    }

    pub(crate) fn inject_mouse_position(&mut self, x: f32, y: f32, time: u32) {
        if self.current_input_mode != WinlandInputMode::Mouse {
            return;
        }
        log::debug!("[MOUSE_DIAG] inject_mouse_position x={:.0} y={:.0} t={}", x, y, time);
        if self.focused_surface.is_none() {
            self.apply_forced_focus("mouse_pos");
        }
        let pointer = self.pointer.clone();
        let location = self.logical_pt(x, y);
        let pointer_focus = if self.pointer_button_pressed {
            let sticky = self.focused_surface.as_ref().and_then(|s| {
                self.surface_origin_of(s).map(|o| (s.clone(), o))
            });
            self.motion_focus_with_popups(location, sticky)
        } else {
            self.hover_focus_at(location)
        };
        pointer.motion(
            self,
            pointer_focus,
            &PointerMotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
        self.injected_events += 1;
        if engine_timing::hybrid_trace_enabled() {
            engine_timing::emit_hybrid_trace(format!("MousePosition x={:.1} y={:.1} t={}", x, y, time));
        }
        self.last_seat_dispatch = format!("mouse_pos x={:.0} y={:.0}", x, y);
    }

    pub(crate) fn inject_trackpad_click(&mut self, state: i32, button: i32, time: u32) {
        if self.current_input_mode != WinlandInputMode::Trackpad {
            return;
        }
        let p = self.pointer.clone();
        let button_state = if state == 1 {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        p.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time,
                button: button as u32,
                state: button_state,
            },
        );
        p.frame(self);
        self.injected_events += 1;
        // Physical button state drives window-drag arming (left only).
        if button == 0x110 {
            if state == 1 {
                self.try_begin_pointer_manipulate();
            } else {
                // Aero snap before disarming (needs grab + release point).
                if let Some(grab) = self.pointer_move_grab.clone() {
                    let loc = self.pointer.current_location();
                    self.snap_maximize_on_drop(&grab, loc);
                }
                self.disarm_pointer_manipulate();
            }
        }
        engine_timing::emit_hybrid_trace(format!(
            "Trackpad click state={} btn=0x{:x} t={}",
            state, button, time
        ));
        self.last_seat_dispatch = format!("trackpad_click state={} btn=0x{:x}", state, button);

        // Two-finger right-click: a finger is held while we inject a right-click press.
        // Mark trackpad as moved so handle_trackpad_up skips tap-click generation
        // when that finger lifts, preventing the tap from dismissing the context menu.
        if state == 1 && button == 0x111 && !self.active_touch_ids.is_empty() {
            self.trackpad_moved = true;
        }
    }

    pub(crate) fn inject_routed_event(&mut self, event: &RoutedInputEvent) {
        // Entry log BEFORE any early-return filter: distinguishes "event
        // never arrived from Android" from "arrived but dropped later".
        log::debug!("EvtIn: {:?} mode={:?}", event, self.current_input_mode);
        if !engine_timing::is_rendering_active() {
            engine_timing::emit_hybrid_trace(format!(
                "inject_routed_event: dropped rendering-inactive event={:?}",
                event
            ));
            return;
        }

        // Screen lock engaged: normal surfaces receive no input at all.
        // Unlock arrives via the lock protocol itself (unlock request),
        // which bypasses this gate. NOTE: PIN entry *on* the lock surface
        // is future work — the surface is rendered and focused, but touch
        // coordinates are not yet forwarded to it.
        if self.session_locked {
            return;
        }

        self.injected_events += 1;

        if self.space.elements().next().is_none()
            && self.unmanaged_surfaces.is_empty()
            && self.focused_surface.is_none()
        {
            engine_timing::emit_hybrid_trace(format!(
                "inject_routed_event: dropped no-windows event={:?}",
                event
            ));
            return;
        }

        let focus = self.focused_surface.clone().or_else(|| {
            self.space
                .elements()
                .rev()
                .filter_map(|elem| elem.0.wl_surface().map(|s| s.as_ref().clone()))
                .find(|s| s.is_alive())
        });
        let has_focus = focus.is_some();
        let mode = self.current_input_mode;
        let _is_xwayland = focus.as_ref().map(is_xwayland_surface).unwrap_or(false);

        match mode {
            WinlandInputMode::Touch => match event {
                RoutedInputEvent::TouchDown { id, point } => {
                    // Multi-touch fallback (2+ fingers)
                    if self.active_touch_ids.len() >= 1 {
                        self.touch_two_finger_tap_active = true;
                    }
                    // SSD bar first: a consumed press must never send a
                    // button to the surface beneath the bar (rubber-band
                    // selection on the desktop). press_ssd_bar focuses,
                    // raises and stores/arms; the motion-only down keeps
                    // bookkeeping, then bar focus is restored.
                    let bar_loc = self.logical_pt(point.x, point.y);
                    if self.press_ssd_bar(*id, bar_loc, "touch").is_some() {
                        self.dispatch_touch_down(*id, point);
                        self.handle_absolute_pointer_down(*id, point, None);
                        if let Some((bwl, _)) = self.ssd_bar_at_point(bar_loc) {
                            let _ = self.apply_focus_candidate("ssd_bar_press", Some(bwl));
                        }
                        let focus = self.focused_surface.clone().or(focus);
                        self.handle_touch_down(*id, point, &focus);
                    } else {
                        self.dispatch_touch_down(*id, point);
                        self.handle_absolute_pointer_down(*id, point, Some(0x110));
                        // Re-resolve focus AFTER the pointer-down re-focus above:
                        // the pre-dispatch snapshot may point at the previous
                        // window, which would route touch-down and
                        // pointer/keyboard to different surfaces (split-brain).
                        let focus = self.focused_surface.clone().or(focus);
                        self.handle_touch_down(*id, point, &focus);
                        self.try_begin_touch_manipulate(*id, point);
                    }
                }
                RoutedInputEvent::TouchMove { id, point } => {
                    if self.handle_touch_manipulate(*id, point) {
                        if let Some(entry) = self.swipe_starts.get_mut(id) {
                            entry.2 = point.x;
                            entry.3 = point.y;
                        }
                    } else {
                        // Only clear two-finger tap if a DIFFERENT finger moves
                        if self.touch_two_finger_tap_active && self.primary_touch_id != Some(*id) {
                            self.touch_two_finger_tap_active = false;
                        }
                        self.handle_absolute_pointer_move(*id, point, &focus);
                        self.handle_touch_move(*id, point, &focus);
                    }
                }
                RoutedInputEvent::TouchUp { id } => {
                    // Aero snap before clearing: needs the grab + drop point.
                    if let Some(grab) = self.touch_move_grab.clone() {
                        let loc = self
                            .swipe_starts
                            .get(id)
                            .map(|e| self.logical_pt(e.2, e.3))
                            .unwrap_or_else(|| self.pointer.current_location());
                        self.snap_maximize_on_drop(&grab, loc);
                    }
                    self.touch_move_grab = None;
                    self.sync_interactive_from_grabs();
                    if self.swallow_touch_up_ids.remove(id) {
                        // Lift of a synthetic-click finger (right/middle):
                        // its touch-down was never forwarded, so emit no
                        // lone touch-up — drop bookkeeping only.
                        self.active_touch_ids.remove(id);
                        self.swipe_starts.remove(id);
                        if self.active_touch_ids.is_empty() {
                            self.touch_two_finger_tap_active = false;
                        }
                        self.last_seat_dispatch = format!("touch_up swallowed id={}", id);
                    } else if self.touch_two_finger_tap_active {
                        // Two-finger tap handling: all fingers are tapping.
                        // The tap point is captured BEFORE handle_touch_up
                        // drops the swipe bookkeeping.
                        let tap_pt = self
                            .swipe_starts
                            .get(id)
                            .map(|e| self.logical_pt(e.2, e.3));
                        let p = self.pointer.clone();
                        self.handle_touch_up(*id);  // removes from active_touch_ids
                        if self.active_touch_ids.is_empty() {
                            // All fingers lifted → right-click
                            self.touch_two_finger_tap_active = false;
                            // The forwarded touch pair may already have opened
                            // the client's own touch menu: dismiss anything
                            // stale, and if ANY menu remains open, keep it and
                            // skip the synthetic click (else: double menu).
                            // (Grab flag alone is insufficient: not every menu
                            // grabs.)
                            let mut fresh_menu_open = false;
                            if let Some(pt) = tap_pt {
                                self.dismiss_popup_if_outside(pt);
                                fresh_menu_open = !self.all_popup_rects().is_empty();
                            }
                            if fresh_menu_open {
                                self.last_seat_dispatch =
                                    "touch_two_finger_tap (touch menu kept)".into();
                            } else {
                            // Release left button (pressed by first TouchDown)
                            if self.pointer_button_pressed {
                                p.button(
                                    self,
                                    &ButtonEvent {
                                        serial: SERIAL_COUNTER.next_serial(),
                                        time: engine_timing::now_ms_u32(),
                                        button: 0x110,
                                        state: ButtonState::Released,
                                    },
                                );
                                p.frame(self);
                                self.pointer_button_pressed = false;
                            }
                            // Right button click
                            let ct = engine_timing::now_ms_u32();
                            p.button(
                                self,
                                &ButtonEvent {
                                    serial: SERIAL_COUNTER.next_serial(),
                                    time: ct,
                                    button: 0x111,
                                    state: ButtonState::Pressed,
                                },
                            );
                            p.frame(self);
                            p.button(
                                self,
                                &ButtonEvent {
                                    serial: SERIAL_COUNTER.next_serial(),
                                    time: ct,
                                    button: 0x111,
                                    state: ButtonState::Released,
                                },
                            );
                            p.frame(self);
                            self.primary_touch_id = None;
                            engine_timing::emit_hybrid_trace(
                                "Two-finger tap → right-click".to_string(),
                            );
                            self.last_seat_dispatch = "touch_two_finger_tap".into();
                            }
                        }
                    } else {
                        self.handle_absolute_pointer_up(*id);
                        self.handle_touch_up(*id);
                    }
                }
                RoutedInputEvent::TouchCancel { .. } => {
                    // DIAG-ONLY: a cancel arriving mid-drag is a prime abort
                    // suspect — stamp it so DndDiag can tell "fingers died
                    // first" from "abort came unprovoked".
                    self.note_input("touch-cancel");
                    let t = self.touch.clone();
                    t.cancel(self);
                    t.frame(self);
                    self.touch_move_grab = None;
                    self.disarm_pointer_manipulate();
                    self.sync_interactive_from_grabs();
                    self.ssd_armed = None;
                    self.fs_exit_candidate.clear();
                    self.swipe_starts.clear();
                    self.active_touch_ids.clear();
                    self.swallow_touch_up_ids.clear();
                    // H2: a cancelled finger must not poison later presses —
                    // stale primary_touch_id drops every subsequent down.
                    self.primary_touch_id = None;
                    self.swipe_cycle_armed = false;
                    self.touch_two_finger_tap_active = false;
                    self.last_seat_dispatch = format!("touch_cancel touch focus={}", has_focus);
                }
                RoutedInputEvent::TouchClick { id, point } => {
                    self.handle_touch_click(*id, point);
                }
                RoutedInputEvent::TouchRightClick { id, point } => {
                    // A fresh menu replaces any stale one first.
                    let rpt = self.logical_pt(point.x, point.y);
                    self.dismiss_popup_if_outside(rpt);
                    // Pure right-button press: do NOT forward a touch-down.
                    // The client would otherwise open both its touch
                    // long-press menu AND the button menu (double dropdown).
                    self.active_touch_ids.insert(*id);
                    self.swallow_touch_up_ids.insert(*id);
                    self.swipe_starts
                        .insert(*id, (point.x, point.y, point.x, point.y));
                    self.handle_touch_right_click(*id, point);
                }
                RoutedInputEvent::TouchMiddleClick { id, point } => {
                    self.active_touch_ids.insert(*id);
                    self.swallow_touch_up_ids.insert(*id);
                    self.swipe_starts
                        .insert(*id, (point.x, point.y, point.x, point.y));
                    self.handle_touch_middle_click(*id, point);
                }
                _ => {}
            },
            WinlandInputMode::Trackpad => match event {
                RoutedInputEvent::TouchDown { id, point } => {
                    self.handle_trackpad_down(*id, point);
                }
                RoutedInputEvent::TouchMove { id, point } => {
                    self.handle_trackpad_move(*id, point);
                }
                RoutedInputEvent::TouchUp { id } => {
                    self.handle_trackpad_up(*id);
                }
                RoutedInputEvent::TouchCancel { .. } => {
                    self.note_input("touch-cancel-trackpad");
                    self.trackpad_anchor = None;
                    self.trackpad_moved = false;
                    self.trackpad_dragging = false;
                    self.trackpad_tap_fingers.clear();
                    self.active_touch_ids.clear();
                    // H2b: same poison as Touch mode — a cancelled finger
                    // must not leave a stale primary that drops later downs.
                    self.primary_touch_id = None;
                    self.ssd_armed = None;
                    self.last_seat_dispatch = format!("touch_cancel trackpad focus={}", has_focus);
                }
                _ => {}
            },
            WinlandInputMode::Mouse => match event {
                RoutedInputEvent::TouchDown { id, point } => {
                    self.mouse_last_pos = (point.x, point.y);
                    // SSD bar first (same rubber-band rationale as touch):
                    // consumed presses skip the button, keep motion sync.
                    let bar_loc = self.logical_pt(point.x, point.y);
                    if self.press_ssd_bar(*id, bar_loc, "pointer").is_some() {
                        self.handle_absolute_pointer_down(*id, point, None);
                        if let Some((bwl, _)) = self.ssd_bar_at_point(bar_loc) {
                            let _ = self.apply_focus_candidate("ssd_bar_press", Some(bwl));
                        }
                    } else {
                        self.handle_absolute_pointer_down(*id, point, Some(0x110));
                    }
                }
                RoutedInputEvent::TouchRightClick { id, point } => {
                    self.mouse_last_pos = (point.x, point.y);
                    self.handle_absolute_pointer_down(*id, point, Some(0x111));
                }
                RoutedInputEvent::TouchMiddleClick { id, point } => {
                    self.mouse_last_pos = (point.x, point.y);
                    self.handle_absolute_pointer_down(*id, point, Some(0x112));
                }
                RoutedInputEvent::TouchMove { id, point } => {
                    if self.primary_touch_id == Some(*id) && self.focused_surface.is_some() {
                        use smithay::wayland::pointer_constraints::with_pointer_constraint;
                        let constrained = self
                            .focused_surface
                            .as_ref()
                            .map(|s| {
                                with_pointer_constraint::<Self, _, _>(s, &self.pointer, |c| {
                                    c.is_some()
                                })
                            })
                            .unwrap_or(false);
                        if constrained {
                            let raw_dx = point.x - self.mouse_last_pos.0;
                            let raw_dy = point.y - self.mouse_last_pos.1;
                            self.mouse_last_pos = (point.x, point.y);
                            let speed = (raw_dx * raw_dx + raw_dy * raw_dy).sqrt();
                            let accel = 1.0 + 0.3 * (speed / 300.0).min(2.0);
                            let s = self.relative_sensitivity;
                            // Locked-pointer deltas are logical like the
                            // trackpad path: divide by the output scale
                            // (unscaled deltas ran 25% hot at 1.25).
                            let scale = self.output_scale();
                            let dx = raw_dx * s * accel / scale as f32;
                            let dy = raw_dy * s * accel / scale as f32;
                            let p = self.pointer.clone();
                            let cfocus = self
                                .focused_surface
                                .as_ref()
                                .map(|s| (s.clone(), (0.0, 0.0).into()));
                            p.relative_motion(
                                self,
                                cfocus,
                                &RelativeMotionEvent {
                                    delta: (dx as f64, dy as f64).into(),
                                    delta_unaccel: (dx as f64, dy as f64).into(),
                                    utime: (engine_timing::now_ms_u32() as u64) * 1000,
                                },
                            );
                            p.frame(self);
                            if engine_timing::hybrid_trace_enabled() {
                                engine_timing::emit_hybrid_trace(format!(
                                    "Mouse constrained_relative id={} dx={:.1} dy={:.1}",
                                    id, dx, dy
                                ));
                            }
                            self.last_seat_dispatch = format!(
                                "mouse_constrained_rel id={} dx={:.0} dy={:.0}",
                                id, dx, dy
                            );
                            return;
                        }
                    }
                    self.handle_absolute_pointer_move(*id, point, &focus);
                }
                RoutedInputEvent::TouchUp { id } => {
                    self.handle_absolute_pointer_up(*id);
                }
                RoutedInputEvent::TouchCancel { .. } => {
                    self.note_input("touch-cancel-mouse");
                    // Never synthesize a Release for a Press never forwarded.
                    if !self.pointer_button_pressed {
                        log::debug!("DropBtn: mouse-cancel no-press primary={:?}", self.primary_touch_id);
                        self.primary_touch_id = None;
                        self.active_touch_ids.clear();
                        self.mouse_pressed_button = 0;
                        self.last_seat_dispatch =
                            format!("touch_cancel mouse dropped_no_press focus={}", has_focus);
                    } else {
                    if let Some(primary) = self.primary_touch_id.take() {
                        let p = self.pointer.clone();
                        let cancel_btn = self.mouse_pressed_button;
                        p.button(
                            self,
                            &ButtonEvent {
                                serial: SERIAL_COUNTER.next_serial(),
                                time: engine_timing::now_ms_u32(),
                                button: cancel_btn,
                                state: ButtonState::Released,
                            },
                        );
                        p.frame(self);
                        engine_timing::emit_hybrid_trace(format!(
                            "Mouse pointer_cancel primary={}",
                            primary
                        ));
                    }
                    }
                    self.active_touch_ids.clear();
                    self.mouse_pressed_button = 0;
                    self.ssd_armed = None;
                    self.last_seat_dispatch = format!("touch_cancel mouse focus={}", has_focus);
                }
                _ => {}
            },
        }

        // Non-touch events: handled identically for all modes
        match event {
            RoutedInputEvent::KeyDown { keycode } => {
                self.ensure_focus_for_non_pointer("key_down");

                if *keycode == 61 && self.android_modifiers.alt {
                    let dir = if self.android_modifiers.shift { -1 } else { 1 };
                    self.cycle_window_focus(dir);
                    self.last_seat_dispatch = if dir > 0 {
                        "window_switch alt+tab forward".to_string()
                    } else {
                        "window_switch alt+shift+tab backward".to_string()
                    };
                    return;
                }

                let scancode = super::keymap::android_keycode_to_xkb_scancode(*keycode);
                if scancode == 0 {
                    log::debug!(
                        "SmithayRuntime: dropped unknown Android keycode {}",
                        keycode
                    );
                    return;
                }

                let Some(keyboard) = self.keyboard.clone() else {
                    log::debug!(
                        "SmithayRuntime: dropping keydown because keyboard init is unavailable"
                    );
                    return;
                };

                if self.update_modifier_state_from_android_key(*keycode, true) {
                    self.sync_keyboard_modifiers("key_down");
                }

                // Keyboard send-point log: which surface actually holds
                // Wayland keyboard focus at key time (dead/stale vs live).
                match &self.focused_surface {
                    Some(s) => log::debug!(
                        "SendKey: down sc={} focus={}",
                        scancode,
                        self.describe_surface(s)
                    ),
                    None => log::debug!("SendKey: down sc={} focus=NONE", scancode),
                }
                keyboard.input(
                    self,
                    smithay::backend::input::Keycode::from(scancode),
                    KeyState::Pressed,
                    SERIAL_COUNTER.next_serial(),
                    engine_timing::now_ms_u32(),
                    |_data, _mods, _key| FilterResult::<()>::Forward,
                );
                self.last_seat_dispatch = format!("key_down sc={} focus={}", scancode, has_focus);
            }
            RoutedInputEvent::KeyUp { keycode } => {
                self.ensure_focus_for_non_pointer("key_up");
                let scancode = super::keymap::android_keycode_to_xkb_scancode(*keycode);
                if scancode == 0 {
                    log::debug!(
                        "SmithayRuntime: dropped unknown Android keycode {}",
                        keycode
                    );
                    return;
                }

                let Some(keyboard) = self.keyboard.clone() else {
                    log::debug!(
                        "SmithayRuntime: dropping keyup because keyboard init is unavailable"
                    );
                    return;
                };

                if self.update_modifier_state_from_android_key(*keycode, false) {
                    self.sync_keyboard_modifiers("key_up");
                }

                keyboard.input(
                    self,
                    smithay::backend::input::Keycode::from(scancode),
                    KeyState::Released,
                    SERIAL_COUNTER.next_serial(),
                    engine_timing::now_ms_u32(),
                    |_data, _mods, _key| FilterResult::<()>::Forward,
                );
                self.last_seat_dispatch = format!("key_up sc={} focus={}", scancode, has_focus);
            }
            RoutedInputEvent::TextCommit { text } => {
                self.ensure_focus_for_non_pointer("text_commit");
                log::info!("[KBD_DIAG] TextCommit text={:?}", text);
                if let Some(keyboard) = self.keyboard.clone() {
                    if keyboard.is_grabbed() {
                        log::info!("[KBD_DIAG] TextCommit is_grabbed=true — skipping inject");
                        return;
                    }
                    log::info!("[KBD_DIAG] TextCommit is_grabbed=false — proceeding");
                }
                self.inject_text_commit(text);
            }
            RoutedInputEvent::GestureScroll { dx, dy, rx, ry } => {
                // Send smooth scroll with discrete (v120) steps so that both
                // Wayland-native and XWayland clients receive scroll events.
                //
                // Scroll must follow an open menu: re-resolve focus with
                // popup priority on EVERY scroll event, otherwise a stale
                // parent focus swallows menu scrolling after the first tick.
                // (Pointer focus was already established by
                // handle_absolute_pointer_down() on the initial touch-down, so
                // we don't send a redundant pointer.motion() that would show
                // the hardware cursor in touch mode — except here, where the
                // focus target itself may have changed to a popup.)
                //
                // If pointer focus is missing (edge case), hit-test the centroid
                // and inject a motion event to re-establish it.
                let pointer = self.pointer.clone();
                {
                    let logical_xy = self.logical_pt(*rx, *ry);
                    if let Some((pwl, (pox, poy))) = self.popup_origin_at(logical_xy) {
                        pointer.motion(
                            self,
                            Some((pwl, (pox as f64, poy as f64).into())),
                            &PointerMotionEvent {
                                location: logical_xy,
                                serial: SERIAL_COUNTER.next_serial(),
                                time: engine_timing::now_ms_u32(),
                            },
                        );
                        pointer.frame(self);
                    }
                }
                if pointer.current_focus().is_none() {
                    if let Some(surface) = self
                        .choose_focus_at_point(self.logical_pt(*rx, *ry))
                        .or_else(|| self.focused_surface.clone())
                    {
                        let logical_xy = self.logical_pt(*rx, *ry);
                        if let Some(origin) = self.surface_origin_of(&surface) {
                        pointer.motion(
                            self,
                            Some((surface, origin)),
                            &PointerMotionEvent {
                                location: logical_xy,
                                serial: SERIAL_COUNTER.next_serial(),
                                time: engine_timing::now_ms_u32(),
                            },
                        );
                        pointer.frame(self);
                        }
                    }
                }
                let sensitivity =
                    crate::android::command_channel::get_scroll_sensitivity() as f64;
                let value_x = -(*dx as f64) * sensitivity;
                let value_y = -(*dy as f64) * sensitivity;
                // v120 = 120 per discrete "click". Map a normalised centroid
                // delta of ~0.01 to one click (120).
                let v120_x = (value_x * 12000.0) as i32;
                let v120_y = (value_y * 12000.0) as i32;
                let axis = AxisFrame::new(engine_timing::now_ms_u32())
                    .source(AxisSource::Finger)
                    .v120(Axis::Horizontal, v120_x)
                    .value(Axis::Horizontal, value_x)
                    .v120(Axis::Vertical, v120_y)
                    .value(Axis::Vertical, value_y);
                pointer.axis(self, axis);
                pointer.frame(self);
                self.last_seat_dispatch = format!(
                    "scroll dx={:.3} dy={:.3} v120_x={} v120_y={} rx={:.0} ry={:.0}",
                    dx, dy, v120_x, v120_y, rx, ry,
                );
            }
            RoutedInputEvent::GestureScrollEnd => {
                let pointer = self.pointer.clone();
                let end_axis = AxisFrame::new(engine_timing::now_ms_u32())
                    .source(AxisSource::Finger)
                    .stop(Axis::Horizontal)
                    .stop(Axis::Vertical);
                pointer.axis(self, end_axis);
                pointer.frame(self);
                self.last_seat_dispatch = "scroll_end".into();
            }
            _ => {}
        }

        engine_timing::emit_hybrid_trace(format!(
            "inject_routed_event mode={:?} event={:?}",
            mode, event
        ));
    }

    fn find_keycode_for_char(&self, ch: char) -> Option<(u32, bool)> {
        let target = xkbcommon::xkb::Keysym::from_char(ch);
        let keymap = &self.xkb_keymap.0;
        let min = keymap.min_keycode().raw();
        let max = keymap.max_keycode().raw();

        for raw in min..=max {
            let kc = xkbcommon::xkb::Keycode::new(raw);

            let syms = keymap.key_get_syms_by_level(kc, 0, 0);
            if syms.contains(&target) {
                return Some((raw, false));
            }

            let syms = keymap.key_get_syms_by_level(kc, 0, 1);
            if syms.contains(&target) {
                return Some((raw, true));
            }
        }

        None
    }

    fn find_keycode_for_char_all_layouts(&self, ch: char) -> Option<(u32, bool, u32)> {
        let target = xkbcommon::xkb::Keysym::from_char(ch);
        let keymap = &self.xkb_keymap.0;
        let min = keymap.min_keycode().raw();
        let max = keymap.max_keycode().raw();
        let num_layouts = keymap.num_layouts();

        for raw in min..=max {
            let kc = xkbcommon::xkb::Keycode::new(raw);

            for group in 0..num_layouts {
                let syms = keymap.key_get_syms_by_level(kc, group, 0);
                if syms.contains(&target) {
                    return Some((raw, false, group));
                }
                let syms = keymap.key_get_syms_by_level(kc, group, 1);
                if syms.contains(&target) {
                    return Some((raw, true, group));
                }
            }
        }

        None
    }

    pub(crate) fn inject_text_commit(&mut self, text: &str) {
        log::info!("[KBD_DIAG] inject_text_commit text={:?} needs_protocol={}", text, crate::android::backend::wayland::arabic_input::needs_text_input_protocol(text));
        // Non‑Latin text → text‑input protocol path (Wayland apps)
        if crate::android::backend::wayland::arabic_input::needs_text_input_protocol(text) {
            if crate::android::backend::wayland::arabic_input::commit_text_via_protocol(self, text)
            {
                return;
            }
            // XWayland fallback: switch xkb layout, inject keys, restore
            log::info!(
                "inject_text_commit: text‑input unavailable, trying XWayland fallback for {:?}",
                text,
            );
            self.inject_text_via_xwayland(text);
            return;
        }

        let modifier_active = self.android_modifiers.ctrl || self.android_modifiers.alt;
        for ch in text.chars() {
            let ch = if modifier_active {
                ch.to_ascii_lowercase()
            } else {
                ch
            };

            if let Some((scancode, with_shift)) = self.find_keycode_for_char(ch) {
                let suppress_shift = modifier_active && with_shift;

                log::debug!(
                    "inject_text_commit: char={:?} U+{:04X} scancode={} shift={} suppress={} ctrl={} alt={}",
                    ch, ch as u32, scancode, with_shift, suppress_shift,
                    self.android_modifiers.ctrl, self.android_modifiers.alt,
                );

                if with_shift && !suppress_shift {
                    self.inject_key_scancode(42 + 8, KeyState::Pressed);
                }

                self.inject_key_scancode(scancode, KeyState::Pressed);
                self.inject_key_scancode(scancode, KeyState::Released);

                if with_shift && !suppress_shift {
                    self.inject_key_scancode(42 + 8, KeyState::Released);
                }
            } else {
                log::info!(
                    "[KBD_DIAG] find_keycode_for_char FAILED U+{:04X} char={:?}",
                    ch as u32, ch
                );
            }
        }
    }

    fn inject_text_via_xwayland(&mut self, text: &str) {
        let Some(keyboard) = self.keyboard.clone() else {
            log::warn!("inject_text_via_xwayland: no keyboard");
            return;
        };

        // Switch compositor's xkb state to Arabic and notify XWayland
        keyboard.set_active_layout(self, Layout(1));

        for ch in text.chars() {
            if let Some((scancode, with_shift, _group)) = self.find_keycode_for_char_all_layouts(ch)
            {
                log::debug!(
                    "inject_text_via_xwayland: char={:?} U+{:04X} scancode={} shift={}",
                    ch,
                    ch as u32,
                    scancode,
                    with_shift,
                );

                if with_shift {
                    self.inject_key_scancode(42 + 8, KeyState::Pressed);
                }
                self.inject_key_scancode(scancode, KeyState::Pressed);
                self.inject_key_scancode(scancode, KeyState::Released);
                if with_shift {
                    self.inject_key_scancode(42 + 8, KeyState::Released);
                }
            } else {
                log::warn!(
                    "inject_text_via_xwayland: unsupported char {:?} (U+{:04X})",
                    ch,
                    ch as u32
                );
            }
        }

        // Restore to US layout
        keyboard.set_active_layout(self, Layout(0));
    }

    pub(crate) fn inject_key_scancode(&mut self, scancode: u32, state: KeyState) {
        log::info!("[KBD_DIAG] inject_key_scancode sc={} state={:?}", scancode, state);
        let Some(keyboard) = self.keyboard.clone() else {
            log::debug!(
                "SmithayRuntime: dropping text commit because keyboard init is unavailable"
            );
            return;
        };
        keyboard.input(
            self,
            smithay::backend::input::Keycode::from(scancode),
            state,
            SERIAL_COUNTER.next_serial(),
            engine_timing::now_ms_u32(),
            |_data, _mods, _key| FilterResult::<()>::Forward,
        );
    }
}
