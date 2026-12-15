//! xfwm4-theme-driven SSD bar assembly — W3a(t)-v1.
//!
//! Clean-room implementation written from the theme DATA (themerc + XPM)
//! and documented xfwm4 layout rules (pieces L-to-R, button letters,
//! narrow-window fit rule). No xfwm4 code is used or copied.
//!
//! v1 scope:
//! - title pieces title-1..5 (active/inactive), full_width_title layout.
//! - buttons hide/maximize/close on the right (active/inactive/pressed).
//!   Shade/stick/menu arrive with their features (W3c/W3d), never drawn dead.
//! - side + bottom border strips (skipped when maximized).
//! - NO title text (W3b via JNI), NO hover/prelight (touch-first).
//! - symbolic XPM colors resolve through the `c` hex field; a missing or
//!   unparseable color falls back to opaque mid-gray (logged once) so the
//!   bar never punches holes. The lavender-gate (screencap + pixel check)
//!   judges fidelity at build time.
//! - missing/broken theme -> caller keeps the procedural gray bar.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "smithay_android")]
use super::input_router::SsdHit;

// ---------------------------------------------------------------------------
// Theme selection + symbol table scope
// ---------------------------------------------------------------------------

/// v1 LOADED theme — written design decision, not a guest read: the guest
/// has NO xfwm4 configuration (no xfwm4.xml in user or system xdg; xfconf
/// unreachable since xfwm4 never runs), so no theme can be "read" from it.
/// Greybird is chosen for its sane fixed colors (Default degrades to gray
/// placeholders) and closer-to-xfce look. Default remains the fallback
/// when Greybird is absent. Greybird geometry is 24px (vs Default 29px);
/// bar_h, cells and bands all follow the loaded theme.
const LOADED_THEME: &str = "Greybird";
/// Fallback when LOADED_THEME is absent on disk.
const FALLBACK_THEME: &str = "Default";

/// Warn-once gate for unresolvable symbols on non-Greybird themes.
static SYMBOL_WARNED: AtomicBool = AtomicBool::new(false);

/// Greybird-measured symbol fallbacks (from the theme's own shipped files).
/// Applied ONLY when the loaded theme IS Greybird: symbol roles
/// (color_2/mid_2/shadow_2) are theme-specific, and mixing palettes across
/// themes yields incoherent mixes. Anything else falls to opaque gray.
fn greybird_symbol_hex(name: &str) -> Option<[u8; 3]> {
    let n = name.to_ascii_lowercase();
    if n.contains("text_shadow") {
        return Some([0xEC, 0xEC, 0xEC]);
    }
    if n.contains("text") {
        // Glyph pixels (rendered title text uses themerc colors at W3b).
        return Some([0, 0, 0]);
    }
    if n.ends_with("hilight_2") || n.ends_with("hilight_1") {
        return Some([0xFF, 0xFF, 0xFF]);
    }
    if n.ends_with("shadow_2") || n.ends_with("shadow_1") {
        return Some([0x93, 0x93, 0x93]);
    }
    if n.ends_with("mid_2")
        || n.ends_with("mid_1")
        || n.ends_with("color_2")
        || n.ends_with("color_1")
    {
        return Some([0xDE, 0xDE, 0xDE]);
    }
    None
}

// ---------------------------------------------------------------------------
// XPM (XPM3 C-style, chars-per-pixel == 1, as shipped by xfwm4 themes)
// ---------------------------------------------------------------------------

struct RawXpm {
    w: i32,
    h: i32,
    rows: Vec<Vec<u8>>, // palette indices per pixel, row-major
    palette: Vec<[u8; 4]>, // resolved RGBA per index
}

