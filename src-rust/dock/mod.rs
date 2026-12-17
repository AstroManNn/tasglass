use crate::animations::{compute_magnification_targets, DockIconAnimState};
use crate::settings::{save_settings, AppSettings, PinnedApp};
use crate::window_manager::{
    close_window, focus_or_toggle_window, launch_application, minimize_window, IconBitmap,
    IconCache, ManagedWindow,
};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct DockItemState {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub args: Option<String>,
    pub is_pinned: bool,
    pub windows: Vec<ManagedWindow>,
    pub icon_bmp: Option<IconBitmap>,
    pub anim: DockIconAnimState,
}

impl DockItemState {
    pub fn is_running(&self) -> bool {
        !self.windows.is_empty()
    }

    pub fn is_focused(&self) -> bool {
        self.windows.iter().any(|w| w.is_focused)
    }

    pub fn initials(&self) -> String {
        self.name
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    }
}

pub struct DockController {
    pub items: Vec<DockItemState>,
    pub icon_cache: IconCache,
    pub cursor_x: Option<f32>,
    pub hovered_index: Option<usize>,
}

impl DockController {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            icon_cache: IconCache::default(),
            cursor_x: None,
            hovered_index: None,
        }
    }

    /// Синхронизирует закреплённые и запущенные окна без потери текущих spring-состояний.
    pub fn sync_with_windows(&mut self, settings: &AppSettings, open_windows: Vec<ManagedWindow>) {
        let mut prev_anims: HashMap<String, DockIconAnimState> = self
            .items
            .drain(..)
            .map(|it| (it.id, it.anim))
            .collect();

        let mut grouped: HashMap<String, Vec<ManagedWindow>> = HashMap::new();
        for win in open_windows {
            grouped.entry(win.app_id.clone()).or_default().push(win);
        }

        // 1. Сначала закреплённые приложения в порядке пользователя
        for pinned in &settings.pinned_apps {
            let key = pinned.id.to_lowercase();
            let wins = grouped.remove(&key).unwrap_or_default();
            let first_hwnd = wins.first().map(|w| w.hwnd).unwrap_or(0);
            let exe = wins
                .first()
                .map(|w| w.exe_path.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(pinned.exe_path.as_str());
            let icon_bmp = self
                .icon_cache
                .get_or_extract(&key, first_hwnd, exe)
                .cloned();
            let anim = prev_anims.remove(&key).unwrap_or_else(DockIconAnimState::new);

            self.items.push(DockItemState {
                id: key,
                name: pinned.name.clone(),
                exe_path: pinned.exe_path.clone(),
                args: pinned.args.clone(),
                is_pinned: true,
                windows: wins,
                icon_bmp,
                anim,
            });
        }

        // 2. Затем незакреплённые запущенные программы
        let mut extra: Vec<(String, Vec<ManagedWindow>)> = grouped.into_iter().collect();
        extra.sort_by(|a, b| a.0.cmp(&b.0));

        for (app_id, wins) in extra {
            let first = &wins[0];
            let display_name = derive_app_name(&first.exe_path, &first.title);
            let icon_bmp = self
                .icon_cache
                .get_or_extract(&app_id, first.hwnd, &first.exe_path)
                .cloned();
            let anim = prev_anims
                .remove(&app_id)
                .unwrap_or_else(DockIconAnimState::new);

            self.items.push(DockItemState {
                id: app_id,
                name: display_name,
                exe_path: first.exe_path.clone(),
                args: None,
                is_pinned: false,
                windows: wins,
                icon_bmp,
                anim,
            });
        }
    }

    pub fn update_hover(&mut self, cursor_x_px: Option<f32>, settings: &AppSettings) {
        self.cursor_x = cursor_x_px;
        let centers = self.estimate_icon_centers(settings);
        let targets = compute_magnification_targets(
            self.items.len(),
            cursor_x_px,
            &centers,
            settings.icon_size,
            settings.icon_spacing,
            settings.magnification_intensity,
        );

        let mut best_idx = None;
        let mut best_dist = f32::MAX;

        for (i, item) in self.items.iter_mut().enumerate() {
            let (t_scale, t_lift) = targets.get(i).copied().unwrap_or((1.0, 0.0));
            item.anim.scale.set_target(t_scale);
            item.anim.lift_y.set_target(t_lift);

            if let (Some(cx), Some(&ix)) = (cursor_x_px, centers.get(i)) {
                let d = (cx - ix).abs();
                if d < (settings.icon_size + settings.icon_spacing) * 0.65 && d < best_dist {
                    best_dist = d;
                    best_idx = Some(i);
                }
            }
        }
        self.hovered_index = best_idx;
    }

    pub fn step_animations(&mut self, dt_sec: f32, settings: &AppSettings) -> bool {
        let mut active = false;
        for item in &mut self.items {
            if item
                .anim
                .scale
                .step(dt_sec, settings.animation_speed, settings.spring_enabled)
            {
                active = true;
            }
            if item
                .anim
                .lift_y
                .step(dt_sec, settings.animation_speed, settings.spring_enabled)
            {
                active = true;
            }
            if item.anim.launch_bounce.active {
                active = true;
            }
        }
        active
    }

    pub fn click_item(&mut self, index: usize) {
        let Some(item) = self.items.get_mut(index) else {
            return;
        };
        if let Some(win) = item.windows.first() {
            focus_or_toggle_window(win.hwnd);
        } else {
            item.anim.launch_bounce.trigger();
            launch_application(&item.exe_path, item.args.as_deref());
        }
    }

    pub fn launch_new_instance(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.anim.launch_bounce.trigger();
            launch_application(&item.exe_path, item.args.as_deref());
        }
    }

    pub fn minimize_item(&self, index: usize) {
        if let Some(item) = self.items.get(index) {
            for win in &item.windows {
                minimize_window(win.hwnd);
            }
        }
    }

    pub fn close_item_windows(&self, index: usize) {
        if let Some(item) = self.items.get(index) {
            for win in &item.windows {
                close_window(win.hwnd);
            }
        }
    }

    pub fn toggle_pin(&mut self, index: usize, settings: &mut AppSettings) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let key = item.id.to_lowercase();
        if let Some(pos) = settings
            .pinned_apps
            .iter()
            .position(|p| p.id.to_lowercase() == key)
        {
            settings.pinned_apps.remove(pos);
        } else if !item.exe_path.is_empty() {
            settings.pinned_apps.push(PinnedApp {
                id: key,
                name: item.name.clone(),
                exe_path: item.exe_path.clone(),
                args: item.args.clone(),
            });
        }
        let _ = save_settings(settings);
    }

    pub fn reorder_pinned(&mut self, from: usize, to: usize, settings: &mut AppSettings) {
        if settings.panel_locked || from == to {
            return;
        }
        if from < settings.pinned_apps.len() && to < settings.pinned_apps.len() {
            let moved = settings.pinned_apps.remove(from);
            settings.pinned_apps.insert(to, moved);
            let _ = save_settings(settings);
        }
    }

    fn estimate_icon_centers(&self, settings: &AppSettings) -> Vec<f32> {
        let step = settings.icon_size + settings.icon_spacing;
        let mut out = Vec::with_capacity(self.items.len());
        let mut x = 16.0 + settings.icon_size * 0.5;
        for _ in &self.items {
            out.push(x);
            x += step;
        }
        out
    }
}

fn derive_app_name(exe_path: &str, window_title: &str) -> String {
    if !exe_path.is_empty() {
        if let Some(stem) = std::path::Path::new(exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
        {
            return stem.to_string();
        }
    }
    window_title.chars().take(24).collect()
}
