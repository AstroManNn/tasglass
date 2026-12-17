use crate::audio::{
    set_default_audio_device, set_master_mute, set_master_volume, set_mic_mute, set_mic_volume,
};
use crate::bluetooth::{set_bluetooth_enabled, toggle_bluetooth_device_connection};
use crate::calendar::{build_calendar_month, shift_month};
use crate::control_center::ControlCenterSnapshot;
use crate::display::{open_display_settings, open_night_light_settings, set_display_brightness};
use crate::dock::DockController;
use crate::glass_renderer::{attach_wgpu_glass_underlay, configure_native_glass_window, GlassRenderState, GlassUniforms};
use crate::network::{connect_wifi_profile, set_wifi_enabled, toggle_airplane_mode_settings};
use crate::notifications::{
    clear_all_notifications, dismiss_notification, get_notifications_snapshot,
    open_windows_action_center, NotificationsSnapshot,
};
use crate::settings::{parse_hex_rgb, save_settings, AppSettings, DockPosition, ThemeMode};
use crate::tray::TrayState;
use crate::window_manager::{enumerate_visible_windows, WindowChangeEvent};
use crate::windows_integration::{
    configure_dock_win32_window, enumerate_monitors, is_fullscreen_game_or_app_active,
    open_windows_settings, position_slint_window_px, read_system_accent_rgb, read_system_dark_mode,
    set_autostart_enabled, toggle_windows_tray_overflow, MonitorInfo, ShellSystemEvent,
    TaskbarAutoHideGuard,
};
use chrono::{Datelike, Local};
use parking_lot::Mutex;
use slint::{Color, ComponentHandle, Image, ModelRc, SharedPixelBuffer, Rgba8Pixel, VecModel};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

slint::include_modules!();

pub struct AppOrchestrator {
    pub settings: Arc<Mutex<AppSettings>>,
    pub monitors: Arc<Mutex<Vec<MonitorInfo>>>,
    pub dock: Arc<Mutex<DockController>>,
    pub taskbar_guard: Arc<Mutex<TaskbarAutoHideGuard>>,
    pub glass_state: GlassRenderState,
    pub dock_windows: Vec<DockWindow>,
    pub control_center: ControlCenterWindow,
    pub calendar_win: CalendarWindow,
    pub notifications_win: NotificationsWindow,
    pub context_menu_win: ContextMenuWindow,
    pub settings_win: SettingsWindow,
    pub cal_year: Arc<Mutex<i32>>,
    pub cal_month: Arc<Mutex<u32>>,
}