/// Parse one XPM image from file text. Returns rows of palette indices plus
/// the resolved palette. Unknown color names become opaque mid-gray (never
/// transparent) so a bad line can't punch holes in the bar.
fn parse_xpm(text: &str, theme: &str) -> Option<RawXpm> {
    // Collect quoted strings: "..." possibly followed by ',' / '};'.
    let mut strs: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(a) = t.find('"') {
            if let Some(b) = t.rfind('"') {
                if b > a {
                    strs.push(t[a + 1..b].to_string());
                }
            }
        }
    }
    if strs.is_empty() {
        return None;
    }
    let head: Vec<&str> = strs[0].split_whitespace().collect();
    if head.len() < 4 {
        return None;
    }
    let w: i32 = head[0].parse().ok()?;
    let h: i32 = head[1].parse().ok()?;
    let ncolors: usize = head[2].parse().ok()?;
    let cpp: usize = head[3].parse().ok()?;
    if w <= 0 || h <= 0 || ncolors == 0 || cpp != 1 {
        return None;
    }
    if strs.len() < 1 + ncolors + h as usize {
        return None;
    }
    // Palette: "<key> c <spec> [s <symbolic> ...]". Resolution follows the
    // loaded theme's scope (Greybird table, else gray for symbols).
    let mut keys: Vec<u8> = Vec::with_capacity(ncolors);
    let mut palette: Vec<[u8; 4]> = Vec::with_capacity(ncolors);
    let mut gray_logged = false;
    for line in strs.iter().skip(1).take(ncolors) {
        let key = line.as_bytes().first().copied().unwrap_or(b' ');
        keys.push(key);
        let rgba = parse_xpm_color(line, theme).unwrap_or_else(|| {
            if !gray_logged {
                log::warn!("ssd-theme: unparseable XPM color '{}', using gray", line);
                gray_logged = true;
            }
            [170, 170, 170, 255]
        });
        palette.push(rgba);
    }
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(h as usize);
    for line in strs.iter().skip(1 + ncolors).take(h as usize) {
        let bytes = line.as_bytes();
        let mut row: Vec<u8> = Vec::with_capacity(w as usize);
        for x in 0..w as usize {
            let k = bytes.get(x).copied().unwrap_or(b' ');
            let idx = keys.iter().position(|&kk| kk == k).unwrap_or(0) as u8;
            row.push(idx);
        }
        rows.push(row);
    }
    Some(RawXpm { w, h, rows, palette })
}

/// Parse an XPM `c` color spec within a full color line, with the loaded
/// theme's symbol scope: a present `s` name resolves through the theme
/// table (Greybird only); on other themes symbols are unresolvable
/// offline and fall to opaque gray + warn-once. Lines without `s` use
/// the `c` hex directly ("None" -> transparent).
/// Known placeholder `c` values shipped by xfwm4 themes alongside `s`
/// names (measured in Default: lavender + sage). A symbolic line carrying
/// any OTHER hex keeps its hex: glyph blacks etc. are real colors that
/// must not be grayed out (else buttons vanish into the bar).
fn is_placeholder_hex(v: &str) -> bool {
    matches!(
        v.to_ascii_lowercase().as_str(),
        "#c0c0ff" | "#b4bab4"
    )
}

fn hex_to_rgba(v: &str) -> Option<[u8; 4]> {
    if v.eq_ignore_ascii_case("none") {
        return Some([0, 0, 0, 0]);
    }
    if let Some(hex) = v.strip_prefix('#') {
        let h = hex.as_bytes();
        let nib = |c: u8| -> Option<u8> {
            match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                b'A'..=b'F' => Some(c - b'A' + 10),
                _ => None,
            }
        };
        if h.len() == 3 {
            let r = nib(h[0])?;
            let g = nib(h[1])?;
            let b = nib(h[2])?;
            return Some([r * 17, g * 17, b * 17, 255]);
        }
        if h.len() >= 6 {
            let v = |i: usize| -> Option<u8> { Some(nib(h[i])? * 16 + nib(h[i + 1])?) };
            return Some([v(0)?, v(2)?, v(4)?, 255]);
        }
    }
    None
}

