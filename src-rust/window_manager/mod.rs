use std::collections::HashMap;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct ManagedWindow {
    pub hwnd: isize,
    pub title: String,
    pub exe_path: String,
    pub app_id: String,
    pub is_minimized: bool,
    pub is_focused: bool,
}

#[derive(Debug, Clone)]
pub struct IconBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub enum WindowChangeEvent {
    SnapshotNeeded,
}

#[derive(Default)]
pub struct IconCache {
    by_app: HashMap<String, IconBitmap>,
}

impl IconCache {
    pub fn get_or_extract(&mut self, app_id: &str, hwnd: isize, exe_path: &str) -> Option<&IconBitmap> {
        if !self.by_app.contains_key(app_id) {
            if let Some(bmp) = extract_window_or_exe_icon(hwnd, exe_path) {
                self.by_app.insert(app_id.to_string(), bmp);
            }
        }
        self.by_app.get(app_id)
    }
}

pub fn enumerate_visible_windows() -> Vec<ManagedWindow> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow,
            GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
            IsIconic, IsWindowVisible, GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        };

        struct Ctx {
            fg: HWND,
            self_pid: u32,
            out: Vec<ManagedWindow>,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == ctx.self_pid || pid == 0 {
                return BOOL(1);
            }

            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }

            let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
            if !owner.0.is_null() && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }
            if GetAncestor(hwnd, GA_ROOTOWNER) != hwnd && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }

            // Игнорируем скрытые UWP-окна на соседних виртуальных рабочих столах
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return BOOL(1);
            }

            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return BOOL(1);
            }
            let mut title_buf = vec![0u16; (title_len + 1) as usize];
            let read = GetWindowTextW(hwnd, &mut title_buf);
            let title = String::from_utf16_lossy(&title_buf[..read as usize]);

            let mut cls_buf = [0u16; 128];
            let cls_len = GetClassNameW(hwnd, &mut cls_buf);
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Windows.UI.Core.CoreWindow"
            ) {
                return BOOL(1);
            }

            let mut exe_path = String::new();
            if let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path_buf = [0u16; 1024];
                let mut len = path_buf.len() as u32;
                if QueryFullProcessImageNameW(
                    proc_handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                {
                    exe_path = String::from_utf16_lossy(&path_buf[..len as usize]);
                }
                let _ = windows::Win32::Foundation::CloseHandle(proc_handle);
            }

            let app_id = if exe_path.is_empty() {
                format!("hwnd_{}", hwnd.0 as isize)
            } else {
                exe_path.to_lowercase()
            };

            ctx.out.push(ManagedWindow {
                hwnd: hwnd.0 as isize,
                title,
                exe_path,
                app_id,
                is_minimized: IsIconic(hwnd).as_bool(),
                is_focused: hwnd == ctx.fg,
            });

            BOOL(1)
        }

        let mut ctx = Ctx {
            fg: unsafe { GetForegroundWindow() },
            self_pid: std::process::id(),
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        return ctx.out;
    }

    Vec::new()
}

pub fn focus_or_toggle_window(hwnd_val: isize) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow,
            ShowWindowAsync, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
        };

        let hwnd = HWND(hwnd_val as _);
        unsafe {
            let fg = GetForegroundWindow();
            if fg == hwnd && !IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                return;
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindowAsync(hwnd, SW_SHOW);
            }

            let fg_thread = GetWindowThreadProcessId(fg, None);
            let cur_thread = GetCurrentThreadId();
            let attached = if fg_thread != 0 && fg_thread != cur_thread {
                AttachThreadInput(cur_thread, fg_thread, true).as_bool()
            } else {
                false
            };
            let _ = SetForegroundWindow(hwnd);
            if attached {
                let _ = AttachThreadInput(cur_thread, fg_thread, false);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_val;
    }
}

pub fn minimize_window(hwnd_val: isize) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_MINIMIZE};
        let _ = ShowWindowAsync(HWND(hwnd_val as _), SW_MINIMIZE);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_val;
    }
}

pub fn close_window(hwnd_val: isize) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        let _ = PostMessageW(HWND(hwnd_val as _), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_val;
    }
}

pub fn launch_application(exe_or_target: &str, args: Option<&str>) {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let target = HSTRING::from(exe_or_target);
        let params = args.map(HSTRING::from);
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                &target,
                params.as_ref(),
                None,
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (exe_or_target, args);
    }
}