impl AppOrchestrator {
    pub fn build(
        settings: AppSettings,
        taskbar_guard: Arc<Mutex<TaskbarAutoHideGuard>>,
        win_tx: mpsc::UnboundedSender<WindowChangeEvent>,
        shell_tx: mpsc::UnboundedSender<ShellSystemEvent>,
    ) -> anyhow::Result<Rc<Self>> {
        let monitors = enumerate_monitors();
        let is_dark = resolve_is_dark(&settings);
        let accent = resolve_accent_rgb(&settings);

        let glass_state = GlassRenderState::new(GlassUniforms {
            opacity: settings.opacity,
            blur_intensity: settings.blur_intensity,
            specular_brightness: settings.specular_brightness,
            accent_rgb: accent,
            is_dark: if is_dark { 1.0 } else { 0.0 },
            corner_radius: 22.0,
            ..Default::default()
        });

        let target_monitors: Vec<MonitorInfo> = if settings.multi_monitor {
            monitors.clone()
        } else {
            monitors
                .iter()
                .find(|m| m.is_primary)
                .cloned()
                .or_else(|| monitors.first().cloned())
                .into_iter()
                .collect()
        };

        let mut dock_windows = Vec::with_capacity(target_monitors.len());
        for mon in &target_monitors {
            let dw = DockWindow::new()?;
            configure_native_glass_window(dw.window(), is_dark, true);
            configure_dock_win32_window(dw.window(), false);
            let _ = attach_wgpu_glass_underlay(dw.window(), glass_state.clone());
            position_dock_on_monitor(&dw, mon, &settings);
            dw.show()?;
            dock_windows.push(dw);
        }

        let control_center = ControlCenterWindow::new()?;
        configure_native_glass_window(control_center.window(), is_dark, true);
        configure_dock_win32_window(control_center.window(), false);
        let _ = attach_wgpu_glass_underlay(control_center.window(), glass_state.clone());

        let calendar_win = CalendarWindow::new()?;
        configure_native_glass_window(calendar_win.window(), is_dark, true);
        configure_dock_win32_window(calendar_win.window(), false);
        let _ = attach_wgpu_glass_underlay(calendar_win.window(), glass_state.clone());

        let notifications_win = NotificationsWindow::new()?;
        configure_native_glass_window(notifications_win.window(), is_dark, true);
        configure_dock_win32_window(notifications_win.window(), false);
        let _ = attach_wgpu_glass_underlay(notifications_win.window(), glass_state.clone());

        let context_menu_win = ContextMenuWindow::new()?;
        configure_native_glass_window(context_menu_win.window(), is_dark, true);
        configure_dock_win32_window(context_menu_win.window(), false);
        let _ = attach_wgpu_glass_underlay(context_menu_win.window(), glass_state.clone());

        let settings_win = SettingsWindow::new()?;
        configure_native_glass_window(settings_win.window(), is_dark, true);
        let _ = attach_wgpu_glass_underlay(settings_win.window(), glass_state.clone());

        let now = Local::now();
        let orch = Rc::new(Self {
            settings: Arc::new(Mutex::new(settings)),
            monitors: Arc::new(Mutex::new(monitors)),
            dock: Arc::new(Mutex::new(DockController::new())),
            taskbar_guard,
            glass_state,
            dock_windows,
            control_center,
            calendar_win,
            notifications_win,
            context_menu_win,
            settings_win,
            cal_year: Arc::new(Mutex::new(now.year())),
            cal_month: Arc::new(Mutex::new(now.month())),
        });

        orch.apply_theme_to_slint();
        orch.sync_settings_to_ui();
        orch.refresh_dock_windows();
        orch.refresh_system_panels();
        orch.wire_callbacks(win_tx, shell_tx);

        Ok(orch)
    }

    pub fn apply_theme_to_slint(&self) {
        let s = self.settings.lock().clone();
        let is_dark = resolve_is_dark(&s);
        let accent = resolve_accent_rgb(&s);
        self.glass_state.update_appearance(
            s.opacity,
            s.blur_intensity,
            s.specular_brightness,
            accent,
            is_dark,
            22.0,
        );

        if let Some(first) = self.dock_windows.first() {
            let theme = first.global::<GlassTheme>();
            theme.set_is_dark(is_dark);
            theme.set_opacity_level(s.opacity);
            theme.set_blur_level(s.blur_intensity);
            theme.set_specular_level(s.specular_brightness);
            theme.set_accent(Color::from_rgb_u8(
                (accent[0] * 255.0) as u8,
                (accent[1] * 255.0) as u8,
                (accent[2] * 255.0) as u8,
            ));
        }

        for dw in &self.dock_windows {
            dw.set_dock_height(s.panel_height);
            dw.set_base_icon_size(s.icon_size);
            dw.set_icon_spacing(s.icon_spacing);
        }
    }

    pub fn refresh_dock_windows(&self) {
        let settings = self.settings.lock().clone();
        let open = enumerate_visible_windows();
        {
            let mut dock = self.dock.lock();
            dock.sync_with_windows(&settings, open);
        }
        self.push_dock_model_to_ui();
    }

    pub fn push_dock_model_to_ui(&self) {
        let dock = self.dock.lock();
        let s = self.settings.lock().clone();
        let mut ui_items = Vec::with_capacity(dock.items.len());

        for item in &dock.items {
            let (image, has_icon) = match &item.icon_bmp {
                Some(bmp) => {
                    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(bmp.width, bmp.height);
                    buf.make_mut_bytes().copy_from_slice(&bmp.rgba);
                    (Image::from_rgba8(buf), true)
                }
                None => (Image::default(), false),
            };

            let mut bounce_copy = item.anim.launch_bounce;
            let bounce_y = if bounce_copy.active {
                bounce_copy.sample(0.0, s.animation_speed)
            } else {
                0.0
            };

            ui_items.push(DockItemUi {
                id: item.id.clone().into(),
                name: item.name.clone().into(),
                icon: image,
                has_icon,
                initials: item.initials().into(),
                is_pinned: item.is_pinned,
                is_running: item.is_running(),
                is_focused: item.is_focused(),
                window_count: item.windows.len() as i32,
                scale: item.anim.scale.current,
                lift_y: item.anim.lift_y.current,
                bounce_y,
            });
        }

        let model = ModelRc::new(VecModel::from(ui_items));
        let tooltip_txt = dock
            .hovered_index
            .and_then(|idx| dock.items.get(idx))
            .map(|it| it.name.clone())
            .unwrap_or_default();
        let tooltip_x = dock.cursor_x.unwrap_or(0.0);

        for dw in &self.dock_windows {
            dw.set_items(model.clone());
            dw.set_hovered_tooltip(tooltip_txt.clone().into());
            dw.set_tooltip_x(tooltip_x);
            dw.set_show_tooltip(!tooltip_txt.is_empty());
        }
    }

