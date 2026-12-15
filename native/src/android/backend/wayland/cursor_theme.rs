//! Server-side cursor theme via `wayland_cursor` (internal loopback client).
//!
//! Loads the system XCursor theme (guest rootfs icons dir) through a
//! loopback Wayland client connected to our own display, then serves raw
//! RGBA pixels + true per-cursor hotspots into the existing CPU
//! `RenderItem::Shm` cursor pipeline. No `xcursor` dependency: parsing is
//! done by `wayland_cursor` itself; pixel extraction reads the theme's SHM
//! buffers back server-side (same process) via the loopback client's
//! protocol ids. Procedural bitmaps remain the fallback when no theme
//! resolves.
//!
//! ANR SAFETY (hard lesson): `bind()` must NEVER block on client
//! roundtrips — the server only dispatches after `bind()` returns, so a
//! roundtrip inside `bind()` deadlocks startup into a foreground-service
//! ANR. Threading contract, by construction:
//! - `bind()` (worker): socketpair + `insert_client` (synchronous, safe
//!   pre-pump) + spawn. Returns immediately.
//! - loader thread: `Connection`, registry roundtrips, theme parse, frame
//!   descriptors. Touches NO display types (only the passed UnixStream).
//! - compositor thread: owns the server `Client` (stored at bind) and its
//!   own `DisplayHandle`; performs pixel reads + cache. NOTHING
//!   display-related crosses a thread boundary except the theme object
//!   itself (`Send+Sync` per docs) and plain data.
//! A panic in the loader is caught and logged — silence is impossible:
//! every phase logs, and the thread always reports back (even `None`).

use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use smithay::reexports::wayland_server::{
    Client, DisplayHandle,
};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use smithay::wayland::shm::with_buffer_contents;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    protocol::{wl_registry, wl_shm},
};
use wayland_cursor::CursorTheme;

/// Decoded theme cursor frame ready for the CPU renderer.
#[derive(Debug)]
pub(crate) struct ThemeCursor {
    pub pixels: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub hx: i32,
    pub hy: i32,
}

/// One theme frame descriptor: everything the compositor thread needs
/// for the pixel read, WITHOUT touching client proxies (those die with
/// the loader thread — only plain data crosses back).
#[derive(Debug, Clone)]
pub(crate) struct FrameDesc {
    pub name: String,
    pub idx: usize,
    pub w: i32,
    pub h: i32,
    pub hx: i32,
    pub hy: i32,
    pub numeric_id: u32,
}

/// Loader result shipped back to the compositor thread.
#[derive(Debug)]
pub(crate) struct ThemeReady {
    pub theme: CursorTheme,
    pub theme_name: String,
    pub frames: Vec<FrameDesc>,
}

/// Cursor names decoded eagerly at init (working set of server glyphs).
const KNOWN_CURSORS: &[&str] = &[
    "default",
    "left_ptr",
    "text",
    "vertical-text",
    "move",
    "ew-resize",
    "e-resize",
    "w-resize",
    "col-resize",
    "ns-resize",
    "n-resize",
    "s-resize",
    "row-resize",
    "nesw-resize",
    "ne-resize",
    "sw-resize",
    "nwse-resize",
    "nw-resize",
    "se-resize",
    "grab",
    "grabbing",
    "wait",
    "progress",
    "crosshair",
    "cell",
    "hand2",
];

/// Theme dir candidates, in preference order.
const THEME_CANDIDATES: &[&str] = &["Adwaita", "default", "Humanity", "elementary-xfce"];

/// Marker `ClientData` for the internal theme client, so it is never
/// confused with a real guest client in any accounting.
#[derive(Debug, Default)]
pub(crate) struct LoopbackMarker;

impl ClientData for LoopbackMarker {
    fn initialized(&self, _client_id: ClientId) {
        log::info!("CursorTheme: loopback client initialized");
    }

    fn disconnected(&self, _client_id: ClientId, reason: DisconnectReason) {
        log::warn!("CursorTheme: loopback client disconnected: {:?}", reason);
    }
}

/// Minimal `wl_registry` listener: records the `wl_shm` global only.
#[derive(Default)]
struct RegistryState {
    shm: Option<(u32, u32)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for RegistryState {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "wl_shm" {
                state.shm = Some((name, version));
            }
        }
    }
}

delegate_noop!(RegistryState: ignore wl_shm::WlShm);

/// SELinux-lenient existence check (mirrors the XKB probing posture:
/// `untrusted_app` stat() can fail with PermissionDenied on valid paths).
fn path_usable(p: &Path) -> bool {
    match p.try_exists() {
        Ok(v) => v,
        Err(e) => {
            log::warn!(
                "CursorTheme: permission check blocked for '{}' ({}); assuming usable",
                p.display(),
                e
            );
            true
        }
    }
}

