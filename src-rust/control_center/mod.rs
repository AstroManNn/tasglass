use crate::audio::{get_audio_snapshot, AudioSnapshot};
use crate::bluetooth::{get_bluetooth_snapshot, BluetoothSnapshot};
use crate::display::{get_display_and_power_snapshot, DisplayAndPowerSnapshot};
use crate::network::{get_network_snapshot, NetworkSnapshot};
use crate::windows_integration::MonitorInfo;

#[derive(Debug, Clone, Default)]
pub struct ControlCenterSnapshot {
    pub audio: AudioSnapshot,
    pub network: NetworkSnapshot,
    pub bluetooth: BluetoothSnapshot,
    pub display: DisplayAndPowerSnapshot,
}

impl ControlCenterSnapshot {
    pub fn collect(monitors: &[MonitorInfo]) -> Self {
        Self {
            audio: get_audio_snapshot(),
            network: get_network_snapshot(),
            bluetooth: get_bluetooth_snapshot(),
            display: get_display_and_power_snapshot(monitors),
        }
    }
}