    pub fn refresh_system_panels(&self) {
        let monitors = self.monitors.lock().clone();
        let cc = ControlCenterSnapshot::collect(&monitors);
        let notif = get_notifications_snapshot();
        let tray = TrayState::from_snapshots(
            &cc.audio,
            &cc.network,
            &cc.bluetooth,
            &cc.display,
            &notif,
        );

        let tray_ui = TraySummaryUi {
            time_text: tray.time_text.into(),
            date_text: tray.date_text.into(),
            wifi_connected: tray.wifi_connected,
            bt_enabled: tray.bt_enabled,
            volume_percent: tray.volume_percent as i32,
            is_muted: tray.is_muted,
            has_battery: tray.has_battery,
            battery_percent: tray.battery_percent as i32,
            is_charging: tray.is_charging,
            unread_notifications: tray.unread_notifications as i32,
        };
        for dw in &self.dock_windows {
            dw.set_tray(tray_ui.clone());
        }

        // Control Center
        self.control_center.set_wifi_enabled(cc.network.wifi_enabled);
        self.control_center.set_wifi_ssid(cc.network.current_ssid.into());
        let wifi_models: Vec<WifiItemUi> = cc
            .network
            .networks
            .into_iter()
            .map(|n| WifiItemUi {
                ssid: n.ssid.into(),
                profile_name: n.profile_name.into(),
                signal_percent: n.signal_percent as i32,
                is_connected: n.is_connected,
                is_secured: n.is_secured,
            })
            .collect();
        self.control_center
            .set_wifi_networks(ModelRc::new(VecModel::from(wifi_models)));

        self.control_center.set_bt_enabled(cc.bluetooth.enabled);
        let bt_models: Vec<BluetoothItemUi> = cc
            .bluetooth
            .devices
            .into_iter()
            .map(|d| BluetoothItemUi {
                id: d.id.into(),
                name: d.name.into(),
                is_connected: d.is_connected,
                kind_label: d.kind_label.into(),
            })
            .collect();
        self.control_center
            .set_bt_devices(ModelRc::new(VecModel::from(bt_models)));

        self.control_center.set_airplane_mode(cc.network.airplane_mode);
        self.control_center.set_night_light(cc.display.night_light_enabled);
        self.control_center.set_master_volume(cc.audio.output_volume);
        self.control_center.set_master_muted(cc.audio.output_muted);
        self.control_center
            .set_current_output_name(cc.audio.current_output_name.into());
        self.control_center.set_output_devices(ModelRc::new(VecModel::from(
            cc.audio
                .output_devices
                .into_iter()
                .map(|d| AudioDeviceUi {
                    id: d.id.into(),
                    name: d.name.into(),
                    is_default: d.is_default,
                })
                .collect::<Vec<_>>(),
        )));

        self.control_center.set_mic_volume(cc.audio.mic_volume);
        self.control_center.set_mic_muted(cc.audio.mic_muted);
        self.control_center
            .set_current_mic_name(cc.audio.current_mic_name.into());
        self.control_center.set_input_devices(ModelRc::new(VecModel::from(
            cc.audio
                .input_devices
                .into_iter()
                .map(|d| AudioDeviceUi {
                    id: d.id.into(),
                    name: d.name.into(),
                    is_default: d.is_default,
                })
                .collect::<Vec<_>>(),
        )));

        self.control_center
            .set_brightness(cc.display.brightness_percent as f32 / 100.0);
        self.control_center
            .set_brightness_supported(cc.display.brightness_supported);
        self.control_center
            .set_monitor_summary(cc.display.monitor_summary.into());
        self.control_center.set_has_battery(cc.display.has_battery);
        self.control_center
            .set_battery_percent(cc.display.battery_percent as i32);
        self.control_center.set_is_charging(cc.display.is_charging);

        self.push_notifications_to_ui(notif);
        self.refresh_calendar_ui();
    }

