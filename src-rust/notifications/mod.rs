use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemNotificationItem {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationGroup {
    pub app_name: String,
    pub items: Vec<SystemNotificationItem>,
}

#[derive(Debug, Clone, Default)]
pub struct NotificationsSnapshot {
    pub access_granted: bool,
    pub requires_sparse_msix: bool,
    pub status_hint: String,
    pub groups: Vec<NotificationGroup>,
    pub total_count: usize,
}

pub fn get_notifications_snapshot() -> NotificationsSnapshot {
    #[cfg(target_os = "windows")]
    {
        return read_windows_notifications();
    }
    #[cfg(not(target_os = "windows"))]
    {
        NotificationsSnapshot {
            access_granted: false,
            requires_sparse_msix: true,
            status_hint: "Доступно при запуске в Windows 11".to_string(),
            groups: Vec::new(),
            total_count: 0,
        }
    }
}

pub fn dismiss_notification(id: u32) {
    #[cfg(target_os = "windows")]
    {
        use windows::UI::Notifications::Management::UserNotificationListener;
        if let Ok(listener) = UserNotificationListener::Current() {
            let _ = listener.RemoveNotification(id);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = id;
    }
}

pub fn clear_all_notifications() {
    #[cfg(target_os = "windows")]
    {
        use windows::UI::Notifications::Management::UserNotificationListener;
        if let Ok(listener) = UserNotificationListener::Current() {
            let _ = listener.ClearNotifications();
        }
    }
}

pub fn open_windows_action_center() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
            VK_LWIN, VK_N,
        };
        unsafe {
            let make = |vk: VIRTUAL_KEY, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                        ..Default::default()
                    },
                },
            };
            let seq = [
                make(VK_LWIN, false),
                make(VK_N, false),
                make(VK_N, true),
                make(VK_LWIN, true),
            ];
            let _ = SendInput(&seq, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_notifications() -> NotificationsSnapshot {
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

    let Ok(listener) = UserNotificationListener::Current() else {
        return NotificationsSnapshot {
            access_granted: false,
            requires_sparse_msix: true,
            status_hint: "Запустите регистрацию Sparse MSIX (packaging/register-sparse-msix.ps1) для чтения системных уведомлений Windows 11."
                .to_string(),
            groups: Vec::new(),
            total_count: 0,
        };
    };

    let access = listener
        .RequestAccessAsync()
        .ok()
        .and_then(|op| op.get().ok())
        .unwrap_or(UserNotificationListenerAccessStatus::Unspecified);

    if access != UserNotificationListenerAccessStatus::Allowed {
        return NotificationsSnapshot {
            access_granted: false,
            requires_sparse_msix: true,
            status_hint: "Разрешите доступ к уведомлениям в Параметрах Windows или зарегистрируйте Sparse MSIX манифест."
                .to_string(),
            groups: Vec::new(),
            total_count: 0,
        };
    }

    let mut grouped: BTreeMap<String, Vec<SystemNotificationItem>> = BTreeMap::new();
    let mut total = 0usize;

    if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
        if let Ok(list) = op.get() {
            let count = list.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(un) = list.GetAt(i) {
                    let id = un.Id().unwrap_or(0);
                    let app_name = un
                        .AppInfo()
                        .ok()
                        .and_then(|ai| ai.DisplayInfo().ok())
                        .and_then(|di| di.DisplayName().ok())
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Windows".to_string());

                    let mut title = String::new();
                    let mut body = String::new();
                    if let Ok(notif) = un.Notification() {
                        if let Ok(visual) = notif.Visual() {
                            if let Ok(toast_type) = KnownNotificationBindings::ToastGeneric() {
                                if let Ok(binding) = visual.GetBinding(&toast_type) {
                                    if let Ok(texts) = binding.GetTextElements() {
                                        let tc = texts.Size().unwrap_or(0);
                                        for ti in 0..tc {
                                            if let Ok(el) = texts.GetAt(ti) {
                                                let txt = el.Text().map(|s| s.to_string()).unwrap_or_default();
                                                if ti == 0 {
                                                    title = txt;
                                                } else if !txt.is_empty() {
                                                    if !body.is_empty() {
                                                        body.push(' ');
                                                    }
                                                    body.push_str(&txt);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let now_time: DateTime<Local> = Local::now();
                    let item = SystemNotificationItem {
                        id,
                        app_name: app_name.clone(),
                        title: if title.is_empty() {
                            app_name.clone()
                        } else {
                            title
                        },
                        body,
                        time_label: now_time.format("%H:%M").to_string(),
                    };
                    grouped.entry(app_name).or_default().push(item);
                    total += 1;
                }
            }
        }
    }

    let groups = grouped
        .into_iter()
        .map(|(app_name, items)| NotificationGroup { app_name, items })
        .collect();

    NotificationsSnapshot {
        access_granted: true,
        requires_sparse_msix: false,
        status_hint: String::new(),
        groups,
        total_count: total,
    }
}
