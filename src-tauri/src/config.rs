use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub const DEFAULT_HOTKEY: &str = "control+alt+Space";
pub const DEFAULT_HOTKEY_MODE: &str = "hold";
pub const DEFAULT_OVERLAY_SIZE: &str = "medium";
pub const DEFAULT_OVERLAY_POSITION: &str = "bottom";

/// How the global hotkey starts and stops a dictation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyMode {
    /// Record while the hotkey is held; stop and transcribe on release.
    Hold,
    /// Press once to start recording; press again to stop and transcribe.
    Toggle,
}

impl HotkeyMode {
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hold" => Some(Self::Hold),
            "toggle" => Some(Self::Toggle),
            _ => None,
        }
    }

    pub fn canonical(self) -> &'static str {
        match self {
            Self::Hold => "hold",
            Self::Toggle => "toggle",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_hotkey_mode() -> String {
    DEFAULT_HOTKEY_MODE.to_string()
}

fn default_overlay_size() -> String {
    DEFAULT_OVERLAY_SIZE.to_string()
}

fn default_overlay_position() -> String {
    DEFAULT_OVERLAY_POSITION.to_string()
}

/// User preferences persisted as JSON in the app config directory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Canonical accelerator understood by `global-hotkey`, e.g. `control+alt+Space`.
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// Hotkey behaviour: `hold` (record while held) or `toggle` (press once to start, again to stop).
    #[serde(default = "default_hotkey_mode")]
    pub hotkey_mode: String,
    /// Stable cpal device id. `None` means the system default input device.
    #[serde(default)]
    pub microphone_id: Option<String>,
    /// Human readable name captured when the microphone was selected.
    #[serde(default)]
    pub microphone_name: Option<String>,
    /// Type transcribed text into the active application (otherwise copy it to the clipboard).
    #[serde(default = "default_true")]
    pub type_enabled: bool,
    /// Append a space after dictated text.
    #[serde(default = "default_true")]
    pub append_space: bool,
    /// Launch Ava on login.
    #[serde(default)]
    pub launch_at_startup: bool,
    /// Overlay size preset: `compact`, `medium` or `large`.
    #[serde(default = "default_overlay_size")]
    pub overlay_size: String,
    /// Overlay position on screen: `bottom`, `top`, `left` or `right`.
    #[serde(default = "default_overlay_position")]
    pub overlay_position: String,
}

fn default_hotkey() -> String {
    DEFAULT_HOTKEY.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: default_hotkey(),
            hotkey_mode: default_hotkey_mode(),
            microphone_id: None,
            microphone_name: None,
            type_enabled: true,
            append_space: true,
            launch_at_startup: false,
            overlay_size: default_overlay_size(),
            overlay_position: default_overlay_position(),
        }
    }
}

impl Settings {
    pub fn hotkey_mode(&self) -> HotkeyMode {
        HotkeyMode::parse_strict(&self.hotkey_mode).unwrap_or(HotkeyMode::Hold)
    }
}

/// Preferences that can be changed without touching the global hotkey.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesPatch {
    /// Optional so callers that predate toggle mode keep the current behaviour.
    #[serde(default)]
    pub hotkey_mode: Option<String>,
    #[serde(default)]
    pub microphone_id: Option<String>,
    #[serde(default)]
    pub microphone_name: Option<String>,
    #[serde(default)]
    pub type_enabled: bool,
    #[serde(default)]
    pub append_space: bool,
    #[serde(default)]
    pub launch_at_startup: bool,
    /// Optional so older callers that only update the booleans keep the current layout.
    #[serde(default)]
    pub overlay_size: Option<String>,
    #[serde(default)]
    pub overlay_position: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub settings_file: PathBuf,
    pub history_file: PathBuf,
    pub models_dir: PathBuf,
}

impl Paths {
    pub fn resolve(app: &AppHandle) -> Result<Self, String> {
        let config_dir = app
            .path()
            .app_config_dir()
            .map_err(|e| format!("مسیر تنظیمات برنامه پیدا نشد: {e}"))?;
        fs::create_dir_all(&config_dir)
            .map_err(|e| format!("ساخت پوشهٔ تنظیمات نشد: {e}"))?;

        // Missing model files should not prevent the settings window from opening; the engine
        // reports a clear error instead and the About tab shows the resolved path.
        let models_dir = locate_models_dir(app).unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("models")
        });

        Ok(Self {
            settings_file: config_dir.join("settings.json"),
            history_file: config_dir.join("history.json"),
            config_dir,
            models_dir,
        })
    }
}

fn has_model(dir: &Path) -> bool {
    dir.join("fa.tzf.gz").is_file() && dir.join("silero_vad.onnx.gz").is_file()
}

/// Tauri places bundled resources under different sub-paths depending on platform and
/// packaging mode, so check the known candidates in order.
pub fn locate_models_dir(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("resources").join("models"));
        candidates.push(resource_dir.join("models"));
        candidates.push(resource_dir.join("_up_").join("resources").join("models"));
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("resources").join("models"));
            candidates.push(exe_dir.join("models"));
            // target/debug/ava.exe -> project/src-tauri/resources/models
            candidates.push(
                exe_dir
                    .join("..")
                    .join("..")
                    .join("resources")
                    .join("models"),
            );
        }
    }

    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("models"),
    );

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("resources").join("models"));
        candidates.push(cwd.join("src-tauri").join("resources").join("models"));
    }

    candidates.into_iter().find(|dir| has_model(dir))
}

pub fn load_settings(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<Settings>(&raw).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("ذخیرهٔ تنظیمات نشد: {e}"))?;
    fs::write(path, raw).map_err(|e| format!("ذخیرهٔ تنظیمات نشد: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults() {
        let dir = std::env::temp_dir().join(format!("ava-settings-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let _ = fs::remove_file(&path);

        assert_eq!(load_settings(&path), Settings::default());

        let custom = Settings {
            hotkey: "shift+F9".into(),
            hotkey_mode: "toggle".into(),
            microphone_id: Some("wasapi:mic-1".into()),
            microphone_name: Some("Microphone (USB)".into()),
            type_enabled: false,
            append_space: false,
            launch_at_startup: true,
            overlay_size: "large".into(),
            overlay_position: "right".into(),
        };
        save_settings(&path, &custom).unwrap();
        assert_eq!(load_settings(&path), custom);

        // A partial file keeps sensible defaults.
        fs::write(&path, r#"{"hotkey":"control+shift+KeyD"}"#).unwrap();
        let partial = load_settings(&path);
        assert_eq!(partial.hotkey, "control+shift+KeyD");
        assert_eq!(partial.hotkey_mode, "hold");
        assert_eq!(partial.hotkey_mode(), HotkeyMode::Hold);
        assert!(partial.type_enabled);
        assert!(partial.append_space);
        assert!(!partial.launch_at_startup);
        assert_eq!(partial.overlay_size, "medium");
        assert_eq!(partial.overlay_position, "bottom");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_hotkey_modes() {
        assert_eq!(HotkeyMode::parse_strict("hold"), Some(HotkeyMode::Hold));
        assert_eq!(HotkeyMode::parse_strict(" TOGGLE "), Some(HotkeyMode::Toggle));
        assert_eq!(HotkeyMode::parse_strict("other"), None);
        assert_eq!(HotkeyMode::Hold.canonical(), "hold");
        assert_eq!(HotkeyMode::Toggle.canonical(), "toggle");
        assert_eq!(Settings::default().hotkey_mode(), HotkeyMode::Hold);
    }
}