    fn push_notifications_to_ui(&self, notif: NotificationsSnapshot) {
        self.notifications_win
            .set_requires_sparse_msix(notif.requires_sparse_msix);
        self.notifications_win.set_status_hint(notif.status_hint.into());
        let mut flat = Vec::new();
        for group in notif.groups {
            for item in group.items {
                flat.push(NotificationUi {
                    id: item.id as i32,
                    app_name: item.app_name.into(),
                    title: item.title.into(),
                    body: item.body.into(),
                    time_label: item.time_label.into(),
                });
            }
        }
        self.notifications_win
            .set_items(ModelRc::new(VecModel::from(flat)));
    }

    pub fn refresh_calendar_ui(&self) {
        let y = *self.cal_year.lock();
        let m = *self.cal_month.lock();
        let view = build_calendar_month(y, m);
        self.calendar_win.set_month_title(view.title_ru.into());
        self.calendar_win.set_full_date(view.full_date_ru.into());
        let cells: Vec<CalendarCellUi> = view
            .cells
            .into_iter()
            .map(|c| CalendarCellUi {
                day: c.day as i32,
                in_current_month: c.in_current_month,
                is_today: c.is_today,
                is_weekend: c.is_weekend,
            })
            .collect();
        self.calendar_win.set_cells(ModelRc::new(VecModel::from(cells)));
    }

    fn sync_settings_to_ui(&self) {
        let s = self.settings.lock().clone();
        self.settings_win
            .set_panel_height_norm(((s.panel_height - 52.0) / 36.0).clamp(0.0, 1.0));
        self.settings_win
            .set_icon_size_norm(((s.icon_size - 32.0) / 32.0).clamp(0.0, 1.0));
        self.settings_win
            .set_icon_spacing_norm(((s.icon_spacing - 4.0) / 20.0).clamp(0.0, 1.0));
        self.settings_win.set_opacity_val(s.opacity);
        self.settings_win.set_blur_val(s.blur_intensity);
        self.settings_win.set_specular_val(s.specular_brightness);
        self.settings_win.set_accent_hex(s.accent_color_hex.clone().into());
        self.settings_win.set_theme_mode_idx(match s.theme_mode {
            ThemeMode::Auto => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
        });
        self.settings_win
            .set_anim_speed_norm(((s.animation_speed - 0.5) / 1.5).clamp(0.0, 1.0));
        self.settings_win
            .set_mag_intensity(s.magnification_intensity);
        self.settings_win.set_smoothness(s.transition_smoothness);
        self.settings_win.set_spring_enabled(s.spring_enabled);
        self.settings_win.set_window_effects(s.window_effects_enabled);

        self.settings_win.set_auto_hide(s.auto_hide);
        self.settings_win.set_position_idx(match s.position {
            DockPosition::Bottom => 0,
            DockPosition::Top => 1,
            DockPosition::Left => 2,
            DockPosition::Right => 3,
        });
        self.settings_win.set_panel_locked(s.panel_locked);
        self.settings_win.set_autostart(s.autostart);
        self.settings_win.set_multi_monitor(s.multi_monitor);
        self.settings_win
            .set_fullscreen_game_mode(s.fullscreen_game_mode);
        self.settings_win
            .set_hide_windows_taskbar(s.hide_windows_taskbar);
    }

    fn close_all_popups(&self) {
        let _ = self.control_center.hide();
        let _ = self.calendar_win.hide();
        let _ = self.notifications_win.hide();
        let _ = self.context_menu_win.hide();
    }

