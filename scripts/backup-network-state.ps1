# 在实机测试内置网卡接管前运行：只读备份当前 Wi-Fi 网卡、原厂驱动与 VPN 状态。
param(
    [string]$OutFile = (Join-Path $env:TEMP "fuckdrop\network_backup.json")
)

$ErrorActionPreference = "Stop"

$dir = Split-Path -Parent $OutFile
New-Item -ItemType Directory -Force -Path $dir | Out-Null

$wifi = Get-PnpDevice -Class Net -ErrorAction SilentlyContinue |
    Where-Object { $_.InstanceId -like "PCI\VEN_10EC&DEV_8922*" } |
    Select-Object FriendlyName, InstanceId, Status, Service, Manufacturer

$vpn = Get-NetAdapter -ErrorAction SilentlyContinue |
    Where-Object { $_.InterfaceDescription -match 'TAP|TUN|Wintun|WireGuard|VPN|Clash|Mihomo|Sing|Tailscale|ZeroTier' -or $_.Name -match 'VPN|Clash|Mihomo|Tailscale|ZeroTier' } |
    Select-Object Name, InterfaceDescription, Status, ifIndex

$snapshot = [ordered]@{
    timestamp = (Get-Date).ToString("o")
    wifi_adapters = @($wifi)
    vpn_adapters = @($vpn)
}

$snapshot | ConvertTo-Json -Depth 5 | Set-Content -Path $OutFile -Encoding UTF8
Write-Host "备份完成（只读，未修改任何驱动或 VPN）: $OutFile"
