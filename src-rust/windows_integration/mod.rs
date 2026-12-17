use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: String,
    pub device_name: String,
    pub is_primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
    pub dpi_scale: f32,
}

#[derive(Debug, Clone)]
pub enum ShellSystemEvent {
    TaskbarRecreated,
    DisplayChanged,
    ThemeOrSettingsChanged,
    SessionLocked,
    SessionUnlocked,
    PowerResumed,
    PowerSuspended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalTaskbarState {
    pub was_autohide: bool,
}

/// Безопасный контроллер автоскрытия штатной панели задач Windows 11.
/// Не завершает explorer.exe и не модифицирует системные файлы.
pub struct TaskbarAutoHideGuard {
    original_state: Option<OriginalTaskbarState>,
    applied: bool,
}

impl TaskbarAutoHideGuard {
    pub fn new() -> Self {
        Self {
            original_state: None,
            applied: false,
        }
    }

    pub fn enable_autohide(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if self.original_state.is_none() {
                let was_autohide = query_taskbar_autohide_state();
                self.original_state = Some(OriginalTaskbarState { was_autohide });
            }
            if !self.applied {
                set_taskbar_autohide_state(true);
                self.applied = true;
            }
        }
    }

    pub fn restore(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if self.applied {
                if let Some(orig) = self.original_state {
                    set_taskbar_autohide_state(orig.was_autohide);
                }
                self.applied = false;
            }
        }
    }
}

impl Drop for TaskbarAutoHideGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(target_os = "windows")]
fn query_taskbar_autohide_state() -> bool {
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABS_AUTOHIDE, ABM_GETSTATE, APPBARDATA};
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        (state as u32 & ABS_AUTOHIDE) != 0
    }
}

#[cfg(target_os = "windows")]
fn set_taskbar_autohide_state(autohide: bool) {
    use windows::core::w;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, KEY_WRITE, REG_BINARY,
    };
    use windows::Win32::UI::Shell::{
        SHAppBarMessage, ABS_ALWAYSONTOP, ABS_AUTOHIDE, ABM_SETSTATE, APPBARDATA,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    unsafe {
        // 1. Попытка через официальный AppBar API
        let tray_hwnd = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: tray_hwnd,
            lParam: LPARAM(if autohide {
                ABS_AUTOHIDE as isize
            } else {
                ABS_ALWAYSONTOP as isize
            }),
            ..Default::default()
        };
        let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);

        // 2. Синхронизация флага автоскрытия в StuckRects3 (без убийства explorer.exe)
        let mut hkey = HKEY::default();
        let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3");
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ | KEY_WRITE, &mut hkey).is_ok() {
            let mut data = [0u8; 64];
            let mut size = data.len() as u32;
            let mut reg_type = REG_BINARY;
            if RegQueryValueExW(
                hkey,
                w!("Settings"),
                None,
                Some(&mut reg_type.0),
                Some(data.as_mut_ptr()),
                Some(&mut size),
            )
            .is_ok()
                && size as usize >= 12
            {
                data[8] = if autohide { 0x03 } else { 0x02 };
                let _ = RegSetValueExW(hkey, w!("Settings"), 0, REG_BINARY, Some(&data[..size as usize]));
            }
            let _ = RegCloseKey(hkey);
        }

        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("TraySettings").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            250,
            None,
        );
    }
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
        use windows::Win32::Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
        };
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

        const MONITORINFOF_PRIMARY: u32 = 1;

        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
                let mut dpi_x: u32 = 96;
                let mut dpi_y: u32 = 96;
                let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
                let scale = (dpi_x as f32 / 96.0).max(1.0);

                let end = info
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szDevice.len());
                let device_name = String::from_utf16_lossy(&info.szDevice[..end]);
                let rc = info.monitorInfo.rcMonitor;
                let work = info.monitorInfo.rcWork;

                list.push(MonitorInfo {
                    id: format!("mon_{}", list.len()),
                    device_name,
                    is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
                    x: rc.left,
                    y: rc.top,
                    width: rc.right - rc.left,
                    height: rc.bottom - rc.top,
                    work_x: work.left,
                    work_y: work.top,
                    work_width: work.right - work.left,
                    work_height: work.bottom - work.top,
                    dpi_scale: scale,
                });
            }
            BOOL(1)
        }

        let mut monitors = Vec::<MonitorInfo>::new();
        unsafe {
            let ptr = &mut monitors as *mut Vec<MonitorInfo>;
            let _ = EnumDisplayMonitors(HDC::default(), None, Some(enum_proc), LPARAM(ptr as isize));
        }
        if !monitors.is_empty() {
            return monitors;
        }
    }

    vec![MonitorInfo {
        id: "mon_0".to_string(),
        device_name: "DISPLAY1".to_string(),
        is_primary: true,
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        work_x: 0,
        work_y: 0,
        work_width: 1920,
        work_height: 1032,
        dpi_scale: 1.0,
    }]
}

