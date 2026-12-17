#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod animations;
mod audio;
mod bluetooth;
mod calendar;
mod control_center;
mod display;
mod dock;
mod glass_renderer;
mod network;
mod notifications;
mod settings;
mod taskbar;
mod tray;
mod window_manager;
mod windows_integration;

use parking_lot::Mutex;
use slint::wgpu_30::WGPUConfiguration;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{info, warn};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    info!("Запуск Liquid Glass Taskbar...");

    // Инициализируем асинхронный рантайм Tokio для системных и WinRT операций
    let _rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    let settings = settings::load_settings();
    let taskbar_guard = Arc::new(Mutex::new(windows_integration::TaskbarAutoHideGuard::new()));

    if settings.hide_windows_taskbar {
        taskbar_guard.lock().enable_autohide();
    }

    // Гарантированный откат стандартной панели задач Windows при Ctrl+C или панике
    {
        let guard_ref = Arc::clone(&taskbar_guard);
        let _ = ctrlc::set_handler(move || {
            guard_ref.lock().restore();
            std::process::exit(0);
        });

        let guard_panic = Arc::clone(&taskbar_guard);
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            guard_panic.lock().restore();
            default_hook(info);
        }));
    }

    // Включаем WGPU DX12 бэкенд Slint для корректной прозрачности и кастомного WGSL Liquid Glass
    if let Err(err) = slint::BackendSelector::new()
        .require_wgpu_30(WGPUConfiguration::default())
        .require_d3d()
        .select()
    {
        warn!("Не удалось активировать DX12 WGPU бэкенд ({err}), используется запасной рендерер");
    }

    let (win_tx, win_rx) = mpsc::unbounded_channel();
    let (shell_tx, shell_rx) = mpsc::unbounded_channel();

    window_manager::spawn_window_event_hook(win_tx.clone());
    windows_integration::spawn_shell_event_watcher(shell_tx.clone());

    let orchestrator = taskbar::AppOrchestrator::build(
        settings,
        Arc::clone(&taskbar_guard),
        win_tx,
        shell_tx,
    )?;
    orchestrator.start_frame_and_event_timers(win_rx, shell_rx);

    slint::run_event_loop()?;

    // Штатное восстановление панели Windows при выходе
    taskbar_guard.lock().restore();
    info!("Liquid Glass Taskbar корректно завершён.");
    Ok(())
}
