# fd-regproxy (UMDF 2.x 受白名单约束代理驱动骨架)

相比 NekoDrop 中暴露任意 BAR 偏移读写的 `regproxy`，`fd-regproxy` 将以下校验**下沉到驱动层本身**：
- 仅允许白名单内的 `(vendor_id, device_id)`（当前默认配置：`10EC:8922` Realtek RTL8922AE）；
- 严格校验 `bar_index`、偏移范围、访问宽度（1/2/4 字节）、地址对齐与只读属性；
- 强制约束 DMA 分配预算上限（当前默认上限 16 MiB）。

## 文件说明
- `fd_regproxy_ioctl.h`：强类型 IOCTL 定义与请求结构。
- `fd_regproxy_policy.h`：与 `fd-core::policy` 语义一致的 C 白名单策略头文件。
- `fd_regproxy.c`：UMDF 2.x 入口骨架（定义 `FD_REGPROXY_HAVE_WDK` 后接入 WDK 编译）。

## 构建前提
1. Visual Studio Build Tools 2026（已安装）
2. Windows WDK（与已装 Windows SDK `10.0.26100.0` / `10.0.28000.0` 匹配的版本）
3. 核对并填入 `rtw89_8922ae` 实际需要访问的 MMIO 窗口偏移后再启用实机测试。
