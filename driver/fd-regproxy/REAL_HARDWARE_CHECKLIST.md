# Realtek RTL8922AE (`PCI\VEN_10EC&DEV_8922`) 实机接管前核对清单

> 在执行任何实机驱动替换前，请确保已留出可短暂断开 Wi-Fi/VPN 的测试窗口，并已备好 `scripts/restore-normal-driver.ps1`。

## 1. 硬件与固件前置条件
- 示例硬件 ID 格式：`PCI\VEN_10EC&DEV_8922&SUBSYS_XXXXXXXX&REV_01\<INSTANCE>`（运行 `fd-cli takeover-plan` 可动态探测本机实例 ID）
- 原厂驱动服务：`rtwlane711`
- 固件文件：`rtw8922a_fw.bin`（可通过 `scripts/fetch-rtw89-fw.ps1` 获取，并用 `fd-rtw89::parse_fw_header` 校验）
- 必须先核对 Linux `rtw89/reg.h` 中 BE 世代（`R_BE_HAXI_INIT_CFG1`、`R_BE_HAXI_DMA_STOP1`、`R_BE_HAXI_DMA_BUSY1`、`R_BE_RXBD_RWPTR_CLR1_V1`、`R_BE_TXBD_RWPTR_CLR1`、`R_BE_PCIE_HRPWM`、`R_BE_PCIE_CRPWM`）的**真实十六进制偏移地址**，并同步更新：
  - `crates/fd-core/src/policy.rs`
  - `crates/fd-rtw89/src/regs.rs`
  - `driver/fd-regproxy/fd_regproxy_policy.h`

## 2. 签名与系统前置检查（管理员 PowerShell）
```powershell
Confirm-SecureBootUEFI
bcdedit /enum '{current}'
```
- 确认使用测试签名模式 (`testsigning on`) 且必要时在 BIOS 中处理 Secure Boot（或改用正式 EV/WHQL 签名）。
- 先运行备份：`powershell -ExecutionPolicy Bypass -File scripts\backup-network-state.ps1`。

## 3. 异常一键回退原厂驱动 (`rtwlane711`)
```powershell
powershell -ExecutionPolicy Bypass -File scripts\restore-normal-driver.ps1
```
若网卡仍报 Code 10，完全关机断电 10 秒后再开机以复位 PCIe Wi-Fi 芯片内部状态机。
