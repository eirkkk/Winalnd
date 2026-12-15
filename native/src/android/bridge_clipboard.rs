use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use jni::JNIEnv;
use jni::objects::{JClass, JString};

static CLIPBOARD: OnceLock<Mutex<(String, u64)>> = OnceLock::new();

/// Staged desktop file for Android (path, mime, generation). Bytes never
/// cross JNI: Kotlin reads the path via FileProvider when the gen changes.
static CLIPBOARD_FILE: OnceLock<Mutex<(String, String, u64)>> = OnceLock::new();

fn get_clipboard_file() -> &'static Mutex<(String, String, u64)> {
    CLIPBOARD_FILE.get_or_init(|| Mutex::new((String::new(), String::new(), 0)))
}

/// Publish a staged file (called on the compositor thread). Bumps the
/// generation so Kotlin polling picks it up exactly once per stage.
pub fn set_clipboard_file(path: &str, mime: &str) {
    let mut guard = get_clipboard_file()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.0 = path.to_string();
    guard.1 = mime.to_string();
    guard.2 = guard.2.wrapping_add(1);
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_NativeBridge_getClipboardFileGen(
    _env: JNIEnv,
    _class: JClass,
) -> jni::sys::jlong {
    get_clipboard_file()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .2 as i64
}

/// Returns "mime\\npath" for the latest staged file, or null. Path only.
#[no_mangle]
pub extern "system" fn Java_com_winland_server_NativeBridge_pollClipboardFile<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jstring {
    let guard = get_clipboard_file()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.0.is_empty() {
        return std::ptr::null_mut();
    }
    match env.new_string(format!("{}\n{}", guard.1, guard.0)) {
        Ok(s) => s.into_raw(),
        Err(e) => {
            log::error!("Bridge: pollClipboardFile new_string failed: {}", e);
            std::ptr::null_mut()
        }
    }
}

/// IME visibility flag, set from seat.rs background thread,
/// polled from Kotlin main thread.
static IME_VISIBLE: AtomicBool = AtomicBool::new(false);

pub fn set_ime_visible(show: bool) {
    IME_VISIBLE.store(show, Ordering::Relaxed);
}

pub fn is_ime_visible() -> bool {
    IME_VISIBLE.load(Ordering::Relaxed)
}

fn get_clipboard() -> &'static Mutex<(String, u64)> {
    CLIPBOARD.get_or_init(|| Mutex::new((String::new(), 0)))
}

/// Lock the clipboard state without panicking across JNI: a poisoned mutex
/// must degrade to empty/default, never abort the process.
fn lock_clipboard() -> std::sync::MutexGuard<'static, (String, u64)> {
    get_clipboard().lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_clipboard_text(text: &str) {
    let mut guard = lock_clipboard();
    guard.0 = text.to_string();
    guard.1 = guard.1.wrapping_add(1);
}

pub fn get_clipboard_with_generation() -> (String, u64) {
    lock_clipboard().clone()
}

/// Max chars returned to Kotlin per poll: new_string fails (or OOMs) on
/// huge clipboards, and a panic across `extern "system"` is UB.
const MAX_POLL_CHARS: usize = 256 * 1024;

#[no_mangle]
pub extern "system" fn Java_com_winland_server_NativeBridge_pollWaylandClipboard<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jstring {
    let text = lock_clipboard().0.clone();
    let truncated: &str = match text.char_indices().nth(MAX_POLL_CHARS) {
        Some((idx, _)) => &text[..idx],
        None => &text,
    };
    match env.new_string(truncated) {
        Ok(s) => s.into_raw(),
        Err(e) => {
            log::error!("Bridge: pollWaylandClipboard new_string failed: {}", e);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_NativeBridge_getWaylandClipboardGen(
    _env: JNIEnv,
    _class: JClass,
) -> jni::sys::jlong {
    lock_clipboard().1 as i64
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_NativeBridge_pollImeVisible(
    _env: JNIEnv,
    _class: JClass,
) -> jni::sys::jboolean {
    jni::sys::jboolean::from(is_ime_visible())
}

#[no_mangle]
/// # Safety
///
/// Called from the JVM when the Android clipboard changes (Wayland→Android feedback or
/// explicit Android→Wayland push). Routes text into the Smithay data-device selection
/// so Wayland clients can paste from it.
pub unsafe extern "system" fn Java_com_winland_server_NativeBridge_updateClipboard(
    mut env: JNIEnv,
    _class: JClass,
    text: JString,
) {
    let input: String = match env.get_string(&text) {
        Ok(s) => s.into(),
        Err(e) => {
            log::error!("Bridge: updateClipboard bad JString: {}", e);
            return;
        }
    };
    log::info!("Bridge: updateClipboard Android->Wayland len={}", input.len());
    #[cfg(feature = "smithay_android")]
    crate::android::command_channel::send_command(crate::android::command_channel::JniCommand::UpdateClipboard { text: input });
}

#[no_mangle]
/// # Safety
///
/// Called from the JVM when the Android clipboard gains an image
/// (content:// already staged to cacheDir/clipboard by Kotlin).
/// Routes (mime, path, size) into the Smithay data-device selection so
/// Wayland clients can paste image bytes. No pixel data crosses JNI.
pub unsafe extern "system" fn Java_com_winland_server_NativeBridge_sendClipboardImageToWayland(
    mut env: JNIEnv,
    _class: JClass,
    mime: JString,
    path: JString,
    size: jni::sys::jlong,
) {
    let mime: String = match env.get_string(&mime) {
        Ok(s) => s.into(),
        Err(e) => {
            log::error!("Bridge: sendClipboardImageToWayland bad mime: {}", e);
            return;
        }
    };
    let path: String = match env.get_string(&path) {
        Ok(s) => s.into(),
        Err(e) => {
            log::error!("Bridge: sendClipboardImageToWayland bad path: {}", e);
            return;
        }
    };
    log::info!(
        "Bridge: sendClipboardImageToWayland mime={} size={} path={}",
        mime, size, path
    );
    #[cfg(feature = "smithay_android")]
    crate::android::command_channel::send_command(
        crate::android::command_channel::JniCommand::UpdateClipboardImage {
            mime,
            path,
            size: size.max(0) as u64,
        },
    );
}

#[no_mangle]
/// # Safety
///
/// Called from the JVM when the Android clipboard changes.
/// Injects text as a server-side Wayland `wl_data_device` selection so clients can paste.
pub unsafe extern "system" fn Java_com_winland_server_NativeBridge_sendClipboardTextToWayland(
    mut env: JNIEnv,
    _class: JClass,
    text: JString,
) {
    let input: String = match env.get_string(&text) {
        Ok(s) => s.into(),
        Err(e) => {
            log::error!("Bridge: sendClipboardTextToWayland bad JString: {}", e);
            return;
        }
    };
    log::info!("Bridge: sendClipboardTextToWayland len={}", input.len());
    #[cfg(feature = "smithay_android")]
    crate::android::command_channel::send_command(crate::android::command_channel::JniCommand::UpdateClipboard { text: input });
}
