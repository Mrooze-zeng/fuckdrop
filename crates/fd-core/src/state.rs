use crate::error::{FdError, FdResult};

/// 无线网卡接管生命周期阶段。
///
/// 设计目标：把 NekoDrop 中容易引发 Code 10 的“解绑 -> 接管 -> 归还”
/// 拆分为严格幂等、可审计、可由独立看门狗按逆序回滚的阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeoverPhase {
    /// 网卡由系统原厂驱动正常管理
    SystemOwned,
    /// 已记录原厂驱动绑定信息并创建恢复检查点
    CheckpointSaved,
    /// 已停止系统侧网络接口并解除原厂驱动绑定
    DriverUnbound,
    /// 代理层（WinUSB / 收敛后的 UMDF 代理）已附着
    ProxyAttached,
    /// 用户态射频固件已加载并就绪
    RadioActive,
    /// 正在停止射频并卸载代理，准备归还
    Releasing,
    /// 异常故障态（必须由看门狗执行 reset + rebind）
    Faulted,
}

impl TakeoverPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SystemOwned => "system_owned",
            Self::CheckpointSaved => "checkpoint_saved",
            Self::DriverUnbound => "driver_unbound",
            Self::ProxyAttached => "proxy_attached",
            Self::RadioActive => "radio_active",
            Self::Releasing => "releasing",
            Self::Faulted => "faulted",
        }
    }

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s {
            "system_owned" => Some(Self::SystemOwned),
            "checkpoint_saved" => Some(Self::CheckpointSaved),
            "driver_unbound" => Some(Self::DriverUnbound),
            "proxy_attached" => Some(Self::ProxyAttached),
            "radio_active" => Some(Self::RadioActive),
            "releasing" => Some(Self::Releasing),
            "faulted" => Some(Self::Faulted),
            _ => None,
        }
    }

    /// 指示崩溃后是否需要独立看门狗执行恢复动作。
    pub fn needs_recovery(&self) -> bool {
        !matches!(self, Self::SystemOwned)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeoverTransition {
    SaveCheckpoint,
    UnbindOriginalDriver,
    AttachProxy,
    StartRadio,
    BeginRelease,
    CompleteRelease,
    MarkFault,
    ResetToSystem,
}

impl TakeoverTransition {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SaveCheckpoint => "save_checkpoint",
            Self::UnbindOriginalDriver => "unbind_original_driver",
            Self::AttachProxy => "attach_proxy",
            Self::StartRadio => "start_radio",
            Self::BeginRelease => "begin_release",
            Self::CompleteRelease => "complete_release",
            Self::MarkFault => "mark_fault",
            Self::ResetToSystem => "reset_to_system",
        }
    }
}

/// 驱动接管状态机。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioLifecycle {
    pub device_id: String,
    pub original_driver: String,
    pub phase: TakeoverPhase,
    pub generation: u64,
}

impl RadioLifecycle {
    pub fn new(device_id: impl Into<String>, original_driver: impl Into<String>) -> Self {
        Self {
            device_id: device_id.into(),
            original_driver: original_driver.into(),
            phase: TakeoverPhase::SystemOwned,
            generation: 0,
        }
    }

    pub fn apply(&mut self, transition: TakeoverTransition) -> FdResult<TakeoverPhase> {
        let next = match (self.phase, transition) {
            (TakeoverPhase::SystemOwned, TakeoverTransition::SaveCheckpoint) => {
                TakeoverPhase::CheckpointSaved
            }
            (TakeoverPhase::CheckpointSaved, TakeoverTransition::UnbindOriginalDriver) => {
                TakeoverPhase::DriverUnbound
            }
            (TakeoverPhase::DriverUnbound, TakeoverTransition::AttachProxy) => {
                TakeoverPhase::ProxyAttached
            }
            (TakeoverPhase::ProxyAttached, TakeoverTransition::StartRadio) => {
                TakeoverPhase::RadioActive
            }
            (TakeoverPhase::RadioActive, TakeoverTransition::BeginRelease)
            | (TakeoverPhase::ProxyAttached, TakeoverTransition::BeginRelease)
            | (TakeoverPhase::DriverUnbound, TakeoverTransition::BeginRelease)
            | (TakeoverPhase::CheckpointSaved, TakeoverTransition::BeginRelease) => {
                TakeoverPhase::Releasing
            }
            (TakeoverPhase::Releasing, TakeoverTransition::CompleteRelease) => {
                TakeoverPhase::SystemOwned
            }
            // 任何非 SystemOwned 状态都允许进入 Faulted，以便统一走恢复链路
            (_, TakeoverTransition::MarkFault) => TakeoverPhase::Faulted,
            // 幂等复位：允许 Faulted / Releasing / 任意中间态恢复到 SystemOwned
            (_, TakeoverTransition::ResetToSystem) => TakeoverPhase::SystemOwned,
            (current, action) => {
                return Err(FdError::InvalidTransition {
                    from: current.as_str().to_string(),
                    action: action.as_str().to_string(),
                });
            }
        };

        self.phase = next;
        self.generation += 1;
        Ok(next)
    }

