# 一键回退脚本：当内置网卡接管出现异常、断网或 Code 10 时，恢复原厂 rtwlane711 驱动环境。
# 用法:
#   预演检查 (不影响 VPN/网卡): powershell -ExecutionPolicy Bypass -File scripts\restore-normal-driver.ps1 -DryRun
#   真正恢复 (需管理员权限):      powershell -ExecutionPolicy Bypass -File scripts\restore-normal-driver.ps1
param(
    [string]$InstanceId = "",
    [switch]$DryRun
)

$ErrorActionPreference = "Continue"

if (-not $InstanceId) {
    $detected = Get-PnpDevice -Class Net -ErrorAction SilentlyContinue |
        Where-Object { $_.InstanceId -like "PCI\VEN_10EC&DEV_8922*" } |
        Select-Object -First 1 -ExpandProperty InstanceId
    $InstanceId = if ($detected) { $detected } else { "PCI\VEN_10EC&DEV_8922" }
}

function Invoke-Step {
    param([string]$Label, [scriptblock]$Action)
    Write-Host "== $Label =="
    if ($DryRun) {
        Write-Host "[DRY-RUN] 跳过实际修改: $Label"
    } else {
        & $Action
    }
}

Write-Host "fuckdrop 一键驱动回退工具"
Write-Host "目标网卡实例: $InstanceId"
Write-Host "模式: $(if ($DryRun) { 'DryRun (只读预演)' } else { 'LIVE (实际恢复)' })"

if (-not $DryRun) {
    $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    if (-not $isAdmin) {
        Write-Error "请以管理员身份运行 PowerShell 后再执行实际恢复！"
        exit 1
    }
}

# 1. 若存在未清理的接管日志，先归档再清理
$journalPath = Join-Path $env:TEMP "fuckdrop\radio_state.journal"
if (Test-Path $journalPath) {
    $archive = "$journalPath.$(Get-Date -Format 'yyyyMMdd-HHmmss').bak"
    Invoke-Step "归档接管事务日志 -> $archive" {
        Copy-Item $journalPath $archive -Force
        Remove-Item $journalPath -Force
    }
} else {
    Write-Host "未发现脏接管日志: $journalPath"
}

# 2. 检查是否有尚未卸载的 fd_regproxy 驱动包（仅提示/按名称匹配删除）
Invoke-Step "检查并卸载可能残留的 fd_regproxy 驱动包" {
    $oemLines = pnputil /enum-drivers 2>$null
    $currentInf = $null
    foreach ($line in $oemLines) {
        if ($line -match 'oem\d+\.inf') {
            $currentInf = $Matches[0]
        }
        if ($currentInf -and $line -match 'fuckdrop|fd_regproxy') {
            Write-Host "发现测试代理驱动 $currentInf，执行卸载..."
            pnputil /delete-driver $currentInf /uninstall /force
            $currentInf = $null
        }
    }
}

# 3. 复位并重新启用 Realtek 8922AE，重新扫描设备树以恢复 rtwlane711
Invoke-Step "重启设备 (清除可能残留的 Code 10)" {
    pnputil /restart-device "$InstanceId"
}
Invoke-Step "确保设备处于启用状态" {
    pnputil /enable-device "$InstanceId"
}
Invoke-Step "重新扫描 PnP 硬件变化" {
    pnputil /scan-devices
}

# 4. 健康检查（只读）
Write-Host "== 当前网卡与 VPN 状态检查 =="
Get-PnpDevice -Class Net -ErrorAction SilentlyContinue |
    Where-Object { $_.InstanceId -like "PCI\VEN_10EC&DEV_8922*" } |
    Format-Table FriendlyName, Status, Service, InstanceId -AutoSize

Write-Host "若网卡仍显示 Code 10，请尝试完全关机断电 10 秒后再开机（清空 PCIe Wi-Fi 芯片内部状态机）。"
