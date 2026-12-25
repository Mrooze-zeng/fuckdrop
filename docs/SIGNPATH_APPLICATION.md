# SignPath Foundation 免费开源代码签名申请指南

> **重要限制提示**：
> - **SignPath Foundation** 提供免费的 **Authenticode** 代码签名，非常适合签署 `fd-cli.exe`、`fuckdrop-gui.exe` 与安装脚本；
> - 它 **不能替代** Microsoft Hardware Dev Center 的 **Attestation / WHQL 驱动签名**（用于 `Secure Boot = True` 下的 PnP 硬件驱动包 `fd_regproxy.inf` / `.cat`）。驱动签名仍需参阅 [SIGNING_SUBMISSION.md](../driver/fd-regproxy/SIGNING_SUBMISSION.md)。

## 申请前核对清单
- [x] **OSI 开源协议**：仓库根目录 `Cargo.toml` 使用 `GPL-2.0-or-later`
- [x] **无闭源商业组件**：纯开源 Rust / C / C# 实现
- [x] **公开 CI/CD 构建溯源**：已提供 `.github/workflows/windows-release.yml`
- [ ] **推送到公开 GitHub 仓库**（需你本人创建并推送）
- [ ] **至少发布一个公开 Release**（含清晰功能说明与下载链接）

## 申请入口
- 官网：https://signpath.org/ （按页面指引提交开源项目申请）

## 可直接复制的英文申请说明草稿
> **Project Name**: fuckdrop  
> **License**: GPL-2.0-or-later  
> **Repository**: `<你的公开 GitHub 仓库 URL>`  
> **Description**: fuckdrop is an open-source, Rust-first cross-ecosystem local file sharing and wireless research tool for Windows. It provides zero-disruption LAN TLS file transfer with certificate pinning, SHA-256 resumable chunking, mDNS discovery, a lightweight Windows tray/drag-and-drop GUI, and safety-first state machine/watchdog tooling for wireless backend adapters.  
> **Artifacts to Sign**: `fd-cli.exe` and `fuckdrop-gui.exe` built directly from the public GitHub repository via GitHub Actions (`.github/workflows/windows-release.yml`).  
> **Security & Policy Note**: All builds are reproducible from public source code with no proprietary components, no malware, and no commercial dual-licensing.
