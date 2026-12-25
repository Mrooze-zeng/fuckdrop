# fuckdrop

## 1. Windows 安装与启动

1. 从 [Releases](https://github.com/Mrooze-zeng/fuckdrop/releases) 下载并解压 `fuckdrop-0.1.0-windows-x64-all-in-one.zip`。
2. 选择以下任一方式运行：
   - **桌面界面（托盘 + 文件拖放）**：双击 `bin\fuckdrop-gui.exe`。
   - **交互式菜单**：双击 `start.bat`。
   - **安装到当前用户目录**：
     ```powershell
     powershell -ExecutionPolicy Bypass -File .\install.ps1
     ```

## 2. 桌面界面使用

1. **接收端**：设置“保存目录”，点击 **“启动接收”**（监听端口 `53318`），日志中会显示本机 SHA-256 指纹。
2. **发送端**：
   - 将文件拖放到窗口内（或点击 **“选择文件”**）。
   - 在“接收地址”填入 `<接收端IP>:53318`（本机自测填 `127.0.0.1:53318`）。
   - 可选：在“对端指纹”填入接收端的 SHA-256 指纹。
   - 点击 **“TLS 加密发送”**。

## 3. CLI 常用命令

```powershell
# 查看后端状态与安全自检
fd-cli status
fd-cli doctor

# 生成 / 查看本机 TLS 证书 SHA-256 指纹
fd-cli fingerprint

# 发现局域网节点
fd-cli discover --timeout-ms 1500

# 局域网 TLS 加密接收（可选广播本机局域网 IP）
fd-cli recv --bind 0.0.0.0:53318 --save-dir .\recv --announce-ip <本机IP>

# 局域网 TLS 加密发送（支持断点续传）
fd-cli send --to <接收端IP>:53318 --file <文件路径> --pin <SHA256指纹>

# 查看本机网卡接管计划 / 演练故障回滚（只读 / Dry-Run）
fd-cli takeover-plan
fd-cli takeover-sim

# 只读扫描兼容的专用 USB 网卡
fd-cli usb-probe

# 检查并恢复遗留接管日志
fd-cli recover
```

## 4. 从源码构建与测试

```bash
cargo test
cargo build --release -p fd-cli
```

构建 Windows 轻量桌面界面：

```powershell
powershell -ExecutionPolicy Bypass -File gui\windows\build_gui.ps1
```

## 5. 备份与回退原厂驱动

```powershell
# 备份当前 Wi-Fi 与 VPN 状态（只读）
powershell -ExecutionPolicy Bypass -File scripts\backup-network-state.ps1

# 预演回退原厂驱动（不修改系统）
powershell -ExecutionPolicy Bypass -File scripts\restore-normal-driver.ps1 -DryRun

# 实际一键回退原厂驱动（需管理员权限）
powershell -ExecutionPolicy Bypass -File scripts\restore-normal-driver.ps1
```

## 6. 卸载

```powershell
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
```
