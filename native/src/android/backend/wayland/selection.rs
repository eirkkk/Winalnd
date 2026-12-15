#[cfg(feature = "smithay_android")]
use std::io::Write;
#[cfg(feature = "smithay_android")]
use std::os::fd::FromRawFd;
#[cfg(feature = "smithay_android")]
use smithay::input::Seat;
#[cfg(feature = "smithay_android")]
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
#[cfg(feature = "smithay_android")]
use crate::android::backend::wayland::seat::AndroidSeatRuntime;

/// One clipboard transfer handled by the single background worker.
#[cfg(feature = "smithay_android")]
enum ClipboardJob {
    /// Read guest-provided selection bytes from `fd`, publish to Android.
    ReadPipe {
        fd: std::os::unix::io::OwnedFd,
        clipboard: std::sync::Arc<std::sync::Mutex<String>>,
    },
    /// Serve a paste request: write `bytes` into the requester's `fd`.
    WritePipe {
        fd: std::os::unix::io::OwnedFd,
        bytes: Vec<u8>,
    },
    /// Serve an image paste: stream the staged file at `path` into the
    /// requester's `fd`. File was capped at stage time (Kotlin, 25MB) and
    /// re-checked here (64MB sanity); never fully loaded into RAM.
    WriteFile {
        fd: std::os::unix::io::OwnedFd,
        path: String,
    },
    /// Step 1 (uri-list probe): read a text/uri-list offer, parse the first
    /// file:// line, validate it, and log the verdict. No staging, no JNI
    /// yet — later steps add delivery.
    ReadUriList {
        fd: std::os::unix::io::OwnedFd,
    },
}

#[cfg(feature = "smithay_android")]
static CLIPBOARD_WORKER: std::sync::OnceLock<(
    crossbeam_channel::Sender<ClipboardJob>,
    crossbeam_channel::Receiver<ClipboardJob>,
)> = std::sync::OnceLock::new();

/// Max clipboard bytes accepted on the Wayland path (mirrors the X11 cap in
/// x11.rs); prevents OOM from a hostile/huge copy. Read timeout below.
#[cfg(feature = "smithay_android")]
const MAX_CLIPBOARD_BYTES: u64 = 1024 * 1024;
/// Max seconds to wait for a Wayland client to deliver selection bytes.
#[cfg(feature = "smithay_android")]
const CLIPBOARD_READ_TIMEOUT_SECS: u64 = 5;

/// Image extensions accepted from desktop file copies (step 1: validation).
#[cfg(feature = "smithay_android")]
const URI_LIST_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
/// Max single desktop image file (step 1: validation verdict only).
#[cfg(feature = "smithay_android")]
const URI_LIST_MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Guest rootfs candidates under the app files dir (distro-dependent).
#[cfg(feature = "smithay_android")]
const URI_LIST_ROOTFS_CANDIDATES: &[&str] = &["rootfs_ubuntu", "rootfs_kali"];

