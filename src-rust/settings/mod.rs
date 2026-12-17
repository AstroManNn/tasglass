use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Auto,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockPosition {
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedApp {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub args: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    // Внешний вид
    pub panel_height: f32,
    pub icon_size: f32,
    pub icon_spacing: f32,
    pub opacity: f32,
    pub blur_intensity: f32,
    pub specular_brightness: f32,
    pub accent_color_hex: String,
    pub theme_mode: ThemeMode,

    // Анимации
    pub animation_speed: f32,
    pub magnification_intensity: f32,
    pub transition_smoothness: f32,
    pub spring_enabled: bool,
    pub window_effects_enabled: bool,

    // Поведение
    pub auto_hide: bool,
    pub position: DockPosition,
    pub panel_locked: bool,
    pub autostart: bool,
    pub multi_monitor: bool,
    pub fullscreen_game_mode: bool,
    pub hide_windows_taskbar: bool,

    // Закреплённые приложения
    pub pinned_apps: Vec<PinnedApp>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            panel_height: 68.0,
            icon_size: 46.0,
            icon_spacing: 10.0,
            opacity: 0.62,
            blur_intensity: 0.88,
            specular_brightness: 0.90,
            accent_color_hex: "#3E8BFF".to_string(),
            theme_mode: ThemeMode::Auto,

            animation_speed: 1.0,
            magnification_intensity: 0.78,
            transition_smoothness: 0.85,
            spring_enabled: true,
            window_effects_enabled: true,

            auto_hide: false,
            position: DockPosition::Bottom,
            panel_locked: false,
            autostart: false,
            multi_monitor: true,
            fullscreen_game_mode: true,
            hide_windows_taskbar: true,

            pinned_apps: default_windows11_pinned_apps(),
        }
    }
}

fn default_windows11_pinned_apps() -> Vec<PinnedApp> {
    vec![
        PinnedApp {
            id: "c:\\windows\\explorer.exe".to_string(),
            name: "Проводник".to_string(),
            exe_path: r"C:\Windows\explorer.exe".to_string(),
            args: None,
        },
        PinnedApp {
            id: "c:\\program files (x86)\\microsoft\\edge\\application\\msedge.exe".to_string(),
            name: "Microsoft Edge".to_string(),
            exe_path: r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
            args: None,
        },
        PinnedApp {
            id: "wt.exe".to_string(),
            name: "Терминал".to_string(),
            exe_path: "wt.exe".to_string(),
            args: None,
        },
        PinnedApp {
            id: "c:\\windows\\system32\\notepad.exe".to_string(),
            name: "Блокнот".to_string(),
            exe_path: r"C:\Windows\System32\notepad.exe".to_string(),
            args: None,
        },
        PinnedApp {
            id: "calc.exe".to_string(),
            name: "Калькулятор".to_string(),
            exe_path: "calc.exe".to_string(),
            args: None,
        },
    ]
}

pub fn settings_file_path() -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("com", "LiquidGlass", "Taskbar") {
        return proj.config_dir().join("settings.json");
    }
    PathBuf::from("settings.json")
}

pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw) {
            return parsed;
        }
    }
    let defaults = AppSettings::default();
    let _ = save_settings(&defaults);
    defaults
}

pub fn save_settings(settings: &AppSettings) -> anyhow::Result<()> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(settings)?;
    fs::write(&tmp, json)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn parse_hex_rgb(hex: &str) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(62) as f32 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(139) as f32 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255) as f32 / 255.0;
        return [r, g, b];
    }
    [0.24, 0.55, 0.98]
}