fn parse_xpm_color(spec: &str, theme: &str) -> Option<[u8; 4]> {
    let mut it = spec.split_whitespace();
    let mut cval: Option<&str> = None;
    let mut sval: Option<&str> = None;
    while let Some(k) = it.next() {
        if k == "c" {
            cval = it.next();
        } else if k == "s" {
            sval = it.next();
        }
    }
    if let Some(sym) = sval {
        // Symbolic line with a REAL hex keeps it (glyph blacks must stay
        // black); only known placeholders resolve through the table.
        if let Some(c) = cval {
            if !is_placeholder_hex(c) {
                if let Some(px) = hex_to_rgba(c) {
                    return Some(px);
                }
            }
        }
        if theme == "Greybird" {
            if let Some(rgb) = greybird_symbol_hex(sym) {
                return Some([rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        if !SYMBOL_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!(
                "ssd-theme: unresolvable symbol '{}' (theme {}), using gray",
                sym,
                theme
            );
        }
        return Some([170, 170, 170, 255]);
    }
    let v = cval?;
    hex_to_rgba(v)
}

// ---------------------------------------------------------------------------
// themerc
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ThemeRc {
    button_spacing: i32,
    button_offset: i32,
    full_width_title: bool,
}

fn parse_themerc(text: &str) -> ThemeRc {
    let mut rc = ThemeRc {
        button_spacing: 2,
        button_offset: 0,
        full_width_title: true,
    };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(eq) = t.find('=') {
            let (k, v) = (t[..eq].trim(), t[eq + 1..].trim());
            match k {
                "button_spacing" => {
                    rc.button_spacing = v.parse().unwrap_or(rc.button_spacing).max(0)
                }
                "button_offset" => {
                    rc.button_offset = v.parse().unwrap_or(rc.button_offset).max(0)
                }
                "full_width_title" => rc.full_width_title = v != "false" && v != "0",
                _ => {}
            }
        }
    }
    rc
}

// ---------------------------------------------------------------------------
// Theme model
// ---------------------------------------------------------------------------

/// One button's image set (right-side v1 set: H/M/C). Widths come from the
/// images themselves (menu is 22px, others 21px in Default).
#[derive(Debug)]
struct ButtonImgs {
    w: i32,
    h: i32,
    active: Vec<u8>,
    inactive: Vec<u8>,
    pressed: Vec<u8>,
}

/// State bits for the bar cache key.
const ST_ACTIVE: u8 = 1;
const ST_MAXIMIZED: u8 = 2;

#[derive(Debug)]
pub struct SsdTheme {
    pub bar_h: i32,
    spacing: i32,
    offset: i32,
    // title pieces [1..5] per state.
    active_pieces: [Vec<u8>; 5],
    inactive_pieces: [Vec<u8>; 5],
    piece_dims: [(i32, i32); 5], // (w,h) per piece index (state-independent)
    buttons: HashMap<char, ButtonImgs>, // 'H','M','C' v1 (+toggled maximize)
    max_toggled: Option<ButtonImgs>,
    sides_active: Vec<u8>,   // left-active strip pixels
    sides_inactive: Vec<u8>, // left-inactive strip pixels
    side_dims: (i32, i32),
    bottom_active: Vec<u8>,
    bottom_inactive: Vec<u8>,
    bottom_dims: (i32, i32),
    cache: RefCell<HashMap<(i32, u8, u8), Vec<u8>>>, // (width,state,pressed) -> bar
}

fn read_file(dir: &str, name: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/{}", dir, name)).ok()
}

fn load_piece(dir: &str, base: &str, state: &str, theme: &str) -> Option<(Vec<u8>, i32, i32)> {
    let text = read_file(dir, &format!("{}-{}.xpm", base, state))?;
    let raw = parse_xpm(&text, theme)?;
    let mut px = vec![0u8; (raw.w * raw.h * 4) as usize];
    for (y, row) in raw.rows.iter().enumerate() {
        for (x, &idx) in row.iter().enumerate() {
            let c = raw.palette.get(idx as usize).copied().unwrap_or([170, 170, 170, 255]);
            let o = ((y as i32 * raw.w + x as i32) * 4) as usize;
            // Channel order: the Shm RenderItem path consumes byte0 as
            // BLUE (verified live: XPM #C0C0FF rendered #FFC0C0 pre-swap),
            // so XPM RGBA is stored BGRA here. (The old procedural bar
            // sidestepped this with grays-only pixels.)
            px[o] = c[2];
            px[o + 1] = c[1];
            px[o + 2] = c[0];
            px[o + 3] = c[3];
        }
    }
    Some((px, raw.w, raw.h))
}

fn load_button(dir: &str, base: &str, theme: &str) -> Option<ButtonImgs> {
    let (active, w, h) = load_piece(dir, base, "active", theme)?;
    let (inactive, _, _) = load_piece(dir, base, "inactive", theme)?;
    // Pressed falls back to active (same dims assumed; themes ship matching sets).
    let (pressed, _, _) =
        load_piece(dir, base, "pressed", theme).unwrap_or((active.clone(), w, h));
    Some(ButtonImgs {
        w,
        h,
        active,
        inactive,
        pressed,
    })
}

/// Guest rootfs candidates (mirrors selection.rs distro list).
const ROOTFS_CANDIDATES: &[&str] = &["rootfs_ubuntu", "rootfs_kali"];
const APP_FILES: &str = "/data/data/com.winland.server/files";

/// Load the LOADED_THEME xfwm4 theme (FALLBACK_THEME when absent).
/// Returns None when anything essential is missing (caller keeps the
/// procedural gray bar). The actually-loaded name drives symbol
/// resolution (Greybird table vs gray), NOT the LOADED constant.
pub fn load_theme() -> Option<SsdTheme> {
    let mut dir = String::new();
    let mut tname = LOADED_THEME;
    for name in [LOADED_THEME, FALLBACK_THEME] {
        let mut found = String::new();
        for root in ROOTFS_CANDIDATES {
            let cand = format!("{}/{}/usr/share/themes/{}/xfwm4", APP_FILES, root, name);
            if std::path::Path::new(&format!("{}/themerc", cand)).exists() {
                found = cand;
                break;
            }
        }
        if !found.is_empty() {
            dir = found;
            tname = name;
            break;
        }
    }
    if dir.is_empty() {
        log::warn!("ssd-theme: no guest xfwm4 theme dir found");
        return None;
    }
    log::info!("ssd-theme: loading '{}' theme", tname);
    let rc_text = read_file(&dir, "themerc").unwrap_or_default();
    let rc = parse_themerc(&rc_text);

    // Title pieces 1..5, both states. Bar height comes from title-3-active
    // (xfwm4 frameDecorationTop), shared by draw + hit downstream.
    let mut active_pieces: [Vec<u8>; 5] = Default::default();
    let mut inactive_pieces: [Vec<u8>; 5] = Default::default();
    let mut dims = [(0, 0); 5];
    for (i, base) in ["title-1", "title-2", "title-3", "title-4", "title-5"]
        .iter()
        .enumerate()
    {
        let (a, w, h) = load_piece(&dir, base, "active", tname)?;
        let (ia, _, _) = load_piece(&dir, base, "inactive", tname)?;
        dims[i] = (w, h);
        active_pieces[i] = a;
        inactive_pieces[i] = ia;
    }
    let bar_h = dims[2].1;
    if bar_h <= 0 {
        return None;
    }
    // Buttons H/M/C (+toggled maximize for the maximized restore icon).
    let mut buttons = HashMap::new();
    for (letter, base) in [('H', "hide"), ('M', "maximize"), ('C', "close")] {
        buttons.insert(letter, load_button(&dir, base, tname)?);
    }
    let max_toggled = load_button(&dir, "maximize-toggled", tname);
    // Borders (optional: bar still works without them).
    let (sides_active, side_dims) = load_piece(&dir, "left", "active", tname)
        .map(|(p, w, h)| (p, (w, h)))
        .unwrap_or_else(|| (Vec::new(), (0, 0)));
    let sides_inactive = load_piece(&dir, "left", "inactive", tname)
        .map(|(p, _, _)| p)
        .unwrap_or_default();
    let (bottom_active, bottom_dims) = load_piece(&dir, "bottom", "active", tname)
        .map(|(p, w, h)| (p, (w, h)))
        .unwrap_or_else(|| (Vec::new(), (0, 0)));
    let bottom_inactive = load_piece(&dir, "bottom", "inactive", tname)
        .map(|(p, _, _)| p)
        .unwrap_or_default();

    log::info!(
        "ssd-theme: loaded {} bar_h={} pieces={:?} buttons=HMC{}",
        dir,
        bar_h,
        dims,
        if max_toggled.is_some() { "+maxT" } else { "" }
    );
    Some(SsdTheme {
        bar_h,
        spacing: rc.button_spacing,
        offset: rc.button_offset,
        active_pieces,
        inactive_pieces,
        piece_dims: dims,
        buttons,
        max_toggled,
        sides_active,
        sides_inactive,
        side_dims,
        bottom_active,
        bottom_inactive,
        bottom_dims,
        cache: RefCell::new(HashMap::new()),
    })
}

/// Procedural restore mark (overlapping-windows square) used ONLY when a
/// theme ships no maximize-toggled art (Greybird v1 case): a simple glyph
/// in the button tone, so the maximize button never swaps meaning.
fn draw_restore_overlay(
    dst: &mut [u8],
    dst_w: i32,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    tone: [u8; 4],
) {
    let mut dot = |x: i32, y: i32| {
        if x < 0 || y < 0 {
            return;
        }
        let i = ((y * dst_w + x) * 4) as usize;
        if i + 3 < dst.len() {
            dst[i..i + 4].copy_from_slice(&tone);
        }
    };
    let t = 2;
    for k in 0..t {
        for x in 0..w {
            dot(x0 + x, y0 + k);
            dot(x0 + x, y0 + h - 1 - k);
        }
        for y in 0..h {
            dot(x0 + k, y0 + y);
            dot(x0 + w - 1 - k, y0 + y);
        }
    }
}

fn blit(dst: &mut [u8], dst_w: i32, dx: i32, dy: i32, src: &[u8], sw: i32, sh: i32) {    if sw <= 0 || sh <= 0 {
        return;
    }
    for y in 0..sh {
        let yy = dy + y;
        if yy < 0 {
            continue;
        }
        for x in 0..sw {
            let xx = dx + x;
            if xx < 0 {
                continue;
            }
            let di = ((yy * dst_w + xx) * 4) as usize;
            let si = ((y * sw + x) * 4) as usize;
            if di + 3 >= dst.len() || si + 3 >= src.len() {
                continue;
            }
            // v1: opaque tile copy (theme cells carry their own background).
            // Alpha below is preserved for future translucent themes.
            let a = src[si + 3] as u32;
            if a == 255 {
                dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
            } else if a > 0 {
                for k in 0..3 {
                    let d = dst[di + k] as u32;
                    let s = src[si + k] as u32;
                    dst[di + k] = ((d * (255 - a) + s * a) / 255) as u8;
                }
                if dst[di + 3] < src[si + 3] {
                    dst[di + 3] = src[si + 3];
                }
            }
        }
    }
}

impl SsdTheme {
    /// Right-side button cells for `width`: (letter, x0, cell_w), placed
    /// right-to-left with spacing (xfwm4 frame.c right loop). Applies the
    /// narrow-window fit rule: cells that would cross the left bound
    /// (end of T1+T2) are dropped. v1 order C, M, H.
    pub fn layout_buttons(&self, width: i32) -> Vec<(char, i32, i32)> {
        let mut cells = Vec::new();
        if width <= 0 {
            return cells;
        }
        let bound = self.piece_dims[0].0 + self.piece_dims[1].0;
        let mut x = width - self.offset;
        for letter in ['C', 'M', 'H'] {
            let Some(b) = self.buttons.get(&letter) else {
                continue;
            };
            let nx = x - b.w - self.spacing;
            if nx < bound {
                continue;
            }
            cells.push((letter, nx, b.w));
            x = nx;
        }
        cells
    }

    /// Hit zone for a point in bar coordinates (rel_x in [0,width)).
    /// Mirrors layout_buttons so hit and draw can never disagree.
    #[cfg(feature = "smithay_android")]
    pub(crate) fn hit_zone(&self, rel_x: i32, width: i32) -> SsdHit {
        if rel_x < 0 || rel_x >= width {
            return SsdHit::None;
        }
        for (letter, x0, w) in self.layout_buttons(width) {
            if rel_x >= x0 && rel_x < x0 + w {
                return match letter {
                    'C' => SsdHit::Close,
                    'M' => SsdHit::Max,
                    'H' => SsdHit::Min,
                    _ => SsdHit::Move,
                };
            }
        }
        SsdHit::Move
    }

    /// Compose the titlebar for `width` (client logical width).
    /// `pressed` is a button letter held down (C/M/H) or None.
    /// `maximized` swaps the Max icon for the toggled (restore) one.
    pub fn bar_pixels(
        &self,
        width: i32,
        active: bool,
        maximized: bool,
        pressed: Option<char>,
    ) -> (Vec<u8>, i32, i32) {
        if width <= 0 {
            return (Vec::new(), 0, 0);
        }
        let mut state: u8 = if active { ST_ACTIVE } else { 0 };
        if maximized {
            state |= ST_MAXIMIZED;
        }
        let pcode: u8 = match pressed {
            Some('C') => 1,
            Some('M') => 2,
            Some('H') => 3,
            _ => 0,
        };
        if let Some(hit) = self.cache.borrow().get(&(width, state, pcode)) {
            return (hit.clone(), width, self.bar_h);
        }
        let pieces = if active {
            &self.active_pieces
        } else {
            &self.inactive_pieces
        };
        let (w1, w2, w4, w5) = (
            self.piece_dims[0].0,
            self.piece_dims[1].0,
            self.piece_dims[3].0,
            self.piece_dims[4].0,
        );
        // full_width_title (Default): edges at the bar ends, middle stretches.
        // w1/w5 are the corner pieces' own widths.
        let right = width - w5;
        let mut out = vec![0u8; (width * self.bar_h * 4) as usize];
        // T1 + T2.
        blit(&mut out, width, 0, 0, &pieces[0], w1.min(width), self.bar_h);
        blit(&mut out, width, w1, 0, &pieces[1], w2, self.bar_h);
        // T3 stretched across the middle.
        let mid_start = (w1 + w2).max(0);
        let mid_end = (right - w4).max(mid_start);
        let (t3, t3w, _) = (&pieces[2], self.piece_dims[2].0, self.piece_dims[2].1);
        if mid_end > mid_start && t3w > 0 {
            let mut x = mid_start;
            while x < mid_end {
                let w = (mid_end - x).min(t3w);
                // blit a vertical slice of T3 (partial tile at the tail).
                for y in 0..self.bar_h {
                    for k in 0..w {
                        let di = ((y * width + x + k) * 4) as usize;
                        let si = ((y * t3w + k) * 4) as usize;
                        if di + 3 < out.len() && si + 3 < t3.len() {
                            out[di..di + 4].copy_from_slice(&t3[si..si + 4]);
                        }
                    }
                }
                x += w;
            }
        }
        // T4 + T5 (clamped to the bar end; narrow bars skip what won't fit,
        // mirroring the xfwm4 narrow-window rule).
        if right - w4 >= 0 {
            blit(&mut out, width, right - w4, 0, &pieces[3], w4, self.bar_h);
        }
        if right >= 0 {
            blit(&mut out, width, right, 0, &pieces[4], w5.min((width - right).max(0)), self.bar_h);
        }
        // Right-side buttons, placed right-to-left (frame.c right loop):
        // v1 order C, M, H; maximized uses the toggled icon when shipped,
        // else the base icon plus a procedural restore overlay (same tone).
        // Cells (with the narrow-window fit rule) come from layout_buttons
        // so draw and hit-test share one layout.
        for (letter, nx, _bw) in self.layout_buttons(width) {
            let (imgs, restore_overlay) = if letter == 'M' && maximized {
                match self.max_toggled.as_ref() {
                    Some(t) => (Some(t), false),
                    None => (self.buttons.get(&letter), true),
                }
            } else {
                (self.buttons.get(&letter), false)
            };
            let Some(b) = imgs else { continue };
            let set = if !active {
                &b.inactive
            } else if pressed == Some(letter) {
                &b.pressed
            } else {
                &b.active
            };
            let by = ((self.bar_h - b.h + 1) / 2).max(0);
            blit(&mut out, width, nx, by, set, b.w, b.h);
            if restore_overlay {
                // Glyph tones measured from Greybird button art.
                let tone = if active {
                    [0x70, 0x70, 0x70, 255]
                } else {
                    [0xBB, 0xBB, 0xBB, 255]
                };
                // Peek-behind square at the cell's top-right (8x8 outline).
                draw_restore_overlay(&mut out, width, nx + b.w - 8 - 2, by + 2, 8, 8, tone);
            }
        }
        self.cache
            .borrow_mut()
            .insert((width, state, pcode), out.clone());
        (out, width, self.bar_h)
    }

    /// Left border strip tiled over `height` (None when theme lacks sides).
    pub fn side_strip(&self, height: i32, active: bool) -> Option<(Vec<u8>, i32, i32)> {
        if self.side_dims.0 <= 0 || height <= 0 {
            return None;
        }
        let src = if active {
            &self.sides_active
        } else {
            &self.sides_inactive
        };
        if src.is_empty() {
            return None;
        }
        let (sw, sh) = self.side_dims;
        let mut out = vec![0u8; (sw * height * 4) as usize];
        let mut y = 0;
        while y < height {
            let h = (height - y).min(sh);
            for yy in 0..h {
                for x in 0..sw {
                    let di = (((y + yy) * sw + x) * 4) as usize;
                    let si = ((yy * sw + x) * 4) as usize;
                    if di + 3 < out.len() && si + 3 < src.len() {
                        out[di..di + 4].copy_from_slice(&src[si..si + 4]);
                    }
                }
            }
            y += h;
        }
        Some((out, sw, height))
    }

    /// Bottom border strip tiled over `width` (None when theme lacks it).
    pub fn bottom_strip(&self, width: i32, active: bool) -> Option<(Vec<u8>, i32, i32)> {
        if self.bottom_dims.1 <= 0 || width <= 0 {
            return None;
        }
        let src = if active {
            &self.bottom_active
        } else {
            &self.bottom_inactive
        };
        if src.is_empty() {
            return None;
        }
        let (sw, sh) = self.bottom_dims;
        let mut out = vec![0u8; (width * sh * 4) as usize];
        let mut x = 0;
        while x < width {
            let w = (width - x).min(sw);
            for y in 0..sh {
                for k in 0..w {
                    let di = ((y * width + x + k) * 4) as usize;
                    let si = ((y * sw + k) * 4) as usize;
                    if di + 3 < out.len() && si + 3 < src.len() {
                        out[di..di + 4].copy_from_slice(&src[si..si + 4]);
                    }
                }
            }
            x += w;
        }
        Some((out, width, sh))
    }

    pub fn side_width(&self) -> i32 {
        self.side_dims.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_direct_hex_no_symbol() {
        // No `s` name: `c` hex used verbatim.
        assert_eq!(
            parse_xpm_color("  c #DEDEDE", "Default"),
            Some([0xDE, 0xDE, 0xDE, 255])
        );
        assert_eq!(
            parse_xpm_color("  c #fff", "Default"),
            Some([0xFF, 0xFF, 0xFF, 255])
        );
        assert_eq!(
            parse_xpm_color("  c None", "Default"),
            Some([0, 0, 0, 0])
        );
    }

    #[test]
    fn color_symbol_greybird_table() {
        // Loaded theme IS Greybird: suffix table resolves, c ignored.
        assert_eq!(
            parse_xpm_color(". c #C0C0FF s active_mid_2", "Greybird"),
            Some([0xDE, 0xDE, 0xDE, 255])
        );
        assert_eq!(
            parse_xpm_color("@ c #949594 s active_shadow_2", "Greybird"),
            Some([0x93, 0x93, 0x93, 255])
        );
        assert_eq!(
            parse_xpm_color("# c #000000 s active_text_color", "Greybird"),
            Some([0, 0, 0, 255])
        );
    }

    #[test]
    fn color_symbol_other_theme_gray() {
        // Loaded theme is NOT Greybird: placeholder symbols fall to opaque
        // gray (never holes, never cross-theme mixes).
        assert_eq!(
            parse_xpm_color(". c #C0C0FF s active_mid_2", "Default"),
            Some([170, 170, 170, 255])
        );
    }

    #[test]
    fn color_symbol_real_hex_kept() {
        // Symbolic line with a REAL hex keeps it: glyph blacks must stay
        // black or buttons vanish into the bar.
        assert_eq!(
            parse_xpm_color("# c #000000 s active_text_color", "Default"),
            Some([0, 0, 0, 255])
        );
        assert_eq!(
            parse_xpm_color("@ c #949594 s active_shadow_2", "Default"),
            Some([0x94, 0x95, 0x94, 255])
        );
    }

    #[test]
    fn color_unknown_is_gray() {
        assert_eq!(
            parse_xpm_color(". c notacolor", "Default"),
            Some([170, 170, 170, 255])
        );
    }

    #[test]
    fn parse_tiny_xpm() {
        let text = "/* XPM */\nstatic char * t[] = {\n\"2 1 2 1\",\n\"  c None\",\n\". c #FF0000\",\n\". \",\n};\n";
        let raw = parse_xpm(text, "Default").expect("parses");
        assert_eq!((raw.w, raw.h), (2, 1));
        assert_eq!(raw.palette[0], [0, 0, 0, 0]);
        // Stored channel order is BGRA (Shm path consumes byte0 as blue).
        assert_eq!(raw.palette[1], [255, 0, 0, 255]);
        assert_eq!(raw.rows[0], vec![1u8, 0u8]);
    }

    #[test]
    fn theme_const_is_greybird_with_default_fallback() {
        // Written design decision (not a guest read): Greybird v1 for its
        // sane fixed colors; Default fallback when absent (see LOADED_THEME).
        assert_eq!(LOADED_THEME, "Greybird");
        assert_eq!(FALLBACK_THEME, "Default");
    }
}
