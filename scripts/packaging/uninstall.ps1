# fuckdrop 用户态卸载脚本
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "fuckdrop")
)

$ErrorActionPreference = "Continue"
$binDir = Join-Path $InstallDir "bin"

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath) {
    $filtered = ($userPath -split ';') | Where-Object { $_ -and ($_ -ne $binDir) }
    [Environment]::SetEnvironmentVariable("Path", ($filtered -join ';'), "User")
}

if (Test-Path $InstallDir) {
    Remove-Item $InstallDir -Recurse -Force
    Write-Host "已移除: $InstallDir"
} else {
    Write-Host "未发现安装目录: $InstallDir"
}
Write-Host "提示: 如未来曾手动安装测试驱动，请先运行 restore-normal-driver.ps1 回退原厂驱动。"