/// Percent-decode a file:// URI path (%XX only; '+' stays literal in paths).
#[cfg(feature = "smithay_android")]
fn uri_list_percent_decode(s: &str) -> String {
    fn hex_val(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Map a guest absolute path (/root/Desktop/x.png) to the host rootfs path.
/// Only inside the app files dir (blocks /proc, /sdcard, /system escapes);
/// symlinks resolved via canonicalize with a containment re-check.
#[cfg(feature = "smithay_android")]
fn uri_list_resolve_guest(guest: &str) -> Option<std::path::PathBuf> {
    if !guest.starts_with('/') {
        return None;
    }
    let ctx = crate::android::utils::context::get_application_context();
    let rel = guest.trim_start_matches('/');
    if rel.is_empty() {
        return None;
    }
    for distro in URI_LIST_ROOTFS_CANDIDATES {
        let base = ctx.data_dir.join(distro);
        let Ok(base_canon) = base.canonicalize() else {
            continue;
        };
        let Ok(canon) = base.join(rel).canonicalize() else {
            continue;
        };
        if canon.starts_with(&base_canon) {
            return Some(canon);
        }
    }
    None
}

/// MIME for a staged desktop image, derived from its validated extension.
#[cfg(feature = "smithay_android")]
fn uri_list_mime(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    }
}

/// Step-2 staging: copy the accepted file into cacheDir/clipboard_staging
/// (old staged files removed first). Streaming copy, no full RAM load.
/// Returns (staged path, mime) for the JNI handoff (path only, no bytes).
#[cfg(feature = "smithay_android")]
fn uri_list_stage(src: &std::path::Path) -> Option<(String, String)> {
    let ctx = crate::android::utils::context::get_application_context();
    let dir = ctx.cache_dir.join("clipboard_staging");
    if std::fs::create_dir_all(&dir).is_err() {
        log::warn!("[DD_DC] urilist stage: cannot create staging dir");
        return None;
    }
    // Replace semantics: drop previous staged files first.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dst = dir.join(format!("clip-{}.{}", stamp, ext));
    if std::fs::copy(src, &dst).is_err() {
        log::warn!("[DD_DC] urilist stage: copy failed {}", src.display());
        return None;
    }
    let mime = uri_list_mime(&ext).to_string();
    let staged = dst.to_string_lossy().into_owned();
    log::info!("[DD_DC] urilist staged {} -> {}", src.display(), staged);
    Some((staged, mime))
}

/// Step-1 verdict for the first file:// line: parse, resolve, validate, log.
/// Returns the resolved path when it is an in-cap image file, else None.
#[cfg(feature = "smithay_android")]
fn uri_list_verdict(uri_list: &str) -> Option<std::path::PathBuf> {
    let line = uri_list
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("file://"))?;
    let guest = uri_list_percent_decode(line.trim_start_matches("file://"));
    let path = match uri_list_resolve_guest(&guest) {
        Some(p) => p,
        None => {
            log::info!("[DD_DC] urilist verdict REJECT outside-rootfs guest={}", guest);
            return None;
        }
    };
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) => {
            log::info!("[DD_DC] urilist verdict REJECT missing {}: {}", path.display(), e);
            return None;
        }
    };
    if !meta.is_file() {
        log::info!("[DD_DC] urilist verdict REJECT not-a-file {}", path.display());
        return None;
    }
    if meta.len() == 0 {
        log::info!("[DD_DC] urilist verdict REJECT empty {}", path.display());
        return None;
    }
    let ext_ok = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| URI_LIST_IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false);
    if !ext_ok {
        log::info!("[DD_DC] urilist verdict REJECT non-image {}", path.display());
        return None;
    }
    if meta.len() > URI_LIST_MAX_FILE_BYTES {
        log::info!(
            "[DD_DC] urilist verdict REJECT over-cap {} bytes={}",
            path.display(), meta.len()
        );
        return None;
    }
    log::info!(
        "[DD_DC] urilist verdict ACCEPT {} bytes={}",
        path.display(), meta.len()
    );
    Some(path)
}