fn extract_window_or_exe_icon(hwnd_val: isize, exe_path: &str) -> Option<IconBitmap> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
        use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
        use windows::Win32::UI::WindowsAndMessaging::{
            DestroyIcon, GetClassLongPtrW, GetIconInfo, SendMessageTimeoutW, GCLP_HICON, HICON,
            ICONINFO, ICON_BIG, SMTO_ABORTIFHUNG, WM_GETICON,
        };

        unsafe {
            let mut hicon = HICON::default();
            let mut owns_icon = false;

            if hwnd_val != 0 {
                let hwnd = HWND(hwnd_val as _);
                let mut result: usize = 0;
                if SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(ICON_BIG as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    80,
                    Some(&mut result),
                )
                .0 != 0
                    && result != 0
                {
                    hicon = HICON(result as _);
                }
                if hicon.0.is_null() {
                    let cls_icon = GetClassLongPtrW(hwnd, GCLP_HICON);
                    if cls_icon != 0 {
                        hicon = HICON(cls_icon as _);
                    }
                }
            }

            if hicon.0.is_null() && !exe_path.is_empty() {
                let mut shfi = SHFILEINFOW::default();
                let hpath = HSTRING::from(exe_path);
                let ok = SHGetFileInfoW(
                    &hpath,
                    FILE_ATTRIBUTE_NORMAL,
                    Some(&mut shfi),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_ICON | SHGFI_LARGEICON,
                );
                if ok != 0 && !shfi.hIcon.0.is_null() {
                    hicon = shfi.hIcon;
                    owns_icon = true;
                }
            }

            if hicon.0.is_null() {
                return None;
            }

            let mut icon_info = ICONINFO::default();
            let got = GetIconInfo(hicon, &mut icon_info).is_ok();
            let mut out = None;

            if got && !icon_info.hbmColor.0.is_null() {
                let mut bm = BITMAP::default();
                if GetObjectW(
                    icon_info.hbmColor,
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bm as *mut BITMAP as *mut _),
                ) > 0
                {
                    let w = bm.bmWidth.max(1);
                    let h = bm.bmHeight.max(1);
                    let hdc = CreateCompatibleDC(None);
                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: w,
                            biHeight: -h, // top-down
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut bgra = vec![0u8; (w * h * 4) as usize];
                    let lines = GetDIBits(
                        hdc,
                        icon_info.hbmColor,
                        0,
                        h as u32,
                        Some(bgra.as_mut_ptr() as *mut _),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    let _ = DeleteDC(hdc);
                    if lines > 0 {
                        // BGRA -> RGBA
                        for px in bgra.chunks_exact_mut(4) {
                            px.swap(0, 2);
                        }
                        out = Some(IconBitmap {
                            width: w as u32,
                            height: h as u32,
                            rgba: bgra,
                        });
                    }
                }
            }

            if !icon_info.hbmColor.0.is_null() {
                let _ = DeleteObject(icon_info.hbmColor);
            }
            if !icon_info.hbmMask.0.is_null() {
                let _ = DeleteObject(icon_info.hbmMask);
            }
            if owns_icon {
                let _ = DestroyIcon(hicon);
            }

            return out;
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd_val, exe_path);
        None
    }
}

/// Устанавливает событийный Win32-хук (SetWinEventHook) вместо постоянного опроса.
pub fn spawn_window_event_hook(tx: mpsc::UnboundedSender<WindowChangeEvent>) {
    #[cfg(target_os = "windows")]
    std::thread::spawn(move || {
        use std::sync::OnceLock;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, TranslateMessage, EVENT_OBJECT_CREATE,
            EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
            EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, MSG,
            WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        };

        static HOOK_TX: OnceLock<mpsc::UnboundedSender<WindowChangeEvent>> = OnceLock::new();
        let _ = HOOK_TX.set(tx);

        unsafe extern "system" fn win_event_cb(
            _hook: HWINEVENTHOOK,
            _event: u32,
            hwnd: HWND,
            id_object: i32,
            _id_child: i32,
            _thread: u32,
            _time: u32,
        ) {
            // 0 == OBJID_WINDOW
            if id_object == 0 && !hwnd.0.is_null() {
                if let Some(tx) = HOOK_TX.get() {
                    let _ = tx.send(WindowChangeEvent::SnapshotNeeded);
                }
            }
        }

        unsafe {
            let h1 = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(win_event_cb),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let h2 = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_NAMECHANGE,
                None,
                Some(win_event_cb),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let _ = (EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_SYSTEM_MINIMIZESTART);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !h1.0.is_null() {
                let _ = UnhookWinEvent(h1);
            }
            if !h2.0.is_null() {
                let _ = UnhookWinEvent(h2);
            }
        }
    });

    #[cfg(not(target_os = "windows"))]
    {
        let _ = tx;
    }
}