    fn wire_callbacks(
        self: &Rc<Self>,
        win_tx: mpsc::UnboundedSender<WindowChangeEvent>,
        _shell_tx: mpsc::UnboundedSender<ShellSystemEvent>,
    ) {
        // 1. Callbacks для каждого DockWindow
        for dw in &self.dock_windows {
            let me = Rc::clone(self);
            dw.on_hover_moved(move |x| {
                let s = me.settings.lock().clone();
                {
                    let mut dock = me.dock.lock();
                    dock.update_hover(Some(x), &s);
                }
                me.glass_state.update_cursor((x / 960.0).clamp(0.0, 1.0), 0.5);
                me.push_dock_model_to_ui();
            });

            let me = Rc::clone(self);
            dw.on_hover_exited(move || {
                let s = me.settings.lock().clone();
                me.dock.lock().update_hover(None, &s);
                me.push_dock_model_to_ui();
            });

            let me = Rc::clone(self);
            dw.on_item_clicked(move |idx| {
                me.close_all_popups();
                me.dock.lock().click_item(idx as usize);
                me.push_dock_model_to_ui();
            });

            let me = Rc::clone(self);
            dw.on_item_drag_reorder(move |from, to| {
                let mut s = me.settings.lock();
                me.dock.lock().reorder_pinned(from as usize, to as usize, &mut s);
                drop(s);
                me.refresh_dock_windows();
            });

            let me = Rc::clone(self);
            dw.on_item_right_clicked(move |idx, rel_x, rel_y| {
                me.close_all_popups();
                let dock = me.dock.lock();
                if let Some(item) = dock.items.get(idx as usize) {
                    me.context_menu_win.set_app_name(item.name.clone().into());
                    me.context_menu_win.set_is_pinned(item.is_pinned);
                    me.context_menu_win.set_is_running(item.is_running());
                    me.context_menu_win.set_target_index(idx);
                    if let Some(mon) = me.monitors.lock().first() {
                        let px_x = mon.x + (mon.width / 2) - 300 + rel_x as i32;
                        let px_y = mon.y + mon.height - 270 + (rel_y as i32).min(0);
                        position_slint_window_px(me.context_menu_win.window(), px_x, px_y, 224, 190);
                    }
                    let _ = me.context_menu_win.show();
                }
            });

            let me = Rc::clone(self);
            dw.on_toggle_control_center(move || {
                if me.control_center.window().is_visible() {
                    let _ = me.control_center.hide();
                } else {
                    me.close_all_popups();
                    me.refresh_system_panels();
                    if let Some(mon) = me.monitors.lock().iter().find(|m| m.is_primary).or_else(|| me.monitors.lock().first()) {
                        let x = mon.x + mon.width - 420;
                        let y = mon.y + mon.height - 680;
                        position_slint_window_px(me.control_center.window(), x, y, 396, 580);
                    }
                    let _ = me.control_center.show();
                }
            });

            let me = Rc::clone(self);
            dw.on_toggle_calendar(move || {
                if me.calendar_win.window().is_visible() {
                    let _ = me.calendar_win.hide();
                } else {
                    me.close_all_popups();
                    me.refresh_calendar_ui();
                    if let Some(mon) = me.monitors.lock().iter().find(|m| m.is_primary).or_else(|| me.monitors.lock().first()) {
                        let x = mon.x + mon.width - 344;
                        let y = mon.y + mon.height - 430;
                        position_slint_window_px(me.calendar_win.window(), x, y, 320, 330);
                    }
                    let _ = me.calendar_win.show();
                }
            });

            let me = Rc::clone(self);
            dw.on_toggle_notifications(move || {
                if me.notifications_win.window().is_visible() {
                    let _ = me.notifications_win.hide();
                } else {
                    me.close_all_popups();
                    let notif = get_notifications_snapshot();
                    me.push_notifications_to_ui(notif);
                    if let Some(mon) = me.monitors.lock().iter().find(|m| m.is_primary).or_else(|| me.monitors.lock().first()) {
                        let x = mon.x + mon.width - 404;
                        let y = mon.y + mon.height - 560;
                        position_slint_window_px(me.notifications_win.window(), x, y, 380, 460);
                    }
                    let _ = me.notifications_win.show();
                }
            });

            dw.on_open_tray_overflow(|| {
                toggle_windows_tray_overflow();
            });

            let me = Rc::clone(self);
            dw.on_open_settings(move || {
                me.close_all_popups();
                me.sync_settings_to_ui();
                let _ = me.settings_win.show();
            });
        }

        // 2. Context menu callbacks
        let me = Rc::clone(self);
        self.context_menu_win.on_action_launch(move |idx| {
            let _ = me.context_menu_win.hide();
            me.dock.lock().launch_new_instance(idx as usize);
        });
        let me = Rc::clone(self);
        self.context_menu_win.on_action_toggle_pin(move |idx| {
            let _ = me.context_menu_win.hide();
            let mut s = me.settings.lock();
            me.dock.lock().toggle_pin(idx as usize, &mut s);
            drop(s);
            me.refresh_dock_windows();
        });
        let me = Rc::clone(self);
        self.context_menu_win.on_action_minimize(move |idx| {
            let _ = me.context_menu_win.hide();
            me.dock.lock().minimize_item(idx as usize);
            let _ = win_tx.send(WindowChangeEvent::SnapshotNeeded);
        });
        let me = Rc::clone(self);
        self.context_menu_win.on_action_close_app(move |idx| {
            let _ = me.context_menu_win.hide();
            me.dock.lock().close_item_windows(idx as usize);
        });

        // 3. Control Center callbacks
        let me = Rc::clone(self);
        self.control_center.on_toggle_wifi(move |en| {
            let _ = set_wifi_enabled(en);
            me.refresh_system_panels();
        });
        let me = Rc::clone(self);
        self.control_center.on_connect_wifi(move |profile, ssid| {
            let _ = connect_wifi_profile(&profile, &ssid);
            me.refresh_system_panels();
        });
        let me = Rc::clone(self);
        self.control_center.on_toggle_bluetooth(move |en| {
            let _ = set_bluetooth_enabled(en);
            me.refresh_system_panels();
        });
        self.control_center.on_toggle_bt_device(|id| {
            toggle_bluetooth_device_connection(&id);
        });
        self.control_center.on_open_airplane_settings(|| {
            toggle_airplane_mode_settings();
        });
        self.control_center.on_open_night_light(|| {
            open_night_light_settings();
        });
        self.control_center.on_open_display_settings(|| {
            open_display_settings();
        });
        self.control_center.on_open_windows_settings(|| {
            open_windows_settings("ms-settings:");
        });
        self.control_center.on_volume_changed(|v| {
            let _ = set_master_volume(v);
        });
        let me = Rc::clone(self);
        self.control_center.on_toggle_mute(move || {
            let next = !me.control_center.get_master_muted();
            let _ = set_master_mute(next);
            me.refresh_system_panels();
        });
        let me = Rc::clone(self);
        self.control_center.on_select_output_device(move |id| {
            let _ = set_default_audio_device(&id);
            me.refresh_system_panels();
        });
        self.control_center.on_mic_volume_changed(|v| {
            let _ = set_mic_volume(v);
        });
        let me = Rc::clone(self);
        self.control_center.on_toggle_mic_mute(move || {
            let next = !me.control_center.get_mic_muted();
            let _ = set_mic_mute(next);
            me.refresh_system_panels();
        });
        let me = Rc::clone(self);
        self.control_center.on_select_input_device(move |id| {
            let _ = set_default_audio_device(&id);
            me.refresh_system_panels();
        });
        self.control_center.on_brightness_changed(|v| {
            let _ = set_display_brightness((v * 100.0).round() as u8);
        });
        let me = Rc::clone(self);
        self.control_center.on_refresh_requested(move || {
            me.refresh_system_panels();
        });
        let me = Rc::clone(self);
        self.control_center.on_close_panel(move || {
            let _ = me.control_center.hide();
        });

        // 4. Calendar callbacks
        let me = Rc::clone(self);
        self.calendar_win.on_prev_month(move || {
            let (ny, nm) = {
                let y = *me.cal_year.lock();
                let m = *me.cal_month.lock();
                shift_month(y, m, -1)
            };
            *me.cal_year.lock() = ny;
            *me.cal_month.lock() = nm;
            me.refresh_calendar_ui();
        });
        let me = Rc::clone(self);
        self.calendar_win.on_next_month(move || {
            let (ny, nm) = {
                let y = *me.cal_year.lock();
                let m = *me.cal_month.lock();
                shift_month(y, m, 1)
            };
            *me.cal_year.lock() = ny;
            *me.cal_month.lock() = nm;
            me.refresh_calendar_ui();
        });
        let me = Rc::clone(self);
        self.calendar_win.on_go_today(move || {
            let now = Local::now();
            *me.cal_year.lock() = now.year();
            *me.cal_month.lock() = now.month();
            me.refresh_calendar_ui();
        });

        // 5. Notifications callbacks
        let me = Rc::clone(self);
        self.notifications_win.on_dismiss_item(move |id| {
            dismiss_notification(id as u32);
            let snap = get_notifications_snapshot();
            me.push_notifications_to_ui(snap);
        });
        let me = Rc::clone(self);
        self.notifications_win.on_clear_all(move || {
            clear_all_notifications();
            let snap = get_notifications_snapshot();
            me.push_notifications_to_ui(snap);
        });
        self.notifications_win.on_open_windows_action_center(|| {
            open_windows_action_center();
        });
        self.notifications_win.on_open_notification_settings(|| {
            open_windows_settings("ms-settings:notifications");
        });
        let me = Rc::clone(self);
        self.notifications_win.on_close_panel(move || {
            let _ = me.notifications_win.hide();
        });

        // 6. Settings callbacks
        let me = Rc::clone(self);
        self.settings_win.on_settings_changed(move || {
            {
                let mut s = me.settings.lock();
                s.panel_height = 52.0 + me.settings_win.get_panel_height_norm() * 36.0;
                s.icon_size = 32.0 + me.settings_win.get_icon_size_norm() * 32.0;
                s.icon_spacing = 4.0 + me.settings_win.get_icon_spacing_norm() * 20.0;
                s.opacity = me.settings_win.get_opacity_val();
                s.blur_intensity = me.settings_win.get_blur_val();
                s.specular_brightness = me.settings_win.get_specular_val();
                s.accent_color_hex = me.settings_win.get_accent_hex().to_string();
                s.theme_mode = match me.settings_win.get_theme_mode_idx() {
                    1 => ThemeMode::Light,
                    2 => ThemeMode::Dark,
                    _ => ThemeMode::Auto,
                };
                s.animation_speed = 0.5 + me.settings_win.get_anim_speed_norm() * 1.5;
                s.magnification_intensity = me.settings_win.get_mag_intensity();
                s.transition_smoothness = me.settings_win.get_smoothness();
                s.spring_enabled = me.settings_win.get_spring_enabled();
                s.window_effects_enabled = me.settings_win.get_window_effects();

                s.auto_hide = me.settings_win.get_auto_hide();
                s.position = match me.settings_win.get_position_idx() {
                    1 => DockPosition::Top,
                    2 => DockPosition::Left,
                    3 => DockPosition::Right,
                    _ => DockPosition::Bottom,
                };
                s.panel_locked = me.settings_win.get_panel_locked();
                let prev_auto = s.autostart;
                s.autostart = me.settings_win.get_autostart();
                if prev_auto != s.autostart {
                    let _ = set_autostart_enabled(s.autostart);
                }
                s.multi_monitor = me.settings_win.get_multi_monitor();
                s.fullscreen_game_mode = me.settings_win.get_fullscreen_game_mode();
                let prev_hide = s.hide_windows_taskbar;
                s.hide_windows_taskbar = me.settings_win.get_hide_windows_taskbar();
                if prev_hide != s.hide_windows_taskbar {
                    if s.hide_windows_taskbar {
                        me.taskbar_guard.lock().enable_autohide();
                    } else {
                        me.taskbar_guard.lock().restore();
                    }
                }
                let _ = save_settings(&s);
            }
            me.apply_theme_to_slint();
            me.reposition_all_docks();
        });

        let me = Rc::clone(self);
        self.settings_win.on_restore_windows_taskbar(move || {
            me.taskbar_guard.lock().restore();
            me.settings.lock().hide_windows_taskbar = false;
            me.settings_win.set_hide_windows_taskbar(false);
        });

        let me = Rc::clone(self);
        self.settings_win.on_quit_application(move || {
            me.taskbar_guard.lock().restore();
            let _ = slint::quit_event_loop();
        });

        let me = Rc::clone(self);
        self.settings_win.on_close_settings(move || {
            let _ = me.settings_win.hide();
        });
    }

