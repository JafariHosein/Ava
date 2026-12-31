//! Global hold-to-talk hotkey registration, reconfiguration and standalone modifier polling.
//!
//! Regular combinations are registered through `tauri-plugin-global-shortcut`. A single
//! modifier key (Right Ctrl, Right Alt or Right Shift) cannot be registered that way, so its
//! state is polled instead: `GetAsyncKeyState` on Windows and `XQueryKeymap` on X11.

use crate::config::{save_settings, Settings};
use crate::runtime::{HotkeyStatus, Runtime};
use std::str::FromStr;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcut, GlobalShortcutExt, Shortcut};

/// Modifier keys that work on their own as hold-to-talk hotkeys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModifierKey {
    ControlRight,
    AltRight,
    ShiftRight,
}

impl ModifierKey {
    pub fn canonical(self) -> &'static str {
        match self {
            ModifierKey::ControlRight => "ControlRight",
            ModifierKey::AltRight => "AltRight",
            ModifierKey::ShiftRight => "ShiftRight",
        }
    }

    /// Parses the canonical names and a few friendly aliases (case-insensitive).
    pub fn parse(input: &str) -> Option<Self> {
        let normalized: String = input
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_' | '+'))
            .collect::<String>()
            .to_ascii_lowercase();
        match normalized.as_str() {
            "controlright" | "rightcontrol" | "rctrl" | "rightctrl" => Some(Self::ControlRight),
            "altright" | "rightalt" | "ralt" | "altgr" | "rightaltgr" => Some(Self::AltRight),
            "shiftright" | "rightshift" | "rshift" => Some(Self::ShiftRight),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    fn slot(self) -> usize {
        match self {
            ModifierKey::ControlRight => 0,
            ModifierKey::AltRight => 1,
            ModifierKey::ShiftRight => 2,
        }
    }
}

/// Either a regular key combination or one of the standalone modifier keys.
#[derive(Clone, Debug, PartialEq)]
pub enum HotkeyBinding {
    Combo(Shortcut),
    Modifier(ModifierKey),
}

impl HotkeyBinding {
    pub fn canonical(&self) -> String {
        match self {
            HotkeyBinding::Combo(shortcut) => shortcut.to_string(),
            HotkeyBinding::Modifier(key) => key.canonical().to_string(),
        }
    }
}

/// True when the global-shortcut plugin is installed (it is skipped when Linux has no X server).
pub fn shortcut_available(app: &AppHandle) -> bool {
    app.try_state::<GlobalShortcut<Wry>>().is_some()
}

/// True when standalone modifier keys can be polled on this platform/session.
pub fn modifier_supported() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("DISPLAY").is_some()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}

/// Parse a user accelerator. Accepts a combination with at least one modifier, or a single
/// right-side modifier key (ControlRight / AltRight / ShiftRight).
pub fn parse_hotkey(input: &str) -> Result<HotkeyBinding, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("اول یه میانبر ثبت کن.".to_string());
    }
    if let Some(key) = ModifierKey::parse(trimmed) {
        return Ok(HotkeyBinding::Modifier(key));
    }
    let shortcut = Shortcut::from_str(trimmed)
        .map_err(|_| "این ترکیب کلید درست نیست؛ مثلاً Ctrl+Alt+Space رو امتحان کن.".to_string())?;
    if shortcut.mods.is_empty() {
        return Err(
            "یا ترکیبی از Ctrl، Alt، Shift یا Super رو با یه کلید دیگه ثبت کن، یا فقط Ctrl راست، Alt راست یا Shift راست رو بزن."
                .to_string(),
        );
    }
    Ok(HotkeyBinding::Combo(shortcut))
}

fn friendly_register_error(shortcut: &Shortcut, raw: &str) -> String {
    format!(
        "ثبت میانبر «{shortcut}» نشد؛ شاید برنامهٔ دیگه‌ای گرفته‌شه یا سیستم اجازه نمی‌ده. ({raw})"
    )
}

fn publish_status(
    app: &AppHandle,
    runtime: &Runtime,
    registered: bool,
    accelerator: Option<String>,
    error: Option<String>,
) {
    let status = HotkeyStatus {
        registered,
        accelerator,
        error,
    };
    if let Ok(mut slot) = runtime.hotkey_status.lock() {
        *slot = status.clone();
    }
    let _ = app.emit_to("main", "hotkey-status", &status);
}

