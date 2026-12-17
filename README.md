# Liquid Glass Taskbar для Windows 11 (Rust + Slint + WGPU + Win32/WinRT)

Нативное десктопное приложение для Windows 11 x64 на Rust, заменяющее повседневное взаимодействие со стандартной панелью задач на плавающий **Dock** в стиле macOS с эстетикой **Liquid Glass**, **Центром управления**, **Центром уведомлений**, **Календарём**, **Системным треем** и окном **Настроек** полностью на русском языке.

## Архитектура и выбор технологий

- **Язык и рантайм:** Rust (edition 2021), `tokio` для фоновых системных операций, `serde` + `serde_json` для хранения конфигурации в `%APPDATA%`.
- **GUI и GPU-графика:** `Slint 1.19` на WGPU DX12 (`unstable-wgpu-30` + `require_d3d()`) в сочетании с собственным WGSL-шейдером `shaders/liquid_glass.wgsl` (SDF-скругления, Френель-блики кромки, динамический световой отклик от курсора, микрошум против бандинга) и нативным Windows 11 DWM Acrylic/Mica backdrop (`DwmSetWindowAttribute`).
- **Анимации:** Полунеявный интегратор Эйлера для spring-физики (`SpringValue`), параболическая волна увеличения иконок Dock и демпфированный отскок при запуске приложений.
- **Системная интеграция:** Событийная модель `SetWinEventHook` + скрытое окно-наблюдатель (`TaskbarCreated`, `WM_DISPLAYCHANGE`, `WM_POWERBROADCAST`, `WM_WTSSESSION_CHANGE`), извлечение HD-иконок с освобождением GDI-ресурсов, CoreAudio (`IAudioEndpointVolume` + `IPolicyConfig`), WinRT `Radio` / `BluetoothDevice` / `UserNotificationListener`, `WLAN API`, `WMI` + `DXVA2` яркость мониторов, `SHQueryUserNotificationState` для игрового режима.

### Модули проекта (`src-rust/`)
- `taskbar` — мультимониторный хост Dock, позиционирование, координатор всплывающих окон и игровой режим.
- `dock` — синхронизация закреплённых и открытых приложений, сортировка перетаскиванием, контекстное меню.
- `control_center` — агрегатор состояния для Центра управления.
- `audio` — реальное управление громкостью/микрофоном и переключением устройств вывода/ввода (CoreAudio).
- `network` — управление Wi-Fi через WinRT `Radio` и Win32 `wlanapi`, просмотр сетей, подключение, Режим полёта.
- `bluetooth` — управление Bluetooth-адаптером и список сопряжённых/подключённых устройств.
- `display` — яркость экрана (WMI + DDC/CI DXVA2), информация о мониторах, заряд батареи, Ночной свет.
- `notifications` — приём, группировка и закрытие системных уведомлений Windows (`UserNotificationListener`).
- `calendar` — русский календарь и форматирование часов/даты для трея.
- `tray` — модель данных системного трея и вызов переполнения трея Windows.
- `window_manager` — перечисление окон, переключение, сворачивание, закрытие, запуск, хуки WinEvent, кэш иконок.
- `animations` — spring-солвер и математика увеличения иконок.
- `glass_renderer` — WGPU DX12 + WGSL шейдерный конвейер и Win32 DWM композитинг.
- `settings` — сохранение и загрузка настроек в JSON.
- `windows_integration` — мониторы, DPI, автоскрытие штатной панели задач с откатом, автозапуск, восстановление после перезапуска Explorer.

---

## Ограничения Windows 11 API и их решения

1. **Скрытие штатной панели задач:** Приложение не модифицирует системные файлы и не убивает `explorer.exe`. Используется `SHAppBarMessage(ABM_SETSTATE)` с синхронизацией `StuckRects3` + `WM_SETTINGCHANGE` и обязательным откатом в `Drop`, обработчике `Ctrl+C` и `panic` hook.
2. **Системные уведомления (`UserNotificationListener`):** В Windows 11 этот WinRT API требует Package Identity. Для полноценного чтения/закрытия уведомлений используйте скрипт `packaging/register-sparse-msix.ps1` (Sparse MSIX). Без него остаётся безопасный переход к нативному Центру уведомлений (`Win+N`).
3. **Ночной свет и Режим полёта:** Microsoft не публикует стабильный открытый API для тихого переключения Night Light / Airplane Mode из стороннего процесса — реализовано чтение статуса и мгновенный переход в соответствующий системный раздел `ms-settings:`.

---

## Сборка и запуск на Windows 11 x64

### Вариант 1: Локальная сборка через Cargo
1. Установите **Rust** (`rustup.rs`, toolchain `x86_64-pc-windows-msvc`) и **Desktop development with C++** (Visual Studio Build Tools).
2. В корне репозитория выполните:
   ```powershell
   .\packaging\build-release.ps1
   ```
   Или вручную:
   ```powershell
   cargo build --release --target x86_64-pc-windows-msvc
   ```
3. Готовый файл появится в `dist-win64\liquid-glass-taskbar.exe` (или `target\x86_64-pc-windows-msvc\release\liquid-glass-taskbar.exe`).

### Вариант 2: Автоматическая сборка `.exe` через GitHub Actions
В репозитории настроен workflow `.github/workflows/build-windows.yml`, который автоматически собирает `liquid-glass-taskbar.exe` на раннере `windows-latest` и выкладывает архив `liquid-glass-taskbar-win64` в артефакты GitHub Actions.

---

## Установка и настройка

1. Скопируйте папку `dist-win64\` в постоянный каталог, например `C:\Program Files\LiquidGlassTaskbar\`.
2. Запустите `liquid-glass-taskbar.exe`.
3. **(Опционально) Для чтения уведомлений внутри собственного Центра уведомлений:** запустите PowerShell от имени администратора и выполните:
   ```powershell
   .\packaging\register-sparse-msix.ps1 -AppDir "C:\Program Files\LiquidGlassTaskbar"
   ```
4. **Автозапуск с Windows:** включите переключатель **«Автозапуск вместе с Windows»** в окне Настроек (`⚙` -> Поведение). Ключ пропишется в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LiquidGlassTaskbar`.

---

## Удаление и восстановление стандартной панели Windows

1. Нажмите **«Восстановить панель Windows»** или **«Выйти из приложения»** в настройках (или закройте процесс — сработает автоматический откат).
2. Для полного удаления автозапуска, Sparse MSIX и принудительного возврата стандартной панели выполните:
   ```powershell
   .\packaging\uninstall-restore.ps1 -RemoveConfig
   ```
3. Удалите папку с `liquid-glass-taskbar.exe`.
