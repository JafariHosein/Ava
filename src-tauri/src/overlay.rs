//! Small always-on-top, never-focusing dictation overlay.

use crate::config::Settings;
use crate::runtime::Runtime;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

/// Design dimensions (logical px) of the horizontal overlay used for the top/bottom edges.
pub const OVERLAY_WIDTH: f64 = 500.0;
pub const OVERLAY_HEIGHT: f64 = 116.0;
/// Design dimensions (logical px) of the vertical overlay used on the left/right edges.
pub const OVERLAY_VERTICAL_WIDTH: f64 = 184.0;
pub const OVERLAY_VERTICAL_HEIGHT: f64 = 400.0;
const BOTTOM_MARGIN: f64 = 84.0;
const TOP_MARGIN: f64 = 56.0;
const SIDE_MARGIN: f64 = 28.0;

/// Size presets offered in the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlaySize {
    Compact,
    Medium,
    Large,
}

impl OverlaySize {
    pub fn parse_strict(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "compact" | "small" => Some(Self::Compact),
            "medium" | "normal" => Some(Self::Medium),
            "large" | "big" => Some(Self::Large),
            _ => None,
        }
    }

    pub fn parse(input: &str) -> Self {
        Self::parse_strict(input).unwrap_or(Self::Medium)
    }

    pub fn canonical(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    pub fn scale(self) -> f64 {
        match self {
            Self::Compact => 0.85,
            Self::Medium => 1.0,
            Self::Large => 1.18,
        }
    }
}

/// Screen edge the overlay docks to. Left and right use the vertical layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPosition {
    Bottom,
    Top,
    Left,
    Right,
}

impl OverlayPosition {
    pub fn parse_strict(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "bottom" | "down" => Some(Self::Bottom),
            "top" | "up" => Some(Self::Top),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn parse(input: &str) -> Self {
        Self::parse_strict(input).unwrap_or(Self::Bottom)
    }

    pub fn canonical(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayLayout {
    pub size: OverlaySize,
    pub position: OverlayPosition,
}

impl OverlayLayout {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            size: OverlaySize::parse(&settings.overlay_size),
            position: OverlayPosition::parse(&settings.overlay_position),
        }
    }

    pub fn is_vertical(self) -> bool {
        self.position.is_vertical()
    }
}

impl Default for OverlayLayout {
    fn default() -> Self {
        Self {
            size: OverlaySize::Medium,
            position: OverlayPosition::Bottom,
        }
    }
}

/// Physical window rectangle computed for the overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Pure geometry so placement can be unit-tested without a display server. All inputs are
/// physical pixels of the monitor work area plus its scale factor.
pub fn compute_placement(
    area_x: i32,
    area_y: i32,
    area_w: i32,
    area_h: i32,
    scale: f64,
    layout: OverlayLayout,
) -> Placement {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let (base_w, base_h) = if layout.is_vertical() {
        (OVERLAY_VERTICAL_WIDTH, OVERLAY_VERTICAL_HEIGHT)
    } else {
        (OVERLAY_WIDTH, OVERLAY_HEIGHT)
    };
    let factor = layout.size.scale();
    // Never grow beyond the work area, even on tiny or heavily scaled displays; the overlay
    // stage scales itself to whatever window size it receives.
    let width = ((base_w * factor * scale).round() as i32).clamp(1, area_w.max(1));
    let height = ((base_h * factor * scale).round() as i32).clamp(1, area_h.max(1));
    let (x, y) = match layout.position {
        OverlayPosition::Bottom => (
            area_x + (area_w - width) / 2,
            area_y + area_h - height - (BOTTOM_MARGIN * scale).round() as i32,
        ),
        OverlayPosition::Top => (
            area_x + (area_w - width) / 2,
            area_y + (TOP_MARGIN * scale).round() as i32,
        ),
        OverlayPosition::Left => (
            area_x + (SIDE_MARGIN * scale).round() as i32,
            area_y + (area_h - height) / 2,
        ),
        OverlayPosition::Right => (
            area_x + area_w - width - (SIDE_MARGIN * scale).round() as i32,
            area_y + (area_h - height) / 2,
        ),
    };
    // Keep the overlay inside the work area even on unusually small or scaled displays.
    let max_x = (area_x + area_w - width).max(area_x);
    let max_y = (area_y + area_h - height).max(area_y);
    Placement {
        x: x.clamp(area_x, max_x),
        y: y.clamp(area_y, max_y),
        width: width as u32,
        height: height as u32,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayPayload {
    /// listening | processing | done | copied | empty | short | error | countdown | retyping | idle
    pub state: String,
    pub title: String,
    pub detail: Option<String>,
}

impl OverlayPayload {
    pub fn new(state: &str, title: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            state: state.to_string(),
            title: title.into(),
            detail,
        }
    }

    pub fn idle() -> Self {
        Self::new("idle", "", None)
    }
}

pub struct OverlayController {
    generation: AtomicU64,
    current: Mutex<OverlayPayload>,
}

impl OverlayController {
    pub fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            current: Mutex::new(OverlayPayload::idle()),
        }
    }

