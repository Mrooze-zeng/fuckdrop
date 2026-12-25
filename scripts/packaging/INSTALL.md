# fuckdrop 0.1.0 Windows x64 安装包说明

## 包内内容
- `bin/fd-cli.exe`：Windows x64 Release 命令行工具（含 LAN TLS 直传、mDNS 发现、SHA-256 断点续传、AWDL 仿真、RTL8922AE 接管计划/故障回滚演练）。
- `driver/fd-regproxy/fd_regproxy.dll` & `fd_regproxy.inf`：使用 WDK `10.0.28000` / UMDF `2.33` 编译的受白名单约束代理驱动产物（**默认不会自动安装**）。
- `scripts/backup-network-state.ps1`：只读备份当前 Wi-Fi 网卡与 VPN 状态。
- `scripts/restore-normal-driver.ps1`：**一键回退原厂 `rtwlane711` 驱动脚本**（支持 `-DryRun`）。
- `install.ps1` / `uninstall.ps1`：用户级安全安装与卸载脚本（无需管理员权限，不改系统驱动）。

## 快速安装（不影响 VPN）
```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

## 验证命令
```powershell
fd-cli status
fd-cli doctor
fd-cli takeover-plan
fd-cli takeover-sim
```

## 异常一键回退原厂驱动（仅实机测试驱动后需要）
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\restore-normal-driver.ps1
```
