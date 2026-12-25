use crate::adapter::{PnpAdapterInfo, PnpCommandPlan};

pub const RTL8922AE_HW_ID: &str = "PCI\\VEN_10EC&DEV_8922";
pub const RTL8922AE_SERVICE: &str = "rtwlane711";

/// Realtek RTL8922AE (Wi-Fi 7 PCIe) 专属按需接管规格。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rtl8922aeSpec {
    pub adapter: PnpAdapterInfo,
    pub firmware_candidates: Vec<&'static str>,
    pub supports_concurrent_sta: bool,
    pub notes: Vec<&'static str>,
}

/// 生成与本机探测结果匹配的默认 RTL8922AE 配置。
pub fn rtl8922ae_default_spec(instance_id: impl Into<String>) -> Rtl8922aeSpec {
    Rtl8922aeSpec {
        adapter: PnpAdapterInfo {
            friendly_name: "Realtek 8922AE WiFi 7 PCI-E NIC".to_string(),
            hardware_id: RTL8922AE_HW_ID.to_string(),
            instance_id: instance_id.into(),
            original_service: RTL8922AE_SERVICE.to_string(),
            manufacturer: "Realtek Semiconductor Corp.".to_string(),
        },
        firmware_candidates: vec!["rtw8922a_fw.bin", "rtw8922a_fw-4.bin"],
        // RTL8922AE 目前走按需接管（On-Demand），避免不稳定并发切信道导致固件死锁
        supports_concurrent_sta: false,
        notes: vec![
            "按需接管期间原厂 rtwlane711 Wi-Fi 会暂时断开，传输完成后立即归还",
            "每次进入接管前强制写入 RecoveryJournal，异常退出由独立看门狗回滚",
            "MMIO 访问受 fd-core::RegisterWhitelist 白名单与 DMA 预算双重限制",
            "实机写操作默认禁用，必须显式授权并对齐 rtw89_8922ae 寄存器偏移表后再开启",
        ],
    }
}

impl Rtl8922aeSpec {
    pub fn takeover_steps(&self) -> Vec<PnpCommandPlan> {
        vec![
            PnpCommandPlan::disable_device(&self.adapter.instance_id),
            PnpCommandPlan {
                program: "fd-regproxy",
                args: vec![
                    "--attach".to_string(),
                    self.adapter.hardware_id.clone(),
                    "--policy".to_string(),
                    "whitelist".to_string(),
                ],
                description: "附着受白名单限制的 UMDF 代理层".to_string(),
            },
            PnpCommandPlan {
                program: "fd-rtw89-radio",
                args: vec![
                    "--fw".to_string(),
                    self.firmware_candidates[0].to_string(),
                    "--mode".to_string(),
                    "awdl-on-demand".to_string(),
                ],
                description: "加载 rtw8922a 固件并启动 AWDL 原始帧收发".to_string(),
            },
        ]
    }

    pub fn recovery_steps(&self) -> Vec<PnpCommandPlan> {
        vec![
            PnpCommandPlan {
                program: "fd-rtw89-radio",
                args: vec!["--quiesce-dma".to_string(), "--stop".to_string()],
                description: "静默 DMA 环并停止 rtw8922a 固件".to_string(),
            },
            PnpCommandPlan {
                program: "fd-regproxy",
                args: vec!["--detach".to_string()],
                description: "卸载 UMDF 代理层".to_string(),
            },
            PnpCommandPlan::restart_device(&self.adapter.instance_id),
            PnpCommandPlan::enable_device(&self.adapter.instance_id),
        ]
    }
}
