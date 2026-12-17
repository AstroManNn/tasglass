$ErrorActionPreference = "Stop"
Write-Host "=== Сборка release-версии Liquid Glass Taskbar (Windows 11 x64) ===" -ForegroundColor Cyan

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "Rust/Cargo не найден. Установите rustup: https://rustup.rs/"
    exit 1
}

cargo test --release
cargo build --release --target x86_64-pc-windows-msvc

$OutDir = Join-Path $PSScriptRoot "..\dist-win64"
New-Item -ItemType Directory -Force -Path (Join-Path $OutDir "packaging") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "..\target\x86_64-pc-windows-msvc\release\liquid-glass-taskbar.exe") $OutDir -Force
Copy-Item (Join-Path $PSScriptRoot "*") (Join-Path $OutDir "packaging") -Force
Copy-Item (Join-Path $PSScriptRoot "..\README.md") $OutDir -Force

Write-Host "Готово! Исполняемый файл находится в: $OutDir\liquid-glass-taskbar.exe" -ForegroundColor Green