/// Single shared clipboard worker (bounded queue). Previously every copy
/// spawned a detached thread plus a pipe pair, so rapid copying caused a
/// thread/fd storm. Queue is bounded (16); on overflow the oldest queued
/// thread/fd storm. Queue is bounded (16); on overflow the oldest queued
/// job is dropped in favor of the newest (clipboard is last-write-wins).
#[cfg(feature = "smithay_android")]
fn post_clipboard_job(job: ClipboardJob) {
    let (tx, rx) = CLIPBOARD_WORKER.get_or_init(|| {
        let (tx, rx) = crossbeam_channel::bounded::<ClipboardJob>(16);
        let rx_worker = rx.clone();
        std::thread::spawn(move || {
            for job in rx_worker {
                match job {
                    ClipboardJob::ReadPipe { fd, clipboard } => {
                        use std::io::Read;
                        use std::os::fd::IntoRawFd;
                        // B10: inner blocking reader + 5s timeout + 1MB cap
                        // (mirrors the X11 path): a hung client that never
                        // closes its fd can't stall the worker, and a huge
                        // copy can't OOM it. Non-UTF8 fails closed with a log.
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            // SAFETY: fd ownership transferred here exactly once.
                            let mut file = unsafe {
                                std::fs::File::from_raw_fd(fd.into_raw_fd())
                            };
                            let mut buf = String::new();
                            let text = std::io::Read::by_ref(&mut file)
                                .take(MAX_CLIPBOARD_BYTES)
                                .read_to_string(&mut buf)
                                .ok()
                                .map(|_| buf.trim_end_matches('\0').to_string())
                                .filter(|t| !t.is_empty());
                            let _ = tx.send(text);
                        });
                        let text = match rx.recv_timeout(
                            std::time::Duration::from_secs(CLIPBOARD_READ_TIMEOUT_SECS),
                        ) {
                            Ok(t) => t,
                            Err(_) => {
                                log::warn!("Clipboard: selection read timed out");
                                continue;
                            }
                        };
                        if let Some(text) = text {
                            // B5 echo guard: UpdateClipboard below re-sets the
                            // compositor source, which re-fires new_selection.
                            // Identical text means this cycle is the echo —
                            // stop it here instead of looping Android↔Wayland.
                            let changed = if let Ok(mut guard) = clipboard.lock() {
                                if *guard == text {
                                    false
                                } else {
                                    *guard = text.clone();
                                    true
                                }
                            } else {
                                true
                            };
                            if !changed {
                                log::debug!("Clipboard: identical selection echo suppressed");
                                continue;
                            }
                            log::debug!(
                                "Clipboard: Wayland client set selection len={}",
                                text.len()
                            );
                            // (clipboard_text already updated by the B5 guard.)
                            crate::android::bridge_clipboard::set_clipboard_text(&text);
                            // Re-set clipboard as Compositor source so it survives client exit.
                            let text_for_update = text.clone();
                            crate::android::command_channel::send_command(
                                crate::android::command_channel::JniCommand::UpdateClipboard {
                                    text: text_for_update,
                                },
                            );
                            crate::android::command_channel::send_command(
                                crate::android::command_channel::JniCommand::WaylandClipboardToAndroid {
                                    text,
                                },
                            );
                        }
                    }
                    ClipboardJob::WritePipe { fd, bytes } => {
                        use std::os::fd::IntoRawFd;
                        // SAFETY: fd ownership transferred here exactly once.
                        let mut file = unsafe {
                            std::fs::File::from_raw_fd(fd.into_raw_fd())
                        };
                        let _ = file.write_all(&bytes);
                        // File (and fd) closed on drop.
                    }
                    ClipboardJob::WriteFile { fd, path } => {
                        use std::io::Read;
                        use std::os::fd::IntoRawFd;
                        // SAFETY: fd ownership transferred here exactly once.
                        let mut out = unsafe {
                            std::fs::File::from_raw_fd(fd.into_raw_fd())
                        };
                        let mut src = match std::fs::File::open(&path) {
                            Ok(f) => f,
                            Err(e) => {
                                log::warn!("Clipboard: staged image gone {}: {}", path, e);
                                return;
                            }
                        };
                        // Defense in depth: Kotlin capped at 25MB already.
                        const IMAGE_SEND_CAP: u64 = 64 * 1024 * 1024;
                        match src.metadata() {
                            Ok(m) if m.len() <= IMAGE_SEND_CAP => {}
                            _ => {
                                log::warn!("Clipboard: staged image too large, refusing");
                                return;
                            }
                        }
                        let mut buf = [0u8; 128 * 1024];
                        loop {
                            let n = match src.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => n,
                                Err(e) => {
                                    log::warn!("Clipboard: staged image read failed: {}", e);
                                    break;
                                }
                            };
                            // EPIPE (paster went away) ends the stream quietly.
                            if std::io::Write::write_all(&mut out, &buf[..n]).is_err() {
                                log::debug!("Clipboard: image paste fd closed early (EPIPE?)");
                                break;
                            }
                        }
                    }
                    ClipboardJob::ReadUriList { fd } => {
                        use std::io::Read;
                        use std::os::fd::IntoRawFd;
                        // SAFETY: fd ownership transferred here exactly once.
                        let mut file = unsafe {
                            std::fs::File::from_raw_fd(fd.into_raw_fd())
                        };
                        let mut buf = String::new();
                        let list = std::io::Read::by_ref(&mut file)
                            .take(MAX_CLIPBOARD_BYTES)
                            .read_to_string(&mut buf)
                            .ok()
                            .map(|_| buf)
                            .unwrap_or_default();
                        // Step 1: verdict. Step 2: stage + hand to Android.
                        if let Some(accepted) = uri_list_verdict(&list) {
                            if let Some((staged, mime)) = uri_list_stage(&accepted) {
                                crate::android::command_channel::send_command(
                                    crate::android::command_channel::JniCommand::UriListFileReady {
                                        path: staged,
                                        mime,
                                    },
                                );
                            }
                        }
                    }
                }
            }
        });
        (tx, rx)
    });
    match tx.try_send(job) {
        Ok(()) => {}
        Err(crossbeam_channel::TrySendError::Full(job)) => {
            // Full: drop the oldest queued job, then enqueue (last-write-wins).
            let _ = rx.try_recv();
            if tx.try_send(job).is_err() {
                log::warn!("Clipboard: worker queue full, dropping transfer");
            }
        }
        Err(crossbeam_channel::TrySendError::Disconnected(_)) => {
            log::warn!("Clipboard: worker gone, dropping transfer");
        }
    }
}

