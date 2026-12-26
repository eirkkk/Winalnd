use std::{
    collections::{HashSet, VecDeque},
    sync::{Mutex, OnceLock},
};

use crate::android::anland::AnlandKeySink;
use crate::core::android_input::android_keycode_to_scancode;
use crate::core::runtime::LinuxRuntime;
use jni::{
    objects::{JObject, JString},
    sys::{jboolean, jint, jlong, JNI_FALSE, JNI_TRUE},
    JNIEnv,
};
use winit::{event::ElementState, event_loop::EventLoopProxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppUserEvent {
    AccessibilityInputReady,
    WinlandControlsOpened,
    /// Virtual keyboard edges share event ordering with the controls-release
    /// barrier; unrelated frame/traffic wakes cannot drain them early.
    DesktopKey {
        scancode: u32,
        down: bool,
    },
    WaylandTraffic,
    /// An Android clipboard observation was queued. The worker never touches
    /// the render thread; this event only wakes the event loop so the queued
    /// update is applied and flushed before later input.
    AndroidClipboardChanged,
    /// Android's next display frame began. API 33+ supplies the preferred
    /// frame-timeline deadline, expected presentation time and vsync id; older
    /// devices leave those fields at zero/-1 and retain callback-only pacing.
    ChoreographerFrame {
        frame_time_ns: i64,
        deadline_ns: i64,
        expected_present_ns: i64,
        vsync_id: i64,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct AccessibilityKeyEvent {
    pub scancode: u32,
    pub state: ElementState,
    pub event_time_ms: u64,
}

#[derive(Default)]
struct AccessibilityBridgeState {
    proxy: Option<EventLoopProxy<AppUserEvent>>,
    runtime_active: bool,
    /// The service filters hardware keys system-wide. In split screen or a
    /// freeform window Winland stays resumed while another app has focus, so
    /// keys are only taken while Winland's own window is focused.
    window_unfocused: bool,
    /// Android key codes whose press went to the guest. Their release is
    /// still forwarded after focus moves, so no guest key is left held down.
    held_keys: HashSet<jint>,
    virtual_keys: HashSet<u32>,
    /// GPU (Anland) sessions take keys straight from the service's binder
    /// thread; KWin is fed by the session, not by Smithay's keyboard.
    anland_keys: Option<AnlandKeySink>,
    service_connected: bool,
    pending_events: VecDeque<AccessibilityKeyEvent>,
}

static ACCESSIBILITY_BRIDGE: OnceLock<Mutex<AccessibilityBridgeState>> = OnceLock::new();

const ACTION_DOWN: jint = 0;
const ACTION_UP: jint = 1;

const KEYCODE_VOLUME_UP: jint = 24;
const KEYCODE_VOLUME_DOWN: jint = 25;
const KEYCODE_POWER: jint = 26;
const KEYCODE_BACK: jint = 4;
const EVDEV_KEY_ESC: u32 = 1;

fn bridge() -> &'static Mutex<AccessibilityBridgeState> {
    ACCESSIBILITY_BRIDGE.get_or_init(|| Mutex::new(AccessibilityBridgeState::default()))
}

pub fn register_event_loop_proxy(proxy: EventLoopProxy<AppUserEvent>) {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.proxy = Some(proxy);
}

pub fn event_loop_proxy() -> Option<EventLoopProxy<AppUserEvent>> {
    let bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.proxy.clone()
}

pub fn set_runtime_active(active: bool) {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.runtime_active = active;
    if !active {
        bridge.pending_events.clear();
        bridge.held_keys.clear();
        bridge.virtual_keys.clear();
        bridge.anland_keys = None;
    }
}

/// Route service keys to an Anland session. Cleared whenever the runtime
/// goes inactive; each Anland resume registers the session again.
pub fn set_anland_key_sink(sink: AnlandKeySink) {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.anland_keys = Some(sink);
}

/// Follow the Winland window's input focus (winit `WindowEvent::Focused`).
pub fn set_window_focused(focused: bool) {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.window_unfocused = !focused;
    drop(bridge);
    if !focused {
        release_virtual_keys();
    }
}

/// Send edges as ordered events, rather than a queue drained by any wake.
fn queue_virtual_key(bridge: &mut AccessibilityBridgeState, scancode: u32, down: bool) {
    if let Some(proxy) = bridge.proxy.as_ref() {
        let _ = proxy.send_event(AppUserEvent::DesktopKey { scancode, down });
    }
}

pub fn release_virtual_keys() {
    let mut bridge = bridge().lock().expect("virtual keyboard bridge");
    let keys: Vec<_> = bridge.virtual_keys.drain().collect();
    for code in keys {
        queue_virtual_key(&mut bridge, code, false);
    }
}

/// Winland bar: an IME commit typed while a one-shot modifier is armed must
/// reach the guest as real key edges (Ctrl+C, Ctrl+L, ...). The normal IME
/// path uses TEXT_INPUT, which carries no modifier state in Anland mode.
#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandSessionControls_nativeModifierText(
    mut env: JNIEnv,
    _class: JObject,
    text: JString,
    mods: jint,
) -> jboolean {
    let Ok(text) = env.get_string(&text) else {
        return JNI_FALSE;
    };
    let text = text.to_string_lossy().to_string();
    let events = crate::core::android_input::committed_ascii_to_key_events(&text);
    if events.is_empty() || !(mods & 0x7 != 0) {
        return JNI_FALSE;
    }
    let ctrl = mods & 1 != 0;
    let alt = mods & 2 != 0;
    let shift = mods & 4 != 0;
    let mut bridge = bridge().lock().expect("virtual keyboard bridge");
    // The bar button already pressed its modifier through nativeDirectKey and
    // tracks it in virtual_keys. Do not send a duplicate down for that key;
    // only press modifiers that are not already held, then release exactly
    // those after the committed text so the whole commit is one-shot.
    let mut pressed_here: Vec<u32> = Vec::new();
    for (enabled, code) in [(ctrl, 29), (alt, 56), (shift, 42)] {
        if enabled && !bridge.virtual_keys.contains(&code) {
            queue_virtual_key(&mut bridge, code, true);
            pressed_here.push(code);
        }
    }
    for (scancode, shift_required) in events {
        let extra_shift = shift_required && !shift;
        if extra_shift {
            queue_virtual_key(&mut bridge, 42, true);
        }
        queue_virtual_key(&mut bridge, scancode, true);
        queue_virtual_key(&mut bridge, scancode, false);
        if extra_shift {
            queue_virtual_key(&mut bridge, 42, false);
        }
    }
    for code in pressed_here.into_iter().rev() {
        queue_virtual_key(&mut bridge, code, false);
    }
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandSessionControls_nativeDesktopKey(
    _env: JNIEnv,
    _class: JObject,
    code: jint,
    down: jboolean,
) {
    if !(1..=127).contains(&code) {
        return;
    }
    let mut bridge = bridge().lock().expect("virtual keyboard bridge");
    let code = code as u32;
    let down = down != 0;
    if down {
        if !bridge.runtime_active
            || bridge.proxy.is_none()
            || bridge.window_unfocused
            || !crate::android::utils::compose_overlay::utility_keyboard_active()
            || crate::android::utils::compose_overlay::is_up()
            || !bridge.virtual_keys.insert(code)
        {
            return;
        }
    } else if !bridge.virtual_keys.remove(&code) {
        return;
    }
    queue_virtual_key(&mut bridge, code, down);
}

/// Winland's own on-screen bar: send an evdev edge without requiring the
/// Winland accessibility service or its floating utility keyboard. The guest
/// receives it through the same ordered `DesktopKey` path, so Anland and the
/// Smithay fallback both see it.
#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandSessionControls_nativeDirectKey(
    _env: JNIEnv,
    _class: JObject,
    code: jint,
    down: jboolean,
) {
    if !(1..=127).contains(&code) {
        return;
    }
    let mut bridge = bridge().lock().expect("virtual keyboard bridge");
    let code = code as u32;
    let down = down != 0;
    // Track bar modifiers so nativeModifierText does not press a second copy
    // and so focus loss can release a modifier the user armed. Other direct
    // keys (volume, extra bar keys) are momentary and stay untracked.
    if matches!(code, 29 | 56 | 42) {
        if down {
            if !bridge.virtual_keys.insert(code) {
                return;
            }
        } else if !bridge.virtual_keys.remove(&code) {
            return;
        }
    }
    log::info!("winland.bar-key code={code} down={down} proxy={}", bridge.proxy.is_some());
    if bridge.proxy.is_some() {
        queue_virtual_key(&mut bridge, code, down);
    } else if let Some(sink) = bridge.anland_keys.as_ref() {
        sink.send_key(code, down);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandSessionControls_nativePowerAction(
    _env: JNIEnv,
    _class: JObject,
    action: jint,
) {
    // Fixed actions only; no caller-provided command is ever executed.
    let method = match action {
        0 => "org.kde.screensaver /ScreenSaver Lock",
        1 => "org.kde.Shutdown /Shutdown logout",
        2 => "org.kde.Shutdown /Shutdown logoutAndReboot",
        3 => "org.kde.Shutdown /Shutdown logoutAndShutdown",
        _ => return,
    };
    let command = format!(
        "addr=$(tr '\\0' '\\n' < /proc/$(pgrep -o -x ksmserver)/environ 2>/dev/null | sed -n 's/^DBUS_SESSION_BUS_ADDRESS=//p'); \
         test -n \"$addr\" || exit 1; \
         exec setpriv --reuid=1000 --regid=1000 --clear-groups env HOME=/home/desktop \
         XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=\"$addr\" LANG=C.UTF-8 \
         qdbus6 {method}"
    );
    std::thread::spawn(move || {
        let output = crate::android::runtime::proot::PRootRuntime::active().execute(
            crate::core::runtime::ProcessSpec::new(command),
            None,
            None,
        );
        if !output.status.success() {
            log::warn!(
                "power action {action} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
    });
}

/// Release service-owned keys before Compose takes keyboard focus.
pub fn release_service_keys() {
    let mut bridge = bridge().lock().expect("accessibility bridge");
    let held: Vec<_> = bridge.held_keys.drain().collect();
    for key in held {
        if let Some(scancode) = android_keycode_to_scancode(key.max(0) as u32) {
            if let Some(sink) = bridge.anland_keys.as_ref() {
                sink.send_key(scancode, false);
            } else {
                bridge.pending_events.push_back(AccessibilityKeyEvent {
                    scancode,
                    state: ElementState::Released,
                    event_time_ms: 0,
                });
            }
        }
    }
}

/// Tap an evdev key `count` times for the guest IME: the IBus engine asks for
/// BackSpace/Return presses that X11 clients only accept as real keys.
/// False while no desktop session takes keys.
pub fn tap_ime_key(scancode: u32, count: usize) -> bool {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    if !bridge.runtime_active {
        return false;
    }
    if let Some(sink) = bridge.anland_keys.clone() {
        drop(bridge);
        for _ in 0..count {
            sink.send_key(scancode, true);
            sink.send_key(scancode, false);
        }
        return true;
    }
    for _ in 0..count {
        for state in [ElementState::Pressed, ElementState::Released] {
            bridge.pending_events.push_back(AccessibilityKeyEvent {
                scancode,
                state,
                event_time_ms: 0,
            });
        }
    }
    let proxy = bridge.proxy.clone();
    drop(bridge);
    if let Some(proxy) = proxy {
        if let Err(err) = proxy.send_event(AppUserEvent::AccessibilityInputReady) {
            log::warn!("Failed to wake event loop for IME keys: {err}");
        }
    }
    true
}

pub fn drain_pending_events() -> Vec<AccessibilityKeyEvent> {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.pending_events.drain(..).collect()
}

fn set_service_connected(connected: bool) {
    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    bridge.service_connected = connected;
    log::info!("Accessibility keyboard service connected={connected}");
}

fn should_ignore_keycode(key_code: jint) -> bool {
    matches!(
        key_code,
        KEYCODE_VOLUME_UP | KEYCODE_VOLUME_DOWN | KEYCODE_POWER
    )
}

fn enqueue_key_event(action: jint, key_code: jint, scan_code: jint, event_time_ms: jlong) -> bool {
    if should_ignore_keycode(key_code) || crate::android::utils::compose_overlay::input_is_blocked()
    {
        return false;
    }

    let state = match action {
        ACTION_DOWN => ElementState::Pressed,
        ACTION_UP => ElementState::Released,
        _ => return false,
    };

    // Android's AccessibilityService legitimately reports scanCode == 0 for virtual and
    // Bluetooth keyboards. Do not inject evdev code 0 (it is not a real key); use Android's
    // stable key-code table as a fallback so those keyboards still reach the Wayland seat.
    let scancode = if key_code == KEYCODE_BACK && scan_code > 0 {
        // A hardware Back key sits where Esc belongs (the OnePlus Pad 3
        // Keyboard's Esc sends KEY_BACK), as in keymap::key_event_to_scancode.
        // Forwarded raw it reached the guest as a browser Back key, so games
        // never saw Esc and Chrome's hold-Esc fullscreen exit never fired.
        EVDEV_KEY_ESC
    } else if scan_code > 0 {
        scan_code as u32
    } else {
        match android_keycode_to_scancode(key_code.max(0) as u32) {
            Some(scancode) => {
                log::debug!(
                    "Accessibility keycode {key_code} had no scan code; using evdev {scancode}"
                );
                scancode
            }
            None => {
                log::debug!("Dropping accessibility keycode {key_code} with no scan-code mapping");
                return false;
            }
        }
    };

    let mut bridge = bridge()
        .lock()
        .expect("Failed to lock accessibility bridge");
    if !bridge.runtime_active {
        return false;
    }
    if state == ElementState::Pressed {
        if bridge.window_unfocused {
            return false;
        }
        if !bridge.held_keys.insert(key_code) {
            // Android auto-repeat. Wayland clients repeat held keys
            // themselves, so consume it without forwarding.
            return true;
        }
    } else if !bridge.held_keys.remove(&key_code) && bridge.window_unfocused {
        return false;
    }

    if let Some(sink) = bridge.anland_keys.clone() {
        drop(bridge);
        sink.send_key(scancode, state == ElementState::Pressed);
        return true;
    }

    bridge.pending_events.push_back(AccessibilityKeyEvent {
        scancode,
        state,
        event_time_ms: event_time_ms.max(0) as u64,
    });

    let proxy = bridge.proxy.clone();
    drop(bridge);

    if let Some(proxy) = proxy {
        if let Err(err) = proxy.send_event(AppUserEvent::AccessibilityInputReady) {
            log::warn!("Failed to wake event loop for accessibility input: {err}");
        }
    }

    true
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandKeyboardAccessibilityService_nativeSetServiceConnected(
    _env: JNIEnv,
    _service: JObject,
    connected: jboolean,
) {
    set_service_connected(connected == JNI_TRUE);
}

#[no_mangle]
pub extern "system" fn Java_com_winland_server_desktop_WinlandKeyboardAccessibilityService_nativeOnKeyEvent(
    _env: JNIEnv,
    _service: JObject,
    action: jint,
    key_code: jint,
    scan_code: jint,
    event_time_ms: jlong,
) -> jboolean {
    if enqueue_key_event(action, key_code, scan_code, event_time_ms) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}
