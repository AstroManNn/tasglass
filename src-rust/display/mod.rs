use crate::windows_integration::MonitorInfo;

#[derive(Debug, Clone, Default)]
pub struct DisplayAndPowerSnapshot {
    pub brightness_percent: u8,
    pub brightness_supported: bool,
    pub night_light_enabled: bool,
    pub monitor_summary: String,
    pub has_battery: bool,
    pub battery_percent: u8,
    pub is_charging: bool,
}

pub fn get_display_and_power_snapshot(monitors: &[MonitorInfo]) -> DisplayAndPowerSnapshot {
    let monitor_summary = if monitors.is_empty() {
        "Основной дисплей".to_string()
    } else if monitors.len() == 1 {
        let m = &monitors[0];
        format!("1 монитор ({}×{})", m.width, m.height)
    } else {
        format!("{} монитора подключено", monitors.len())
    };

    let (has_battery, battery_percent, is_charging) = read_battery_status();
    let (brightness_supported, brightness_percent) = read_brightness();

    DisplayAndPowerSnapshot {
        brightness_percent,
        brightness_supported,
        night_light_enabled: read_night_light_state_best_effort(),
        monitor_summary,
        has_battery,
        battery_percent,
        is_charging,
    }
}

pub fn set_display_brightness(percent: u8) -> anyhow::Result<()> {
    let clamped = percent.clamp(5, 100);
    #[cfg(target_os = "windows")]
    {
        // 1. Сначала пробуем WMI (встроенные дисплеи ноутбуков)
        if set_wmi_brightness(clamped).is_ok() {
            return Ok(());
        }
        // 2. Затем пробуем DDC/CI через DXVA2 (внешние мониторы)
        if set_dxva2_brightness(clamped).is_ok() {
            return Ok(());
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = clamped;
    }
    Ok(())
}

pub fn open_night_light_settings() {
    crate::windows_integration::open_windows_settings("ms-settings:nightlight");
}

pub fn open_display_settings() {
    crate::windows_integration::open_windows_settings("ms-settings:display");
}

fn read_battery_status() -> (bool, u8, bool) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        unsafe {
            let mut sps = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut sps).is_ok() {
                let no_battery = (sps.BatteryFlag & 128) != 0 || sps.BatteryLifePercent == 255;
                if no_battery {
                    return (false, 100, true);
                }
                let is_charging = sps.ACLineStatus == 1 || (sps.BatteryFlag & 8) != 0;
                return (true, sps.BatteryLifePercent.min(100), is_charging);
            }
        }
    }
    (false, 100, true)
}

fn read_brightness() -> (bool, u8) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(val) = get_wmi_brightness() {
            return (true, val);
        }
        if let Ok(val) = get_dxva2_brightness() {
            return (true, val);
        }
    }
    (true, 80)
}

fn read_night_light_state_best_effort() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
            REG_BINARY,
        };
        unsafe {
            let mut hkey = HKEY::default();
            let subkey = w!(
                r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
            );
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_ok() {
                let mut buf = [0u8; 64];
                let mut size = buf.len() as u32;
                let mut ty = REG_BINARY;
                let ok = RegQueryValueExW(
                    hkey,
                    w!("Data"),
                    None,
                    Some(&mut ty.0),
                    Some(buf.as_mut_ptr()),
                    Some(&mut size),
                )
                .is_ok();
                let _ = RegCloseKey(hkey);
                if ok && size as usize > 24 {
                    return buf[23] == 0x10 && buf[24] == 0x00;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn get_dxva2_brightness() -> anyhow::Result<u8> {
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Dxva2::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR,
    };
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    unsafe extern "system" fn cb(hmon: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam.0 as *mut Option<u8>);
        if out.is_some() {
            return BOOL(0);
        }
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_ok() && count > 0 {
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_ok() {
                let mut min = 0;
                let mut cur = 0;
                let mut max = 100;
                if GetMonitorBrightness(mons[0].hPhysicalMonitor, &mut min, &mut cur, &mut max).as_bool()
                    && max > min
                {
                    let pct = (((cur - min) as f32 / (max - min) as f32) * 100.0).round() as u8;
                    *out = Some(pct.min(100));
                }
                let _ = DestroyPhysicalMonitors(&mons);
            }
        }
        BOOL(1)
    }

    let mut found: Option<u8> = None;
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(cb),
            LPARAM(&mut found as *mut _ as isize),
        );
    }
    found.ok_or_else(|| anyhow::anyhow!("DDC/CI яркость недоступна"))
}