#[cfg(feature = "smithay_android")]
impl SelectionHandler for AndroidSeatRuntime {
    type SelectionUserData = String;

    fn new_selection(
        &mut self,
        ty: SelectionTarget,
        source: Option<SelectionSource>,
        _seat: Seat<Self>,
    ) {
        log::info!("[DD_DC] new_selection called: ty={:?}, has_source={}", ty, source.is_some());
        if ty != SelectionTarget::Clipboard && ty != SelectionTarget::Primary {
            return;
        }

        let Some(source) = source else {
            // B6: a cleared selection must propagate — keep the cleared
            // state visible to future pastes and to Android instead of
            // leaving a ghost paste behind.
            log::info!("[DD_DC] new_selection: source is None — clipboard cleared");
            if let Ok(mut guard) = self.clipboard_text.lock() {
                guard.clear();
            }
            crate::android::bridge_clipboard::set_clipboard_text("");
            crate::android::command_channel::send_command(
                crate::android::command_channel::JniCommand::WaylandClipboardToAndroid {
                    text: String::new(),
                },
            );
            return;
        };

        // DIAG (clipboard image probe): what the source offers + what we take.
        let offered = source.mime_types();
        log::info!("[DD_DC] new_selection offered mime_types={:?}", offered);
        let text_mime = "text/plain".to_string();
        let utf8_mime = "text/plain;charset=utf-8".to_string();
        let mime = if offered.contains(&utf8_mime) {
            utf8_mime
        } else if offered.contains(&text_mime) {
            text_mime
        } else {
            log::info!("[DD_DC] new_selection no text mime offered, ignoring");
            return;
        };

        let (read_fd, write_fd) = match nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC) {
            Ok(fds) => fds,
            Err(e) => {
                log::warn!("Clipboard: failed to create pipe: {}", e);
                return;
            }
        };

        // Read from the new source directly, not from the current clipboard.
        // new_selection is called BEFORE set_clipboard_selection updates the
        // seat state, so the current clipboard still points to the OLD source.
        // Using source.send() avoids the false Err(ServerSideSelection/NoSelection)
        // that request_data_device_client_selection would return when it reads
        // the not-yet-updated seat clipboard.
        source.send(mime, write_fd);

        post_clipboard_job(ClipboardJob::ReadPipe {
            fd: read_fd,
            clipboard: self.clipboard_text.clone(),
        });

        // Step 1 (uri-list probe, text path above untouched): desktop file
        // copies offer text/uri-list alongside text/plain. Receive it too,
        // parse the first file:// line, and log the validation verdict.
        if offered.iter().any(|m| m == "text/uri-list") {
            match nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC) {
                Ok((r, w)) => {
                    log::info!("[DD_DC] new_selection receiving text/uri-list for verdict");
                    source.send("text/uri-list".to_string(), w);
                    post_clipboard_job(ClipboardJob::ReadUriList { fd: r });
                }
                Err(e) => {
                    log::warn!("Clipboard: uri-list pipe failed: {}", e);
                }
            }
        }
    }

    fn send_selection(
        &mut self,
        ty: SelectionTarget,
        mime_type: String,
        fd: std::os::unix::io::OwnedFd,
        _seat: Seat<Self>,
        user_data: &Self::SelectionUserData,
    ) {
        log::info!("[DD_DC] send_selection called: ty={:?}, mime_type={}, user_data_len={}", ty, mime_type, user_data.len());

        if ty != SelectionTarget::Clipboard && ty != SelectionTarget::Primary {
            return;
        }

        if mime_type.starts_with("image/") {
            // Staged-file payload: user_data is the absolute cache path
            // offered single-mime by UpdateClipboardImage (echo-safe: no
            // text fallback, so new_selection can't read it back as text).
            log::info!("[DD_DC] send_selection image mime={}", mime_type);
            post_clipboard_job(ClipboardJob::WriteFile {
                fd,
                path: user_data.clone(),
            });
        } else if mime_type.starts_with("text/plain") || mime_type == "UTF8_STRING" || mime_type == "STRING" || mime_type == "TEXT" {
            post_clipboard_job(ClipboardJob::WritePipe {
                fd,
                bytes: user_data.clone().into_bytes(),
            });
        } else {
            // B11: explicit close with a log instead of an implicit silent
            // drop — the paste requester sees EOF, and we see why.
            log::warn!("[DD_DC] send_selection unsupported mime={} — closing fd", mime_type);
            drop(fd);
        }
    }
}
