# fuckdrop 用户态安全安装脚本
# - 仅将 fd-cli.exe 与恢复脚本安装到当前用户目录 (%LOCALAPPDATA%\fuckdrop)
# - 默认绝不安装 UMDF 驱动 fd_regproxy.dll，绝不影响当前网卡与 VPN
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "fuckdrop")
)

$ErrorActionPreference = "Stop"
$pkgRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$binDir = Join-Path $InstallDir "bin"
$scriptsDir = Join-Path $InstallDir "scripts"
$driverDir = Join-Path $InstallDir "driver\fd-regproxy"

New-Item -ItemType Directory -Force -Path $binDir, $scriptsDir, $driverDir | Out-Null

Copy-Item (Join-Path $pkgRoot "bin\fd-cli.exe") (Join-Path $binDir "fd-cli.exe") -Force
if (Test-Path (Join-Path $pkgRoot "bin\fuckdrop-gui.exe")) {
    Copy-Item (Join-Path $pkgRoot "bin\fuckdrop-gui.exe") (Join-Path $binDir "fuckdrop-gui.exe") -Force
}
Copy-Item (Join-Path $pkgRoot "scripts\*") $scriptsDir -Force
Copy-Item (Join-Path $pkgRoot "driver\fd-regproxy\*") $driverDir -Force
if (Test-Path (Join-Path $pkgRoot "menu.ps1")) {
    Copy-Item (Join-Path $pkgRoot "menu.ps1") (Join-Path $InstallDir "menu.ps1") -Force
}
if (Test-Path (Join-Path $pkgRoot "start.bat")) {
    Copy-Item (Join-Path $pkgRoot "start.bat") (Join-Path $InstallDir "start.bat") -Force
}

# 添加用户级 PATH（无需管理员权限，不改系统 PATH）
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $userPath) { $userPath = "" }
if (($userPath -split ';') -notcontains $binDir) {
    $newPath = if ($userPath.Trim().Length -gt 0) { "$userPath;$binDir" } else { $binDir }
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    Write-Host "已将 $binDir 加入当前用户 PATH（重新打开终端后生效）"
}

Write-Host "安装完成: $InstallDir"
Write-Host "运行验证: & `"$binDir\fd-cli.exe`" doctor"
Write-Host "安全提示: 本安装器不会自动安装驱动，也不会断开或影响当前 VPN。"