#[cfg(target_os = "windows")]
fn set_dxva2_brightness(percent: u8) -> anyhow::Result<()> {
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Dxva2::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    struct Req {
        percent: u8,
        any_ok: bool,
    }

    unsafe extern "system" fn cb(hmon: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
        let req = &mut *(lparam.0 as *mut Req);
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_ok() && count > 0 {
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_ok() {
                for pm in &mons {
                    let mut min = 0;
                    let mut cur = 0;
                    let mut max = 100;
                    if GetMonitorBrightness(pm.hPhysicalMonitor, &mut min, &mut cur, &mut max).as_bool()
                        && max > min
                    {
                        let target = min
                            + (((max - min) as f32) * (req.percent as f32 / 100.0)).round() as u32;
                        if SetMonitorBrightness(pm.hPhysicalMonitor, target).as_bool() {
                            req.any_ok = true;
                        }
                    }
                }
                let _ = DestroyPhysicalMonitors(&mons);
            }
        }
        BOOL(1)
    }

    let mut req = Req {
        percent,
        any_ok: false,
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(cb),
            LPARAM(&mut req as *mut _ as isize),
        );
    }
    if req.any_ok {
        Ok(())
    } else {
        Err(anyhow::anyhow!("DDC/CI установка яркости не поддерживается"))
    }
}

#[cfg(target_os = "windows")]
fn get_wmi_brightness() -> anyhow::Result<u8> {
    use windows::core::{w, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{
        IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = locator.ConnectServer(
            &BSTR::from(r"ROOT\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        let _ = CoSetProxyBlanket(
            &svc,
            10, // RPC_C_AUTHN_WINNT
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
        let enumerator = svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut objs = [None];
        let mut returned = 0;
        let _ = enumerator.Next(-1, &mut objs, &mut returned);
        if returned > 0 {
            if let Some(obj) = &objs[0] {
                let mut var = VARIANT::default();
                let mut cim = 0;
                if obj.Get(w!("CurrentBrightness"), 0, &mut var, Some(&mut cim), None).is_ok() {
                    let val = u8::try_from(&var).unwrap_or(80);
                    return Ok(val.min(100));
                }
            }
        }
    }
    Err(anyhow::anyhow!("WmiMonitorBrightness недоступен"))
}

#[cfg(target_os = "windows")]
fn set_wmi_brightness(percent: u8) -> anyhow::Result<()> {
    // Используем системный WMI-вызов без блокировки UI
    use windows::core::{w, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{
        IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = locator.ConnectServer(
            &BSTR::from(r"ROOT\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        let _ = CoSetProxyBlanket(
            &svc,
            10,
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
        let enumerator = svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT __PATH FROM WmiMonitorBrightnessMethods"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut objs = [None];
        let mut returned = 0;
        let _ = enumerator.Next(-1, &mut objs, &mut returned);
        if returned > 0 {
            if let Some(obj) = &objs[0] {
                let mut path_var = VARIANT::default();
                let mut cim = 0;
                obj.Get(w!("__PATH"), 0, &mut path_var, Some(&mut cim), None)?;
                let obj_path = BSTR::try_from(&path_var)?;

                let class_obj = svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, None, None)?;
                let in_params_cls = class_obj.GetMethod(w!("WmiSetBrightness"), 0, None, None)?;
                let in_params = in_params_cls.SpawnInstance(0)?;
                let timeout_v = VARIANT::from(1u32);
                let bright_v = VARIANT::from(percent);
                in_params.Put(w!("Timeout"), 0, &timeout_v, 0)?;
                in_params.Put(w!("Brightness"), 0, &bright_v, 0)?;
                svc.ExecMethod(&obj_path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &in_params, None)?;
                return Ok(());
            }
        }
    }
    Err(anyhow::anyhow!("WmiSetBrightness недоступен"))
}