/// Resolve `(icons_dir, theme_name)` under `<files>/rootfs_*` counterparts.
/// Deterministic: roots sorted, theme candidates in preference order. A
/// theme dir qualifies when it exists and ships either `cursors/` or an
/// `index.theme` (inheritance resolved by the theme loader itself).
pub(crate) fn resolve_icons_dir(files_dir: &Path) -> Option<(PathBuf, String)> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(files_dir) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.file_name()
                .map(|n| n.to_string_lossy().starts_with("rootfs_"))
                .unwrap_or(false)
            {
                roots.push(p.join("usr/share/icons"));
            }
        }
    }
    for icons in &roots {
        for theme in THEME_CANDIDATES {
            let dir = icons.join(theme);
            if !path_usable(&dir) || !dir.is_dir() {
                continue;
            }
            if path_usable(&dir.join("cursors")) || path_usable(&dir.join("index.theme")) {
                return Some((icons.clone(), theme.to_string()));
            }
        }
    }
    None
}

/// Spawn the loader thread; returns its result channel immediately (never
/// blocks). The thread connects, roundtrips (the worker pumps
/// concurrently), parses the theme and ships back data only. Any panic
/// is caught and reported as `None` — procedural fallback stays.
pub(crate) fn spawn_theme_loader(
    client_stream: UnixStream,
    icons_dir: PathBuf,
    theme_name: String,
) -> crossbeam_channel::Receiver<Option<ThemeReady>> {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let res = std::thread::Builder::new()
        .name("cursor-theme".into())
        .spawn(move || {
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                load_and_describe(client_stream, &icons_dir, &theme_name)
            }));
            match out {
                Ok(mgr) => {
                    let _ = tx.send(mgr);
                }
                Err(_) => {
                    log::warn!("CursorTheme: loader thread panicked; procedural fallback stays");
                    let _ = tx.send(None);
                }
            }
        });
    if let Err(e) = res {
        log::warn!(
            "CursorTheme: loader thread spawn failed ({e}); procedural fallback stays"
        );
    }
    rx
}

/// Full load pipeline (runs on the loader thread). Registry roundtrips
/// are safe here: the worker thread pumps the server concurrently.
/// Returns the parsed theme plus per-frame descriptors (plain data);
/// pixel reads happen later on the compositor thread.
fn load_and_describe(
    client_stream: UnixStream,
    icons_dir: &Path,
    theme_name: &str,
) -> Option<ThemeReady> {
    log::info!(
        "CursorTheme: loader started icons={} theme={}",
        icons_dir.display(),
        theme_name
    );
    let conn = Connection::from_socket(client_stream).ok()?;
    log::info!("CursorTheme: loopback connected, binding wl_shm");
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let registry = conn.display().get_registry(&qh, ());
    let mut reg = RegistryState::default();
    queue.roundtrip(&mut reg).ok()?;
    let (shm_name, shm_version) = reg.shm?;
    let shm: wl_shm::WlShm =
        registry.bind::<wl_shm::WlShm, _, _>(shm_name, shm_version.min(1), &qh, ());
    queue.roundtrip(&mut reg).ok()?;
    log::info!("CursorTheme: wl_shm bound, loading theme");

    let theme = CursorTheme::load_or(&conn, shm, theme_name, 32).ok()?;
    log::info!("CursorTheme: theme parsed, describing frames");
    let mut frames: Vec<FrameDesc> = Vec::new();
    // NOTE: take &mut theme ONCE for the whole loop (get_cursor needs it);
    // per-cursor borrows end before the next iteration.
    let mut theme_mut = theme;
    for name in KNOWN_CURSORS {
        let descs: Vec<FrameDesc> = {
            let cursor = match theme_mut.get_cursor(name) {
                Some(c) => c,
                None => continue,
            };
            let count = cursor.image_count();
            if count == 0 {
                continue;
            }
            (0..count)
                .filter_map(|idx| {
                    let img = &cursor[idx];
                    let (w, h) = img.dimensions();
                    let (hx, hy) = img.hotspot();
                    if w == 0 || h == 0 {
                        return None;
                    }
                    Some(FrameDesc {
                        name: name.to_string(),
                        idx,
                        w: w as i32,
                        h: h as i32,
                        hx: hx as i32,
                        hy: hy as i32,
                        numeric_id: img.id().protocol_id(),
                    })
                })
                .collect()
        };
        frames.extend(descs);
    }
    log::info!(
        "CursorTheme: '{}' described {} frames, shipping to compositor",
        theme_name,
        frames.len()
    );
    Some(ThemeReady {
        theme: theme_mut,
        theme_name: theme_name.to_string(),
        frames,
    })
}

/// Loaded theme on the compositor thread: parsed cursors + decoded pixel
/// cache. Reads use the seat-owned server `Client` + `DisplayHandle`
/// (same thread — never crossed one). `pixels_for` is a pure cache
/// lookup and never blocks.
pub(crate) struct CursorThemeManager {
    theme: CursorTheme,
    theme_name: String,
    cache: HashMap<(String, usize), ThemeCursor>,
    client: Client,
    display: DisplayHandle,
}