    pub fn reposition_all_docks(&self) {
        let monitors = self.monitors.lock().clone();
        let s = self.settings.lock().clone();
        for (idx, dw) in self.dock_windows.iter().enumerate() {
            if let Some(mon) = monitors.get(idx).or_else(|| monitors.first()) {
                position_dock_on_monitor(dw, mon, &s);
            }
        }
    }

    pub fn start_frame_and_event_timers(
        self: &Rc<Self>,
        mut win_rx: mpsc::UnboundedReceiver<WindowChangeEvent>,
        mut shell_rx: mpsc::UnboundedReceiver<ShellSystemEvent>,
    ) {
        // 1. Анимационный тикер (60 Гц только при активных spring-переходах; в простое спит)
        let anim_timer = slint::Timer::default();
        let me = Rc::clone(self);
        let last_tick = Arc::new(Mutex::new(Instant::now()));
        anim_timer.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
            let mut prev = last_tick.lock();
            let dt = prev.elapsed().as_secs_f32().clamp(0.001, 0.05);
            *prev = Instant::now();
            drop(prev);

            let s = me.settings.lock().clone();
            let active = me.dock.lock().step_animations(dt, &s);
            if active {
                me.push_dock_model_to_ui();
            }
        });
        std::mem::forget(anim_timer);

        // 2. Событийный диспетчер Win32 / Shell / Fullscreen (120 мс лёгкий дренаж каналов)
        let event_timer = slint::Timer::default();
        let me = Rc::clone(self);
        let mut last_clock_tick = Instant::now();
        event_timer.start(slint::TimerMode::Repeated, Duration::from_millis(120), move || {
            let mut need_window_refresh = false;
            while win_rx.try_recv().is_ok() {
                need_window_refresh = true;
            }
            if need_window_refresh {
                me.refresh_dock_windows();
            }

            let mut need_shell_refresh = false;
            while let Ok(ev) = shell_rx.try_recv() {
                match ev {
                    ShellSystemEvent::TaskbarRecreated => {
                        if me.settings.lock().hide_windows_taskbar {
                            me.taskbar_guard.lock().enable_autohide();
                        }
                        me.reposition_all_docks();
                    }
                    ShellSystemEvent::DisplayChanged => {
                        *me.monitors.lock() = enumerate_monitors();
                        me.reposition_all_docks();
                        need_shell_refresh = true;
                    }
                    ShellSystemEvent::ThemeOrSettingsChanged => {
                        me.apply_theme_to_slint();
                        need_shell_refresh = true;
                    }
                    ShellSystemEvent::PowerResumed | ShellSystemEvent::SessionUnlocked => {
                        me.reposition_all_docks();
                        need_window_refresh = true;
                        need_shell_refresh = true;
                    }
                    _ => {}
                }
            }

            // Игровой полноэкранный режим без снижения FPS
            let s = me.settings.lock().clone();
            if s.fullscreen_game_mode {
                let fs = is_fullscreen_game_or_app_active();
                for dw in &me.dock_windows {
                    dw.set_panel_visible(!fs && !s.auto_hide);
                    configure_dock_win32_window(dw.window(), fs);
                }
            }

            if need_shell_refresh || last_clock_tick.elapsed() >= Duration::from_secs(5) {
                last_clock_tick = Instant::now();
                me.refresh_system_panels();
            }
        });
        std::mem::forget(event_timer);
    }
}

fn position_dock_on_monitor(dw: &DockWindow, mon: &MonitorInfo, settings: &AppSettings) {
    let win_w = (mon.width - 32).min(1180).max(560);
    let win_h = (settings.panel_height as i32 + 54).max(110);
    let (x, y) = match settings.position {
        DockPosition::Top => (mon.x + (mon.width - win_w) / 2, mon.y + 6),
        DockPosition::Left => (mon.x + 8, mon.y + (mon.height - win_h) / 2),
        DockPosition::Right => (mon.x + mon.width - win_w - 8, mon.y + (mon.height - win_h) / 2),
        DockPosition::Bottom => (
            mon.x + (mon.width - win_w) / 2,
            mon.y + mon.height - win_h - 4,
        ),
    };
    position_slint_window_px(dw.window(), x, y, win_w, win_h);
}

fn resolve_is_dark(settings: &AppSettings) -> bool {
    match settings.theme_mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::Auto => read_system_dark_mode(),
    }
}

fn resolve_accent_rgb(settings: &AppSettings) -> [f32; 3] {
    if matches!(settings.theme_mode, ThemeMode::Auto) {
        return read_system_accent_rgb();
    }
    parse_hex_rgb(&settings.accent_color_hex)
}