    pub fn snapshot(&self) -> OverlayPayload {
        self.current
            .lock()
            .map(|p| p.clone())
            .unwrap_or_else(|_| OverlayPayload::idle())
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}

impl Default for OverlayController {
    fn default() -> Self {
        Self::new()
    }
}

/// Configure the overlay once at startup: click-through, excluded from the taskbar and, on
/// Windows, marked WS_EX_NOACTIVATE so showing it never steals focus from the target app.
pub fn prepare_overlay(app: &AppHandle) {
    let Some(window) = app.get_webview_window("overlay") else {
        return;
    };
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_focusable(false);
    #[cfg(target_os = "windows")]
    platform::make_non_activating(&window);
    let _ = window.hide();
    let layout = OverlayLayout::from_settings(&app.state::<Runtime>().settings_snapshot());
    apply_geometry(app, &window, layout);
}

/// Resize and reposition the hidden overlay after the user changes its layout in settings.
pub fn apply_layout(app: &AppHandle, settings: &Settings) {
    let Some(window) = app.get_webview_window("overlay") else {
        return;
    };
    apply_geometry(app, &window, OverlayLayout::from_settings(settings));
}

fn monitor_geometry(monitor: &Monitor) -> (i32, i32, i32, i32, f64) {
    let work_area = monitor.work_area();
    (
        work_area.position.x,
        work_area.position.y,
        work_area.size.width as i32,
        work_area.size.height as i32,
        monitor.scale_factor(),
    )
}

/// Target monitor: the one under the cursor (where the user is typing), then the current,
/// primary and first available monitor as fallbacks.
fn target_monitor_geometry(app: &AppHandle, window: &WebviewWindow) -> Option<(i32, i32, i32, i32, f64)> {
    if let Ok(cursor) = app.cursor_position() {
        if let Ok(Some(monitor)) = app.monitor_from_point(cursor.x, cursor.y) {
            return Some(monitor_geometry(&monitor));
        }
    }
    if let Ok(Some(monitor)) = window.current_monitor() {
        return Some(monitor_geometry(&monitor));
    }
    if let Ok(Some(monitor)) = app.primary_monitor() {
        return Some(monitor_geometry(&monitor));
    }
    app.available_monitors()
        .ok()
        .and_then(|monitors| monitors.first().map(monitor_geometry))
}

fn apply_geometry(app: &AppHandle, window: &WebviewWindow, layout: OverlayLayout) {
    // Without monitor information Tauri's existing placement is better than a guessed spot.
    let Some((x, y, w, h, scale)) = target_monitor_geometry(app, window) else {
        return;
    };
    let placement = compute_placement(x, y, w, h, scale, layout);
    let _ = window.set_size(PhysicalSize::new(placement.width, placement.height));
    let _ = window.set_position(PhysicalPosition::new(placement.x, placement.y));
}

/// Show (or update) the overlay without focusing it, optionally hiding it after a delay.
pub fn show_overlay(
    app: &AppHandle,
    controller: &Arc<OverlayController>,
    payload: OverlayPayload,
    hide_after_ms: Option<u64>,
) {
    let generation = controller.generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut current) = controller.current.lock() {
        *current = payload.clone();
    }

    if let Some(window) = app.get_webview_window("overlay") {
        let layout = OverlayLayout::from_settings(&app.state::<Runtime>().settings_snapshot());
        apply_geometry(app, &window, layout);
        let _ = window.set_ignore_cursor_events(true);
        let _ = window.set_focusable(false);
        let _ = window.set_always_on_top(true);
        #[cfg(target_os = "windows")]
        platform::make_non_activating(&window);
        let _ = window.show();
        #[cfg(target_os = "windows")]
        platform::make_non_activating(&window);
        let _ = app.emit_to("overlay", "overlay-state", &payload);
    }