impl std::fmt::Debug for CursorThemeManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CursorThemeManager")
            .field("theme", &self.theme_name)
            .field("cached_frames", &self.cache.len())
            .finish_non_exhaustive()
    }
}

impl CursorThemeManager {
    /// Assemble from loader delivery + seat-owned handles, then eagerly
    /// decode every described frame (reads are same-thread and cheap).
    /// Emits the readiness probe log (or a fallback warning).
    pub(crate) fn assemble(
        ready: ThemeReady,
        client: Client,
        display: DisplayHandle,
    ) -> Option<Self> {
        let mut mgr = Self {
            theme: ready.theme,
            theme_name: ready.theme_name,
            cache: HashMap::new(),
            client,
            display,
        };
        let mut hits = 0usize;
        for desc in &ready.frames {
            if mgr.cache.contains_key(&(desc.name.clone(), desc.idx)) {
                continue;
            }
            if let Some(pixels) =
                read_theme_pixels(&mgr.client, &mgr.display, desc.numeric_id, desc.w, desc.h)
            {
                log::debug!(
                    "CursorTheme: '{}[{}]' {}x{} hotspot=({},{})",
                    desc.name,
                    desc.idx,
                    desc.w,
                    desc.h,
                    desc.hx,
                    desc.hy
                );
                mgr.cache.insert(
                    (desc.name.clone(), desc.idx),
                    ThemeCursor {
                        pixels,
                        w: desc.w,
                        h: desc.h,
                        hx: desc.hx,
                        hy: desc.hy,
                    },
                );
                hits += 1;
            }
        }
        let probe = mgr
            .cache
            .get(&("left_ptr".to_string(), 0))
            .or_else(|| mgr.cache.get(&("default".to_string(), 0)));
        match probe {
            Some(t) => log::info!(
                "CursorTheme: '{}' ready, {}/{} frames decoded; probe left_ptr {}x{} hotspot=({},{}) nonzero={}",
                mgr.theme_name,
                hits,
                ready.frames.len(),
                t.w,
                t.h,
                t.hx,
                t.hy,
                t.pixels.iter().any(|&b| b != 0)
            ),
            None => log::warn!(
                "CursorTheme: '{}' delivered but left_ptr/default undecodable; procedural fallback stays",
                mgr.theme_name
            ),
        }
        Some(mgr)
    }

    /// Theme pixels for a cursor name at `now_ms` (animation-aware).
    /// Pure cache lookup — never blocks, never touches the wire.
    /// Returns `None` when the theme lacks the cursor/frame — the caller
    /// falls back to procedural bitmaps.
    pub(crate) fn pixels_for(&mut self, name: &str, now_ms: u32) -> Option<&ThemeCursor> {
        let frame_idx = {
            let cursor = self.theme.get_cursor(name)?;
            let count = cursor.image_count().max(1);
            (cursor.frame_and_duration(now_ms).frame_index as usize) % count
        };
        self.cache.get(&(name.to_string(), frame_idx))
    }
}

/// Read a theme SHM buffer back server-side (same thread/process) via a
/// protocol id. Strict guards mirror the CPU blit discipline: Argb8888
/// only, expected dimensions, stride/offset/length checked, row-by-row
/// copy (stride may exceed `w*4`).
fn read_theme_pixels(
    client: &Client,
    display: &DisplayHandle,
    numeric_id: u32,
    w: i32,
    h: i32,
) -> Option<Vec<u8>> {
    let sbuf: WlBuffer = client
        .object_from_protocol_id(display, numeric_id)
        .ok()?;
    let mut out: Option<Vec<u8>> = None;
    let _ = with_buffer_contents(&sbuf, |ptr, len, info| {
        if !matches!(info.format, Format::Argb8888) {
            return;
        }
        if info.width != w || info.height != h {
            return;
        }
        let (bw, bh) = (info.width as usize, info.height as usize);
        if bw == 0 || bh == 0 {
            return;
        }
        let stride = info.stride as usize;
        let offset = info.offset as usize;
        let row_bytes = match bw.checked_mul(4) {
            Some(v) => v,
            None => return,
        };
        if row_bytes > stride {
            return;
        }
        let rows = match bh.checked_sub(1) {
            Some(r) => r,
            None => return,
        };
        let need = match offset
            .checked_add(rows.checked_mul(stride).unwrap_or(usize::MAX))
            .and_then(|v| v.checked_add(row_bytes))
        {
            Some(v) => v,
            None => return,
        };
        if need > len {
            return;
        }
        // SAFETY: `ptr`/`len` describe the compositor SHM mapping and
        // every derived range was bounds-checked above.
        let src = unsafe { std::slice::from_raw_parts(ptr as *const u8, len) };
        let mut v = Vec::with_capacity(bw * bh * 4);
        for y in 0..bh {
            let s = offset + y * stride;
            v.extend_from_slice(&src[s..s + row_bytes]);
        }
        out = Some(v);
    });
    out
}
