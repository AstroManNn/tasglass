#Requires -RunAsAdministrator
param(
    [string]$AppDir = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = "Stop"
Write-Host "=== Сборка и регистрация Sparse MSIX для доступа к уведомлениям Windows 11 ===" -ForegroundColor Cyan

$MakeAppx = Get-Command makeappx.exe -ErrorAction SilentlyContinue
$SignTool = Get-Command signtool.exe -ErrorAction SilentlyContinue

if (-not $MakeAppx -or -not $SignTool) {
    Write-Warning "Установите Windows 11 SDK (makeappx.exe и signtool.exe) или соберите через Visual Studio Developer PowerShell."
    exit 1
}

$WorkDir = Join-Path $env:TEMP "LiquidGlassSparseMsix"
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
Copy-Item (Join-Path $PSScriptRoot "AppxManifest.xml") (Join-Path $WorkDir "AppxManifest.xml") -Force

$MsixPath = Join-Path $WorkDir "LiquidGlassSparse.msix"
& $MakeAppx.Path pack /d $WorkDir /p $MsixPath /nv /o

$Cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq "CN=LiquidGlassTaskbar" } | Select-Object -First 1
if (-not $Cert) {
    $Cert = New-SelfSignedCertificate -Type Custom -Subject "CN=LiquidGlassTaskbar" -KeyUsage DigitalSignature -FriendlyName "LiquidGlassTaskbar Dev Cert" -CertStoreLocation "Cert:\CurrentUser\My" -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    Export-Certificate -Cert $Cert -FilePath (Join-Path $WorkDir "LiquidGlass.cer") | Out-Null
    Import-Certificate -FilePath (Join-Path $WorkDir "LiquidGlass.cer") -CertStoreLocation "Cert:\LocalMachine\Root" | Out-Null
}

& $SignTool.Path sign /fd SHA256 /sha1 $Cert.Thumbprint $MsixPath

Add-AppxPackage -Path $MsixPath -ExternalLocation $AppDir -ForceUpdateFromAnyVersion
Write-Host "Sparse MSIX успешно зарегистрирован для $AppDir" -ForegroundColor Green