    if let Some(delay) = hide_after_ms {
        let app = app.clone();
        let controller = controller.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay));
            // A newer state (new dictation, new message) cancels this scheduled hide.
            if controller.generation() == generation {
                if let Some(window) = app.get_webview_window("overlay") {
                    let _ = window.hide();
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use tauri::WebviewWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    pub fn make_non_activating(window: &WebviewWindow) {
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let raw = hwnd.0 as *mut core::ffi::c_void;
        if raw.is_null() {
            return;
        }
        // SAFETY: `raw` is a valid top-level window handle owned by Tauri; the style flags are
        // documented user32 constants and no pointers are passed to SetWindowPos.
        unsafe {
            let style = GetWindowLongPtrW(raw, GWL_EXSTYLE);
            let wanted = style | WS_EX_NOACTIVATE as isize | WS_EX_TOOLWINDOW as isize;
            if wanted != style {
                SetWindowLongPtrW(raw, GWL_EXSTYLE, wanted);
            }
            SetWindowPos(
                raw,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(size: &str, position: &str) -> OverlayLayout {
        OverlayLayout {
            size: OverlaySize::parse(size),
            position: OverlayPosition::parse(position),
        }
    }

    #[test]
    fn layout_parses_presets_and_falls_back_safely() {
        let defaults = OverlayLayout::from_settings(&Settings::default());
        assert_eq!(defaults, OverlayLayout::default());
        assert_eq!(defaults.size, OverlaySize::Medium);
        assert_eq!(defaults.position, OverlayPosition::Bottom);

        let custom = layout("Large", " Right ");
        assert_eq!(custom.size, OverlaySize::Large);
        assert_eq!(custom.position.canonical(), "right");
        assert!(custom.is_vertical());

        assert_eq!(layout("huge", "diagonal"), OverlayLayout::default());
        assert!(OverlaySize::parse_strict("huge").is_none());
        assert!(OverlayPosition::parse_strict("diagonal").is_none());
        assert_eq!(OverlaySize::parse_strict("compact"), Some(OverlaySize::Compact));
        assert_eq!(OverlayPosition::parse_strict("top"), Some(OverlayPosition::Top));
        assert!(!layout("medium", "top").is_vertical());
    }

    #[test]
    fn placement_centers_horizontal_overlays() {
        let bottom = compute_placement(0, 0, 1920, 1040, 1.0, layout("medium", "bottom"));
        assert_eq!(
            bottom,
            Placement {
                x: 710,
                y: 840,
                width: 500,
                height: 116
            }
        );

        let top = compute_placement(0, 0, 1920, 1040, 1.0, layout("compact", "top"));
        assert_eq!(top.width, 425);
        assert_eq!(top.height, 99);
        assert_eq!(top.x, 747);
        assert_eq!(top.y, 56);
    }

    #[test]
    fn placement_uses_vertical_layout_on_side_edges() {
        let left = compute_placement(0, 0, 1920, 1040, 1.0, layout("large", "left"));
        assert_eq!(left.width, 217);
        assert_eq!(left.height, 472);
        assert_eq!(left.x, 28);
        assert_eq!(left.y, 284);

        let right = compute_placement(100, 50, 1536, 824, 1.25, layout("medium", "right"));
        assert_eq!(right.width, 230);
        assert_eq!(right.height, 500);
        assert_eq!(right.x, 100 + 1536 - 230 - 35);
        assert_eq!(right.y, 50 + (824 - 500) / 2);
    }

    #[test]
    fn placement_stays_inside_work_area() {
        let areas = [(0, 0, 1920, 1040), (0, 0, 1366, 728), (-1920, 0, 1920, 1080)];
        let scales = [1.0, 1.25, 1.5, 2.0];
        for (ax, ay, aw, ah) in areas {
            for scale in scales {
                for size in ["compact", "medium", "large"] {
                    for position in ["bottom", "top", "left", "right"] {
                        let p = compute_placement(ax, ay, aw, ah, scale, layout(size, position));
                        assert!(p.x >= ax, "{position}/{size}@{scale} x={} < {ax}", p.x);
                        assert!(p.y >= ay, "{position}/{size}@{scale} y={} < {ay}", p.y);
                        assert!(
                            p.x + p.width as i32 <= ax + aw,
                            "{position}/{size}@{scale} overflows right edge"
                        );
                        assert!(
                            p.y + p.height as i32 <= ay + ah,
                            "{position}/{size}@{scale} overflows bottom edge"
                        );
                    }
                }
            }
        }
    }
}
