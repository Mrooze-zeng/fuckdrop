use fd_core::{RouteCandidate, TransportMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendDescriptor {
    pub id: String,
    pub label: String,
    pub mode: TransportMode,
    pub available: bool,
    pub estimated_mbps: u32,
    pub requires_user_consent: bool,
    pub note: String,
}

impl BackendDescriptor {
    pub fn to_candidate(&self) -> RouteCandidate {
        RouteCandidate {
            mode: self.mode,
            available: self.available,
            estimated_mbps: self.estimated_mbps,
            requires_user_consent: self.requires_user_consent,
        }
    }
}

/// 无线/传输后端注册表。
#[derive(Debug, Default)]
pub struct BackendRegistry {
    descriptors: Vec<BackendDescriptor>,
}

impl BackendRegistry {
    pub fn new() -> Self {
        Self {
            descriptors: Vec::new(),
        }
    }

    /// 默认环境清单（真实硬件探测尚未接入的后端如实标记为 `available: false`）。
    pub fn default_probe() -> Self {
        let mut reg = Self::new();
        reg.register(BackendDescriptor {
            id: "lan-direct".to_string(),
            label: "LAN 加密直传 (std::net TCP)".to_string(),
            mode: TransportMode::LanDirect,
            available: true,
            estimated_mbps: 800,
            requires_user_consent: false,
            note: "默认首选，零驱动风险，主网卡满速".to_string(),
        });
        reg.register(BackendDescriptor {
            id: "wifi-aware-nan".to_string(),
            label: "Wi-Fi Aware / NAN (预留)".to_string(),
            mode: TransportMode::WifiAwareNan,
            available: false,
            estimated_mbps: 300,
            requires_user_consent: false,
            note: "面向 iOS 26+ 及支持 NAN 的驱动，待接入平台 API".to_string(),
        });
        reg.register(BackendDescriptor {
            id: "esp32-coprocessor".to_string(),
            label: "外置协处理器 (ESP32 / Linux SBC)".to_string(),
            mode: TransportMode::ExternalCoprocessor,
            available: false,
            estimated_mbps: 150,
            requires_user_consent: false,
            note: "未检测到已连接协处理器".to_string(),
        });
        reg.register(BackendDescriptor {
            id: "usb-winusb-awdl".to_string(),
            label: "专用 USB 网卡 AWDL (WinUSB)".to_string(),
            mode: TransportMode::DedicatedUsbAwdl,
            available: false,
            estimated_mbps: 250,
            requires_user_consent: false,
            note: "待接入 nusb/WinUSB 驱动后端".to_string(),
        });
        reg.register(BackendDescriptor {
            id: "builtin-takeover".to_string(),
            label: "内置网卡按需接管 (兜底)".to_string(),
            mode: TransportMode::BuiltInOnDemandTakeover,
            available: false,
            estimated_mbps: 180,
            requires_user_consent: true,
            note: "受 fd-core 白名单与看门狗事务日志保护，默认关闭".to_string(),
        });
        reg
    }

    pub fn register(&mut self, descriptor: BackendDescriptor) {
        self.descriptors.push(descriptor);
    }

    pub fn list(&self) -> &[BackendDescriptor] {
        &self.descriptors
    }

    pub fn candidates(&self) -> Vec<RouteCandidate> {
        self.descriptors.iter().map(|d| d.to_candidate()).collect()
    }
}