fn restore_previous(app: &AppHandle, previous: Option<&HotkeyBinding>) -> bool {
    match previous {
        Some(HotkeyBinding::Combo(shortcut)) => {
            app.global_shortcut().register(shortcut.clone()).is_ok()
        }
        Some(HotkeyBinding::Modifier(_)) => modifier_supported(),
        None => false,
    }
}

/// Persists the new hotkey and publishes the registered state.
fn save_and_commit(
    app: &AppHandle,
    runtime: &Runtime,
    canonical: &str,
) -> Result<Settings, String> {
    let mut settings = runtime.settings_snapshot();
    settings.hotkey = canonical.to_string();
    save_settings(&runtime.paths.settings_file, &settings)?;
    runtime.replace_settings(settings.clone());
    publish_status(app, runtime, true, Some(canonical.to_string()), None);
    let _ = app.emit_to("main", "settings-changed", &settings);
    Ok(settings)
}

/// Registers the saved hotkey on startup. Must run off the main thread because the
/// global-shortcut plugin blocks while dispatching registration to the main thread.
pub fn register_initial(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let _guard = runtime
        .hotkey_op
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let saved = runtime.settings_snapshot().hotkey;
    let binding = match parse_hotkey(&saved) {
        Ok(binding) => binding,
        Err(message) => {
            publish_status(app, &runtime, false, None, Some(message));
            return;
        }
    };
    let canonical = binding.canonical();

    match &binding {
        HotkeyBinding::Modifier(_) => {
            if modifier_supported() {
                publish_status(app, &runtime, true, Some(canonical), None);
            } else {
                publish_status(
                    app,
                    &runtime,
                    false,
                    None,
                    Some(
                        "تک‌کلیدی تو این نشست کار نمی‌کنه (X11 در دسترس نیست).".to_string(),
                    ),
                );
            }
        }
        HotkeyBinding::Combo(shortcut) => {
            if !shortcut_available(app) {
                publish_status(
                    app,
                    &runtime,
                    false,
                    None,
                    Some(
                        "سرور نمایشگر X11 در دسترس نیست؛ میانبر سراسری تو این نشست کار نمی‌کنه."
                            .to_string(),
                    ),
                );
                return;
            }
            match app.global_shortcut().register(shortcut.clone()) {
                Ok(()) => publish_status(app, &runtime, true, Some(canonical), None),
                Err(err) => publish_status(
                    app,
                    &runtime,
                    false,
                    None,
                    Some(friendly_register_error(shortcut, &err.to_string())),
                ),
            }
        }
    }
}

/// Change the global hotkey with rollback if the new binding cannot be registered.
/// Call only from a non-main thread (async commands and spawned threads qualify).
pub fn change_hotkey(app: &AppHandle, input: &str) -> Result<Settings, String> {
    let runtime = app.state::<Runtime>();
    let _guard = runtime
        .hotkey_op
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let binding = parse_hotkey(input)?;
    let canonical = binding.canonical();

    match &binding {
        HotkeyBinding::Combo(_) if !shortcut_available(app) => {
            let message =
                "سرور نمایشگر X11 در دسترس نیست؛ میانبر سراسری تو این نشست ثبت نمی‌شه."
                    .to_string();
            publish_status(app, &runtime, false, None, Some(message.clone()));
            return Err(message);
        }
        HotkeyBinding::Modifier(_) if !modifier_supported() => {
            let message =
                "تک‌کلیدی تو این نشست کار نمی‌کنه (X11 در دسترس نیست).".to_string();
            publish_status(app, &runtime, false, None, Some(message.clone()));
            return Err(message);
        }
        _ => {}
    }

    let current = runtime
        .hotkey_status
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let previous = if current.registered {
        current.accelerator.clone()
    } else {
        None
    };

    // Re-selecting the already active binding only normalizes the stored string.
    if previous.as_deref() == Some(canonical.as_str()) && current.error.is_none() {
        let mut settings = runtime.settings_snapshot();
        settings.hotkey = canonical;
        save_settings(&runtime.paths.settings_file, &settings)?;
        runtime.replace_settings(settings.clone());
        let _ = app.emit_to("main", "settings-changed", &settings);
        return Ok(settings);
    }

    let previous_binding = previous.as_deref().and_then(|saved| parse_hotkey(saved).ok());
    if let Some(HotkeyBinding::Combo(prev_shortcut)) = &previous_binding {
        if let Err(err) = app.global_shortcut().unregister(prev_shortcut.clone()) {
            // Keep going: registration below will still fail cleanly if the old key is stuck.
            eprintln!("[ava] failed to unregister previous hotkey {prev_shortcut}: {err}");
        }
    }

    match &binding {
        // The modifier monitor thread follows the saved settings, so saving is enough.
        HotkeyBinding::Modifier(_) => save_and_commit(app, &runtime, &canonical),
        HotkeyBinding::Combo(shortcut) => match app.global_shortcut().register(shortcut.clone()) {
            Ok(()) => match save_and_commit(app, &runtime, &canonical) {
                Ok(settings) => Ok(settings),
                Err(save_error) => {
                    let _ = app.global_shortcut().unregister(shortcut.clone());
                    let restored = restore_previous(app, previous_binding.as_ref());
                    if restored {
                        publish_status(
                            app,
                            &runtime,
                            true,
                            previous.clone(),
                            Some(save_error.clone()),
                        );
                    } else {
                        publish_status(app, &runtime, false, None, Some(save_error.clone()));
                    }
                    Err(save_error)
                }
            },
            Err(err) => {
                let message = friendly_register_error(shortcut, &err.to_string());
                let restored = restore_previous(app, previous_binding.as_ref());
                if restored {
                    publish_status(
                        app,
                        &runtime,
                        true,
                        previous.clone(),
                        Some(message.clone()),
                    );
                } else {
                    publish_status(app, &runtime, false, None, Some(message.clone()));
                }
                Err(message)
            }
        },
    }
}

