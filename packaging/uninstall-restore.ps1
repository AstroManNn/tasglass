param(
    [switch]$RemoveConfig
)

$ErrorActionPreference = "SilentlyContinue"
Write-Host "=== Удаление Liquid Glass Taskbar и восстановление панели задач Windows 11 ===" -ForegroundColor Yellow

# 1. Корректное завершение процесса, если запущен
Get-Process -Name "liquid-glass-taskbar" | Stop-Process -Force

# 2. Удаление из автозапуска
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "LiquidGlassTaskbar"

# 3. Восстановление видимой (не автоскрываемой) панели задач Windows 11
$StuckPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3"
if (Test-Path $StuckPath) {
    $Settings = (Get-ItemProperty -Path $StuckPath).Settings
    if ($Settings -and $Settings.Length -ge 12) {
        $Settings[8] = 2
        Set-ItemProperty -Path $StuckPath -Name "Settings" -Value $Settings
    }
}

# 4. Удаление Sparse MSIX пакета, если регистрировался
Get-AppxPackage -Name "LiquidGlass.Taskbar" | Remove-AppxPackage

# 5. Удаление пользовательской конфигурации по запросу
if ($RemoveConfig) {
    $CfgDir = Join-Path $env:APPDATA "LiquidGlass\Taskbar"
    if (Test-Path $CfgDir) {
        Remove-Item -Path $CfgDir -Recurse -Force
    }
}

Write-Host "Готово. При необходимости перезапустите Проводник (explorer.exe) или перезайдите в систему, чтобы панель задач обновилась мгновенно." -ForegroundColor Green