    /// 根据当前状态生成需要逆序执行的恢复步骤，避免“半解绑”或遗留 Code 10。
    pub fn rollback_plan(&self) -> Vec<&'static str> {
        match self.phase {
            TakeoverPhase::SystemOwned => vec![],
            TakeoverPhase::CheckpointSaved => vec!["discard_checkpoint"],
            TakeoverPhase::DriverUnbound => vec!["pci_function_reset", "rebind_original_driver"],
            TakeoverPhase::ProxyAttached => {
                vec!["detach_proxy", "pci_function_reset", "rebind_original_driver"]
            }
            TakeoverPhase::RadioActive => vec![
                "quiesce_dma_rings",
                "stop_radio_firmware",
                "detach_proxy",
                "pci_function_reset",
                "rebind_original_driver",
            ],
            TakeoverPhase::Releasing | TakeoverPhase::Faulted => vec![
                "quiesce_dma_rings",
                "detach_proxy",
                "pci_function_reset",
                "rebind_original_driver",
                "verify_adapter_online",
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_takeover_and_release_cycle() {
        let mut lc = RadioLifecycle::new("PCI\\VEN_8086&DEV_2725", "Netwtw10");
        assert_eq!(lc.phase, TakeoverPhase::SystemOwned);
        assert!(lc.rollback_plan().is_empty());

        lc.apply(TakeoverTransition::SaveCheckpoint).unwrap();
        lc.apply(TakeoverTransition::UnbindOriginalDriver).unwrap();
        lc.apply(TakeoverTransition::AttachProxy).unwrap();
        lc.apply(TakeoverTransition::StartRadio).unwrap();
        assert_eq!(lc.phase, TakeoverPhase::RadioActive);
        assert!(lc.phase.needs_recovery());

        let plan = lc.rollback_plan();
        assert_eq!(plan[0], "quiesce_dma_rings");
        assert_eq!(plan.last(), Some(&"rebind_original_driver"));

        lc.apply(TakeoverTransition::BeginRelease).unwrap();
        lc.apply(TakeoverTransition::CompleteRelease).unwrap();
        assert_eq!(lc.phase, TakeoverPhase::SystemOwned);
        assert!(!lc.phase.needs_recovery());
        assert_eq!(lc.generation, 6);
    }

    #[test]
    fn rejects_skipping_checkpoint() {
        let mut lc = RadioLifecycle::new("PCI\\VEN_14C3&DEV_0616", "mtkwl6ex");
        let err = lc
            .apply(TakeoverTransition::UnbindOriginalDriver)
            .unwrap_err();
        assert!(matches!(err, FdError::InvalidTransition { .. }));
    }

    #[test]
    fn fault_can_always_reset_to_system() {
        let mut lc = RadioLifecycle::new("PCI\\VEN_14C3&DEV_0616", "mtkwl6ex");
        lc.apply(TakeoverTransition::SaveCheckpoint).unwrap();
        lc.apply(TakeoverTransition::MarkFault).unwrap();
        assert!(lc.phase.needs_recovery());
        lc.apply(TakeoverTransition::ResetToSystem).unwrap();
        assert_eq!(lc.phase, TakeoverPhase::SystemOwned);
    }
}
