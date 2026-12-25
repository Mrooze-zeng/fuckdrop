# fuckdrop

一个用 **Rust** 构建的模块化近场互传引擎，目标是解决 `zheznanohana/nekodrop` 在实际工程中暴露出的核心痛点，同时保持清晰、可审计、可扩展的架构边界。

## 针对 NekoDrop 痛点的架构改进

| NekoDrop 痛点 | fuckdrop 的解决思路 | 对应模块 |
| :--- | :--- | :--- |
| **驱动接管崩溃导致 Code 10 / 断网锁死** | 幂等事务状态机 + 持久化恢复日志 + 独立看门狗回滚 | `fd-core::state`, `fd-core::journal`, `fd-service::watchdog` |
| **高权限服务 + 通用 `regproxy` 任意 BAR 读写，攻击面大** | 强类型语义 IPC + 按设备 ID 校验的寄存器偏移白名单 | `fd-core::policy`, `fd-service::ipc` |
| **内置网卡硬接管导致掉速、断网、丢特性** | 智能传输路由器：优先 **LAN 满速直传**，原生 AWDL 优先 **专用 USB / 协处理器**，仅显式授权时才接管内置网卡 | `fd-core::router`, `fd-radio::registry` |
| **Intel/MTK/Realtek 用户态驱动与协议紧耦合** | 统一 `RadioBackend` trait，彻底解耦射频层与 AWDL/AirDrop 协议栈 | `fd-radio::backend`, `fd-awdl` |
| **私有 AWDL 逆向维护成本高** | AWDL TLV/调度模块化，预留标准 **Wi-Fi Aware (NAN)** 后端接口 | `fd-awdl`, `fd-radio::registry` |

## Workspace 结构

- `crates/fd-core`：统一错误类型、接管事务状态机、持久化日志、寄存器安全白名单、智能传输路由器
- `crates/fd-radio`：`RadioBackend` 抽象、能力声明、多模式注册表、用于测试与仿真的 `MockRadioBackend`
- `crates/fd-awdl`：AWDL TLV 二进制编解码、Availability Window（AW）时间窗与信道序列（6/44/149）调度、PeerTable
- `crates/fd-transport`：零入侵 LAN 设备发现信标、文件元数据协议与本地 TCP 传输实现
- `crates/fd-service`：特权服务强类型 IPC 协议与崩溃恢复看门狗
- `crates/fd-cli`：命令行入口（`status`、`doctor`、`route`、`recover`、`sim`、`lan-ping`）

## 当前阶段说明

当前版本已完成**纯 Rust 零重依赖的核心架构骨架、状态机、协议编解码、恢复看门狗、LAN 基础传输与仿真后端**，所有逻辑均可通过单元测试验证。后续可按平台逐步接入：

1. **Windows 专用 USB 网卡后端**：基于 `nusb`/`rusb` + WinUSB 实现独立射频收发（零影响主网卡）。
2. **ESP32/Linux 协处理器后端**：经 USB CDC/NCM 将 AWDL 实时时序卸载到外置芯片。
3. **可选的内置网卡按需接管后端**：在严格遵循 `fd-core::policy` 白名单和 `fd-service::watchdog` 事务日志的前提下接入。
4. **Wi-Fi Aware (NAN) 标准后端**：面向 iOS 26+ 及新一代跨平台近场直连。
5. **桌面 UI**：接入 `gpui` 或其他轻量 GUI，以非特权进程通过强类型 IPC 连接 `fd-service`。

## 常用命令

```bash
cargo test
cargo run -p fd-cli -- status
cargo run -p fd-cli -- doctor
cargo run -p fd-cli -- route --same-lan --want-native-airdrop
cargo run -p fd-cli -- sim
cargo run -p fd-cli -- recover
```
