use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiNetworkInfo {
    pub ssid: String,
    pub signal_percent: u8,
    pub is_connected: bool,
    pub is_secured: bool,
    pub profile_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct NetworkSnapshot {
    pub wifi_enabled: bool,
    pub wifi_available: bool,
    pub current_ssid: String,
    pub signal_percent: u8,
    pub networks: Vec<WifiNetworkInfo>,
    pub airplane_mode: bool,
}

pub fn get_network_snapshot() -> NetworkSnapshot {
    #[cfg(target_os = "windows")]
    {
        return read_network_snapshot_win32();
    }
    #[cfg(not(target_os = "windows"))]
    {
        NetworkSnapshot::default()
    }
}

pub fn set_wifi_enabled(enabled: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::Devices::Radios::{Radio, RadioKind, RadioState};
        let radios = Radio::GetRadiosAsync()?.get()?;
        for i in 0..radios.Size()? {
            let radio = radios.GetAt(i)?;
            if radio.Kind()? == RadioKind::WiFi {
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

pub fn connect_wifi_profile(profile_name: &str, ssid: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        if profile_name.is_empty() {
            // Если профиль ещё не сохранён в Windows — открываем нативный ввод пароля / настроек Wi-Fi
            crate::windows_integration::open_windows_settings("ms-settings:network-wifi");
            return Ok(());
        }
        use windows::core::HSTRING;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::NetworkManagement::WiFi::{
            wlan_connection_mode_profile, WlanCloseHandle, WlanConnect, WlanEnumInterfaces,
            WlanFreeMemory, WlanOpenHandle, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
        };
        unsafe {
            let mut negotiated: u32 = 0;
            let mut handle = HANDLE::default();
            if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 {
                return Err(anyhow::anyhow!("Не удалось открыть WLAN API"));
            }
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(handle, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
                let count = (*list_ptr).dwNumberOfItems;
                if count > 0 {
                    let iface_guid = (*list_ptr).InterfaceInfo[0].InterfaceGuid;
                    let h_profile = HSTRING::from(profile_name);
                    let params = WLAN_CONNECTION_PARAMETERS {
                        wlanConnectionMode: wlan_connection_mode_profile,
                        strProfile: windows::core::PCWSTR(h_profile.as_ptr()),
                        pDot11Ssid: std::ptr::null_mut(),
                        pDesiredBssidList: std::ptr::null_mut(),
                        dot11BssType: windows::Win32::NetworkManagement::WiFi::dot11_BSS_type_infrastructure,
                        dwFlags: 0,
                    };
                    let res = WlanConnect(handle, &iface_guid, &params, None);
                    if res != 0 {
                        crate::windows_integration::open_windows_settings("ms-settings:network-wifi");
                    }
                }
                WlanFreeMemory(list_ptr as *mut _);
            }
            let _ = WlanCloseHandle(handle, None);
        }
        let _ = ssid;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (profile_name, ssid);
        Ok(())
    }
}

pub fn toggle_airplane_mode_settings() {
    crate::windows_integration::open_windows_settings("ms-settings:network-airplanemode");
}

#[cfg(target_os = "windows")]
fn read_network_snapshot_win32() -> NetworkSnapshot {
    use windows::Devices::Radios::{Radio, RadioKind, RadioState};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WiFi::{
        wlan_interface_state_connected, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
        WlanGetAvailableNetworkList, WlanOpenHandle, WLAN_AVAILABLE_NETWORK_LIST,
        WLAN_INTERFACE_INFO_LIST,
    };

    let mut snap = NetworkSnapshot::default();

    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(radios) = op.get() {
            for i in 0..radios.Size().unwrap_or(0) {
                if let Ok(radio) = radios.GetAt(i) {
                    if radio.Kind().ok() == Some(RadioKind::WiFi) {
                        snap.wifi_available = true;
                        snap.wifi_enabled = radio.State().ok() == Some(RadioState::On);
                    }
                }
            }
        }
    }

    // Проверка системного флага режима полёта из реестра
    snap.airplane_mode = read_airplane_mode_flag();

    unsafe {
        let mut negotiated: u32 = 0;
        let mut handle = HANDLE::default();
        if WlanOpenHandle(2, None, &mut negotiated, &mut handle) == 0 {
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(handle, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
                let count = (*list_ptr).dwNumberOfItems;
                if count > 0 {
                    snap.wifi_available = true;
                    let iface = &(*list_ptr).InterfaceInfo[0];
                    let iface_connected = iface.isState == wlan_interface_state_connected;

                    let mut avail_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
                    if WlanGetAvailableNetworkList(
                        handle,
                        &iface.InterfaceGuid,
                        0,
                        None,
                        &mut avail_ptr,
                    ) == 0
                        && !avail_ptr.is_null()
                    {
                        let n = (*avail_ptr).dwNumberOfItems as usize;
                        let slice = std::slice::from_raw_parts(
                            (*avail_ptr).Network.as_ptr(),
                            n,
                        );
                        for net in slice {
                            let len = net.dot11Ssid.uSSIDLength as usize;
                            let ssid = String::from_utf8_lossy(
                                &net.dot11Ssid.ucSSID[..len.min(32)],
                            )
                            .trim()
                            .to_string();
                            if ssid.is_empty() {
                                continue;
                            }
                            let is_connected = iface_connected && (net.dwFlags & 1) != 0;
                            let signal = net.wlanSignalQuality.min(100) as u8;
                            let profile_end = net
                                .strProfileName
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(net.strProfileName.len());
                            let profile_name =
                                String::from_utf16_lossy(&net.strProfileName[..profile_end]);

                            if is_connected {
                                snap.current_ssid = ssid.clone();
                                snap.signal_percent = signal;
                                snap.wifi_enabled = true;
                            }
                            if !snap.networks.iter().any(|existing| existing.ssid == ssid) {
                                snap.networks.push(WifiNetworkInfo {
                                    ssid,
                                    signal_percent: signal,
                                    is_connected,
                                    is_secured: net.bSecurityEnabled.as_bool(),
                                    profile_name,
                                });
                            }
                        }
                        WlanFreeMemory(avail_ptr as *mut _);
                    }
                }
                WlanFreeMemory(list_ptr as *mut _);
            }
            let _ = WlanCloseHandle(handle, None);
        }
    }

    snap.networks.sort_by(|a, b| {
        b.is_connected
            .cmp(&a.is_connected)
            .then(b.signal_percent.cmp(&a.signal_percent))
    });
    snap
}

#[cfg(target_os = "windows")]
fn read_airplane_mode_flag() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD,
    };
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = w!(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState");
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, 0, KEY_READ, &mut hkey).is_ok() {
            let mut val: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut ty = REG_DWORD;
            let ok = RegQueryValueExW(
                hkey,
                None,
                None,
                Some(&mut ty.0),
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                return val == 1;
            }
        }
    }
    false
}