/// Проверяет, запущена ли полноэкранная игра или полноэкранное D3D/видео-приложение.
pub fn is_fullscreen_game_or_app_active() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetWindowRect, IsWindowVisible,
        };

        unsafe {
            if let Ok(state) = SHQueryUserNotificationState() {
                if state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_BUSY
                    || state == QUNS_PRESENTATION_MODE
                {
                    return true;
                }
            }

            let fg = GetForegroundWindow();
            if fg.0.is_null() || !IsWindowVisible(fg).as_bool() {
                return false;
            }
            let mut cls = [0u16; 128];
            let len = GetClassNameW(fg, &mut cls);
            let cls_name = String::from_utf16_lossy(&cls[..len as usize]);
            if matches!(
                cls_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }

            let mut win_rect = RECT::default();
            if GetWindowRect(fg, &mut win_rect).is_ok() {
                let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let m = mi.rcMonitor;
                    return win_rect.left <= m.left
                        && win_rect.top <= m.top
                        && win_rect.right >= m.right
                        && win_rect.bottom >= m.bottom;
                }
            }
        }
    }
    false
}

/// Настраивает Slint окно как безрамочную панель Dock (не попадает в Alt+Tab, поверх всех окон).
pub fn configure_dock_win32_window(window: &slint::Window, click_through: bool) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        };

        if let Ok(handle) = window.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                let hwnd = HWND(win32.hwnd.get() as _);
                unsafe {
                    let mut ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                    ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0;
                    if click_through {
                        ex_style |= WS_EX_TRANSPARENT.0;
                    } else {
                        ex_style &= !WS_EX_TRANSPARENT.0;
                    }
                    let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style as isize);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, click_through);
    }
}

pub fn position_slint_window_px(window: &slint::Window, x: i32, y: i32, width: i32, height: i32) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE};

        if let Ok(handle) = window.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                let hwnd = HWND(win32.hwnd.get() as _);
                unsafe {
                    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
                }
                return;
            }
        }
    }
    window.set_position(slint::PhysicalPosition::new(x, y));
    window.set_size(slint::PhysicalSize::new(
        width.max(100) as u32,
        height.max(40) as u32,
    ));
}

pub fn read_system_dark_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
            REG_DWORD,
        };
        unsafe {
            let mut hkey = HKEY::default();
            let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_READ, &mut hkey).is_ok() {
                let mut val: u32 = 0;
                let mut size = std::mem::size_of::<u32>() as u32;
                let mut ty = REG_DWORD;
                let ok = RegQueryValueExW(
                    hkey,
                    w!("AppsUseLightTheme"),
                    None,
                    Some(&mut ty.0),
                    Some(&mut val as *mut u32 as *mut u8),
                    Some(&mut size),
                )
                .is_ok();
                let _ = RegCloseKey(hkey);
                if ok {
                    return val == 0;
                }
            }
        }
    }
    true
}

pub fn read_system_accent_rgb() -> [f32; 3] {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::BOOL;
        use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
        unsafe {
            let mut color: u32 = 0;
            let mut opaque = BOOL(0);
            if DwmGetColorizationColor(&mut color, &mut opaque).is_ok() {
                let r = ((color >> 16) & 0xFF) as f32 / 255.0;
                let g = ((color >> 8) & 0xFF) as f32 / 255.0;
                let b = (color & 0xFF) as f32 / 255.0;
                return [r, g, b];
            }
        }
    }
    [0.24, 0.55, 0.98]
}

pub fn set_autostart_enabled(enabled: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_WRITE, REG_SZ,
        };
        let exe_path = std::env::current_exe()?;
        let quoted = format!("\"{}\"", exe_path.display());
        let wide: Vec<u16> = HSTRING::from(quoted).as_wide().iter().copied().chain(Some(0)).collect();
        unsafe {
            let mut hkey = HKEY::default();
            let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
            RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_WRITE, &mut hkey)?;
            let res = if enabled {
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                RegSetValueExW(hkey, w!("LiquidGlassTaskbar"), 0, REG_SZ, Some(bytes))
            } else {
                let _ = RegDeleteValueW(hkey, w!("LiquidGlassTaskbar"));
                Ok(())
            };
            let _ = RegCloseKey(hkey);
            res?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
    }
    Ok(())
}