// ---------------------------------------------------------------------------- modifier polling

/// Spawns the background thread that watches the right-side modifier keys. The thread never
/// blocks on the UI: it only reads the saved hotkey and forwards press/release edges to the
/// dictation dispatcher.
pub fn spawn_modifier_monitor(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("ava-modifier-keys".into())
        .spawn(move || modifier_monitor_loop(app));
}

fn modifier_monitor_loop(app: AppHandle) {
    let mut poller: Option<platform::KeyPoller> = None;
    let mut poller_failed_at: Option<std::time::Instant> = None;
    let mut watched: Option<ModifierKey> = None;
    let mut was_down = false;
    // After the shortcut recorder finishes, keys that are still physically held must not
    // start a dictation. The first poll adopts their state silently.
    let mut adopt_next = true;

    loop {
        let runtime = app.state::<Runtime>();
        if runtime.is_hotkey_capture_active() {
            drop(runtime);
            if was_down {
                was_down = false;
                crate::dictation::dispatch_hotkey(false);
            }
            watched = None;
            adopt_next = true;
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        let wanted = ModifierKey::parse(runtime.settings_snapshot().hotkey.trim());
        drop(runtime);

        let Some(key) = wanted else {
            if was_down {
                crate::dictation::dispatch_hotkey(false);
            }
            was_down = false;
            watched = None;
            adopt_next = true;
            std::thread::sleep(Duration::from_millis(30));
            continue;
        };

        if poller.is_none() {
            if poller_failed_at.map_or(true, |at| at.elapsed() >= Duration::from_millis(500)) {
                poller = platform::KeyPoller::connect();
                if poller.is_none() {
                    poller_failed_at = Some(std::time::Instant::now());
                }
            }
        }
        let down = poller.as_mut().map_or(false, |p| p.is_down(key));

        if adopt_next || watched != Some(key) {
            if was_down {
                crate::dictation::dispatch_hotkey(false);
            }
            watched = Some(key);
            adopt_next = false;
            // Adopt the current physical state without emitting an edge.
            was_down = down;
        } else if down != was_down {
            was_down = down;
            crate::dictation::dispatch_hotkey(down);
        }

        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::ModifierKey;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    };

    pub struct KeyPoller;

    impl KeyPoller {
        pub fn connect() -> Option<Self> {
            Some(Self)
        }

        pub fn is_down(&mut self, key: ModifierKey) -> bool {
            let vk = match key {
                ModifierKey::ControlRight => VK_RCONTROL,
                ModifierKey::AltRight => VK_RMENU,
                ModifierKey::ShiftRight => VK_RSHIFT,
            };
            // SAFETY: GetAsyncKeyState reads a virtual-key state and takes no pointers.
            let state = unsafe { GetAsyncKeyState(vk as i32) };
            (state as u16 & 0x8000) != 0
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::ModifierKey;
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt as _;

    const XK_SHIFT_R: u32 = 0xffe2;
    const XK_CONTROL_R: u32 = 0xffe4;
    const XK_ALT_R: u32 = 0xffea;
    const XK_ISO_LEVEL3_SHIFT: u32 = 0xfe03;

    pub struct KeyPoller {
        conn: x11rb::rust_connection::RustConnection,
        min_keycode: u8,
        max_keycode: u8,
        keys: [Option<u8>; 3],
        refreshed_at: Option<Instant>,
    }

    impl KeyPoller {
        pub fn connect() -> Option<Self> {
            let (conn, _screen) = x11rb::connect(None).ok()?;
            let setup = conn.setup();
            let mut poller = Self {
                min_keycode: setup.min_keycode,
                max_keycode: setup.max_keycode,
                conn,
                keys: [None; 3],
                refreshed_at: None,
            };
            poller.refresh();
            Some(poller)
        }

        /// Re-reads the keyboard mapping so keycode -> keysym stays correct after layout switches.
        fn refresh(&mut self) {
            self.refreshed_at = Some(Instant::now());
            let count = self
                .max_keycode
                .saturating_sub(self.min_keycode)
                .saturating_add(1);
            if count == 0 {
                return;
            }
            let Ok(cookie) = self.conn.get_keyboard_mapping(self.min_keycode, count) else {
                return;
            };
            let Ok(reply) = cookie.reply() else {
                return;
            };
            let per = reply.keysyms_per_keycode as usize;
            if per == 0 {
                return;
            }
            let mut keys: [Option<u8>; 3] = [None; 3];
            for (index, keycode) in (self.min_keycode..=self.max_keycode).enumerate() {
                let start = index * per;
                let Some(syms) = reply.keysyms.get(start..start + per) else {
                    break;
                };
                let has = |sym: u32| syms.iter().any(|&value| value == sym);
                if keys[0].is_none() && has(XK_CONTROL_R) {
                    keys[0] = Some(keycode);
                }
                if keys[1].is_none() && (has(XK_ALT_R) || has(XK_ISO_LEVEL3_SHIFT)) {
                    keys[1] = Some(keycode);
                }
                if keys[2].is_none() && has(XK_SHIFT_R) {
                    keys[2] = Some(keycode);
                }
            }
            self.keys = keys;
        }

        pub fn is_down(&mut self, key: ModifierKey) -> bool {
            if self
                .refreshed_at
                .map_or(true, |at| at.elapsed() > Duration::from_secs(2))
            {
                self.refresh();
            }
            let Some(keycode) = self.keys[key.slot()] else {
                return false;
            };
            let Ok(cookie) = self.conn.query_keymap() else {
                return false;
            };
            let Ok(reply) = cookie.reply() else {
                return false;
            };
            let byte = reply.keys[(keycode / 8) as usize];
            (byte & (1 << (keycode % 8))) != 0
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    use super::ModifierKey;

    pub struct KeyPoller;

    impl KeyPoller {
        pub fn connect() -> Option<Self> {
            None
        }

        pub fn is_down(&mut self, _key: ModifierKey) -> bool {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_canonicalizes_accelerators() {
        let default = parse_hotkey("control+alt+Space").expect("default hotkey should parse");
        assert_eq!(default.canonical(), "control+alt+Space");

        let reordered = parse_hotkey("Alt+Shift+KeyD").expect("aliases should parse");
        assert_eq!(reordered.canonical(), "shift+alt+KeyD");

        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("Space").is_err());
        assert!(parse_hotkey("control+alt+NotAKey").is_err());
    }

    #[test]
    fn parses_standalone_modifier_keys() {
        assert_eq!(
            parse_hotkey("ControlRight").unwrap(),
            HotkeyBinding::Modifier(ModifierKey::ControlRight)
        );
        assert_eq!(
            parse_hotkey(" alt-right ").unwrap().canonical(),
            "AltRight"
        );
        assert_eq!(parse_hotkey("RShift").unwrap().canonical(), "ShiftRight");
        assert!(parse_hotkey("ControlLeft").is_err());
        assert!(parse_hotkey("Alt").is_err());
    }
}
