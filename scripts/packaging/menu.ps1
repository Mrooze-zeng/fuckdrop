$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$cli = Join-Path $root "bin\fd-cli.exe"
$backupScript = Join-Path $root "scripts\backup-network-state.ps1"
$restoreScript = Join-Path $root "scripts\restore-normal-driver.ps1"
$installScript = Join-Path $root "install.ps1"
$uninstallScript = Join-Path $root "uninstall.ps1"

function Show-Header {
    Clear-Host
    Write-Host "=================================================" -ForegroundColor Cyan
    Write-Host "       fuckdrop 0.1.0 Windows x64 控制台" -ForegroundColor Cyan
    Write-Host "=================================================" -ForegroundColor Cyan
    Write-Host ""
    Write-Host " [G] 启动桌面图形界面 (托盘 + 文件拖放)"
    Write-Host " [1] 安全安装到当前用户目录 (不影响 VPN)"
    Write-Host " [2] 查看后端状态与安全自检 (status + doctor)"
    Write-Host " [3] 查看本机 RTL8922AE 接管计划 (只读)"
    Write-Host " [4] 演练接管故障自动回滚 (Dry-Run)"
    Write-Host " [5] 启动局域网 TLS 加密接收 (fd-cli recv)"
    Write-Host " [6] 发送文件到局域网节点 (fd-cli send)"
    Write-Host " [7] 备份当前 Wi-Fi 与 VPN 状态 (只读)"
    Write-Host " [8] 一键回退原厂驱动 - 预演模式 (-DryRun)"
    Write-Host " [9] 一键回退原厂驱动 - 实际恢复 (需管理员)" -ForegroundColor Yellow
    Write-Host " [U] 卸载用户态 CLI"
    Write-Host " [0] 退出"
    Write-Host ""
}

while ($true) {
    Show-Header
    $choice = Read-Host "请输入选项"
    Write-Host ""
    switch ($choice.ToUpper()) {
        "G" {
            $gui = Join-Path $root "bin\fuckdrop-gui.exe"
            if (Test-Path $gui) {
                Start-Process $gui
                Write-Host "已启动 fuckdrop-gui.exe"
            } else {
                Write-Host "未找到 bin\fuckdrop-gui.exe" -ForegroundColor Red
            }
        }
        "1" { & powershell -NoProfile -ExecutionPolicy Bypass -File $installScript }
        "2" {
            & $cli status
            Write-Host ""
            & $cli doctor
        }
        "3" { & $cli takeover-plan }
        "4" { & $cli takeover-sim }
        "5" {
            $saveDir = Read-Host "保存目录 (默认 .\recv)"
            if (-not $saveDir) { $saveDir = ".\recv" }
            & $cli recv --save-dir $saveDir
        }
        "6" {
            $to = Read-Host "接收端地址 (例如 192.168.1.10:53318)"
            $file = Read-Host "要发送的文件路径"
            $pin = Read-Host "对端 SHA-256 指纹 (可留空走初次配对)"
            if ($pin) {
                & $cli send --to $to --file $file --pin $pin
            } else {
                & $cli send --to $to --file $file
            }
        }
        "7" { & powershell -NoProfile -ExecutionPolicy Bypass -File $backupScript }
        "8" { & powershell -NoProfile -ExecutionPolicy Bypass -File $restoreScript -DryRun }
        "9" {
            $confirm = Read-Host "警告: 将重启/启用 Realtek 8922AE 并恢复 rtwlane711，确认输入 YES"
            if ($confirm -eq "YES") {
                & powershell -NoProfile -ExecutionPolicy Bypass -File $restoreScript
            } else {
                Write-Host "已取消。"
            }
        }
        "U" { & powershell -NoProfile -ExecutionPolicy Bypass -File $uninstallScript }
        "0" { break }
        default { Write-Host "无效选项: $choice" -ForegroundColor Red }
    }
    Write-Host ""
    Read-Host "按回车键返回菜单"
}