pub fn open_windows_settings(uri: &str) {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let h_uri = HSTRING::from(uri);
        unsafe {
            let _ = ShellExecuteW(None, w!("open"), &h_uri, None, None, SW_SHOWNORMAL);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = uri;
    }
}

/// Открывает стандартное меню скрытых значков фоновых программ Windows 11.
pub fn toggle_windows_tray_overflow() {
    #[cfg(target_os = "windows")]
    {
        use windows::core::w;
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
            VK_B, VK_LWIN, VK_RETURN,
        };
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_COMMAND};

        unsafe {
            // Сочетание Win+B фокусирует область трея Windows; нативный вызов без инъекции DLL.
            let tray = FindWindowW(w!("NotifyIconOverflowWindow"), None).unwrap_or_default();
            if !tray.0.is_null() {
                let _ = PostMessageW(tray, WM_COMMAND, WPARAM(0), LPARAM(0));
            }
            let make_key = |vk: VIRTUAL_KEY, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                        ..Default::default()
                    },
                },
            };
            let inputs = [
                make_key(VK_LWIN, false),
                make_key(VK_B, false),
                make_key(VK_B, true),
                make_key(VK_LWIN, true),
                make_key(VK_RETURN, false),
                make_key(VK_RETURN, true),
            ];
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

/// Запускает фоновое окно-наблюдатель за событиями Explorer, дисплеев, питания и блокировки сессии.
pub fn spawn_shell_event_watcher(tx: mpsc::UnboundedSender<ShellSystemEvent>) {
    #[cfg(target_os = "windows")]
    std::thread::spawn(move || {
        use std::sync::OnceLock;
        use windows::core::w;
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::System::RemoteDesktop::{
            WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
            RegisterWindowMessageW, TranslateMessage, MSG, PBT_APMPOWERSTATUSCHANGE,
            PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, WM_DISPLAYCHANGE, WM_POWERBROADCAST,
            WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_LOCK,
            WTS_SESSION_UNLOCK,
        };

        static TX_SLOT: OnceLock<mpsc::UnboundedSender<ShellSystemEvent>> = OnceLock::new();
        static TASKBAR_CREATED_MSG: OnceLock<u32> = OnceLock::new();
        let _ = TX_SLOT.set(tx);

        unsafe extern "system" fn wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if let Some(tx) = TX_SLOT.get() {
                if TASKBAR_CREATED_MSG.get().copied() == Some(msg) && msg != 0 {
                    let _ = tx.send(ShellSystemEvent::TaskbarRecreated);
                } else {
                    match msg {
                        WM_DISPLAYCHANGE => {
                            let _ = tx.send(ShellSystemEvent::DisplayChanged);
                        }
                        WM_SETTINGCHANGE => {
                            let _ = tx.send(ShellSystemEvent::ThemeOrSettingsChanged);
                        }
                        WM_POWERBROADCAST => match wparam.0 as u32 {
                            PBT_APMRESUMEAUTOMATIC => {
                                let _ = tx.send(ShellSystemEvent::PowerResumed);
                            }
                            PBT_APMSUSPEND => {
                                let _ = tx.send(ShellSystemEvent::PowerSuspended);
                            }
                            PBT_APMPOWERSTATUSCHANGE => {
                                let _ = tx.send(ShellSystemEvent::ThemeOrSettingsChanged);
                            }
                            _ => {}
                        },
                        WM_WTSSESSION_CHANGE => match wparam.0 as u32 {
                            WTS_SESSION_LOCK => {
                                let _ = tx.send(ShellSystemEvent::SessionLocked);
                            }
                            WTS_SESSION_UNLOCK => {
                                let _ = tx.send(ShellSystemEvent::SessionUnlocked);
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        unsafe {
            let tc_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
            let _ = TASKBAR_CREATED_MSG.set(tc_msg);
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls_name = w!("LiquidGlassShellWatcher");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls_name,
                ..Default::default()
            };
            RegisterClassW(&wc);
            if let Ok(hwnd) = CreateWindowExW(
                Default::default(),
                cls_name,
                w!("LiquidGlassShellWatcher"),
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            ) {
                let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    });

    #[cfg(not(target_os = "windows"))]
    {
        let _ = tx;
    }
}
