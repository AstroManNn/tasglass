use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_connected: bool,
    pub kind_label: String,
}

#[derive(Debug, Clone, Default)]
pub struct BluetoothSnapshot {
    pub available: bool,
    pub enabled: bool,
    pub devices: Vec<BluetoothDeviceInfo>,
}

pub fn get_bluetooth_snapshot() -> BluetoothSnapshot {
    #[cfg(target_os = "windows")]
    {
        return read_bluetooth_snapshot_winrt();
    }
    #[cfg(not(target_os = "windows"))]
    {
        BluetoothSnapshot::default()
    }
}

pub fn set_bluetooth_enabled(enabled: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::Devices::Radios::{Radio, RadioKind, RadioState};
        let radios = Radio::GetRadiosAsync()?.get()?;
        for i in 0..radios.Size()? {
            let radio = radios.GetAt(i)?;
            if radio.Kind()? == RadioKind::Bluetooth {
                let target = if enabled {
                    RadioState::On
                } else {
                    RadioState::Off
                };
                let _ = radio.SetStateAsync(target)?.get()?;
            }
        }
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        Ok(())
    }
}

pub fn toggle_bluetooth_device_connection(device_id: &str) {
    // В Windows 11 прямое переподключение классических аудиопрофилей (A2DP/HFP) из стороннего
    // процесса без системного брокера ограничено WinRT политиками — открываем системный раздел Bluetooth,
    // либо инициируем WinRT GATT/Socket-подключение, если поддерживается профилем.
    let _ = device_id;
    crate::windows_integration::open_windows_settings("ms-settings:bluetooth");
}

#[cfg(target_os = "windows")]
fn read_bluetooth_snapshot_winrt() -> BluetoothSnapshot {
    use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};
    use windows::Devices::Enumeration::DeviceInformation;
    use windows::Devices::Radios::{Radio, RadioKind, RadioState};

    let mut snap = BluetoothSnapshot::default();

    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(radios) = op.get() {
            for i in 0..radios.Size().unwrap_or(0) {
                if let Ok(radio) = radios.GetAt(i) {
                    if radio.Kind().ok() == Some(RadioKind::Bluetooth) {
                        snap.available = true;
                        snap.enabled = radio.State().ok() == Some(RadioState::On);
                    }
                }
            }
        }
    }

    if !snap.enabled {
        return snap;
    }

    if let Ok(selector) = BluetoothDevice::GetDeviceSelectorFromPairingState(true) {
        if let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&selector) {
            if let Ok(list) = op.get() {
                for i in 0..list.Size().unwrap_or(0) {
                    if let Ok(info) = list.GetAt(i) {
                        let id = info.Id().map(|s| s.to_string()).unwrap_or_default();
                        let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
                        if name.is_empty() {
                            continue;
                        }
                        let mut is_connected = false;
                        if let Ok(bt_op) = BluetoothDevice::FromIdAsync(&info.Id().unwrap()) {
                            if let Ok(bt_dev) = bt_op.get() {
                                is_connected = bt_dev.ConnectionStatus().ok()
                                    == Some(BluetoothConnectionStatus::Connected);
                            }
                        }
                        snap.devices.push(BluetoothDeviceInfo {
                            id,
                            name,
                            is_connected,
                            kind_label: if is_connected {
                                "Подключено".to_string()
                            } else {
                                "Сопряжено".to_string()
                            },
                        });
                    }
                }
            }
        }
    }

    snap.devices.sort_by(|a, b| b.is_connected.cmp(&a.is_connected));
    snap
}
