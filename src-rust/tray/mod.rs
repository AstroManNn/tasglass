use crate::audio::AudioSnapshot;
use crate::bluetooth::BluetoothSnapshot;
use crate::calendar::format_tray_clock;
use crate::display::DisplayAndPowerSnapshot;
use crate::network::NetworkSnapshot;
use crate::notifications::NotificationsSnapshot;

#[derive(Debug, Clone)]
pub struct TrayState {
    pub time_text: String,
    pub date_text: String,
    pub wifi_connected: bool,
    pub wifi_label: String,
    pub bt_enabled: bool,
    pub volume_percent: u8,
    pub is_muted: bool,
    pub has_battery: bool,
    pub battery_percent: u8,
    pub is_charging: bool,
    pub unread_notifications: usize,
}

impl TrayState {
    pub fn from_snapshots(
        audio: &AudioSnapshot,
        net: &NetworkSnapshot,
        bt: &BluetoothSnapshot,
        disp: &DisplayAndPowerSnapshot,
        notif: &NotificationsSnapshot,
    ) -> Self {
        let (time_text, date_text) = format_tray_clock();
        Self {
            time_text,
            date_text,
            wifi_connected: net.wifi_enabled && !net.current_ssid.is_empty(),
            wifi_label: if !net.wifi_enabled {
                "Wi-Fi выкл.".to_string()
            } else if net.current_ssid.is_empty() {
                "Не подключено".to_string()
            } else {
                net.current_ssid.clone()
            },
            bt_enabled: bt.enabled,
            volume_percent: (audio.output_volume * 100.0).round() as u8,
            is_muted: audio.output_muted,
            has_battery: disp.has_battery,
            battery_percent: disp.battery_percent,
            is_charging: disp.is_charging,
            unread_notifications: notif.total_count,
        }
    }
}
