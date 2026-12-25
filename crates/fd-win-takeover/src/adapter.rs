/// Windows PnP 无线网卡元数据快照（用于在接管前完整记录原厂驱动绑定，确保可无损归还）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PnpAdapterInfo {
    pub friendly_name: String,
    pub hardware_id: String,
    pub instance_id: String,
    pub original_service: String,
    pub manufacturer: String,
}

/// 面向 Windows `pnputil` 的受控命令计划。
///
/// 设计为数据结构而非直接拼接执行 shell：支持 `dry-run` 审计、权限审查和单元测试。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PnpCommandPlan {
    pub program: &'static str,
    pub args: Vec<String>,
    pub description: String,
}

impl PnpCommandPlan {
    pub fn disable_device(instance_id: &str) -> Self {
        Self {
            program: "pnputil",
            args: vec!["/disable-device".to_string(), instance_id.to_string()],
            description: "停止原厂驱动对无线网卡的占用".to_string(),
        }
    }

    pub fn enable_device(instance_id: &str) -> Self {
        Self {
            program: "pnputil",
            args: vec!["/enable-device".to_string(), instance_id.to_string()],
            description: "恢复原厂驱动并重新上线无线网卡".to_string(),
        }
    }

    pub fn restart_device(instance_id: &str) -> Self {
        Self {
            program: "pnputil",
            args: vec!["/restart-device".to_string(), instance_id.to_string()],
            description: "执行设备级重启，降低 Code 10 残留概率".to_string(),
        }
    }
}
