use fd_core::{
    FdResult, JournalEntry, RadioLifecycle, RecoveryJournal, RegisterWhitelist, TakeoverTransition,
};
use fd_service::RecoveryWatchdog;

/// 硬件接管底层执行器抽象（区分真实 Windows 执行器与安全 Dry-Run/测试执行器）。
pub trait TakeoverDriver {
    fn save_checkpoint(&mut self, device_id: &str, original_driver: &str) -> FdResult<()>;
    fn unbind_original_driver(&mut self, device_id: &str) -> FdResult<()>;
    fn attach_proxy(&mut self, device_id: &str) -> FdResult<()>;
    fn start_radio(&mut self, device_id: &str) -> FdResult<()>;
    fn execute_recovery_step(&mut self, device_id: &str, step: &str) -> FdResult<()>;
    fn verify_adapter_online(&mut self, device_id: &str) -> FdResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeoverOutcome {
    pub entered_radio_active: bool,
    pub rolled_back: bool,
    pub executed_recovery_steps: Vec<String>,
    pub final_phase: String,
}

/// 受事务日志 + 寄存器白名单 + 自动回滚看门狗保护的内置网卡接管控制器。
pub struct TakeoverController {
    journal: RecoveryJournal,
    whitelist: RegisterWhitelist,
}

impl TakeoverController {
    pub fn new(journal: RecoveryJournal, whitelist: RegisterWhitelist) -> Self {
        Self { journal, whitelist }
    }

    /// 执行完整的“检查白名单 -> 落盘检查点 -> 分步接管 -> 失败自动回滚”闭环。
    pub fn run_session<D, F>(
        &self,
        hardware_id: &str,
        instance_id: &str,
        original_driver: &str,
        requested_dma_bytes: usize,
        driver: &mut D,
        session_body: F,
    ) -> FdResult<TakeoverOutcome>
    where
        D: TakeoverDriver,
        F: FnOnce() -> FdResult<()>,
    {
        // 1. 前置安全校验：不允许未知硬件或超额 DMA 申请触碰设备
        self.whitelist
            .check_dma_allocation(hardware_id, requested_dma_bytes)?;

        // 2. 启动前先清理可能存在的历史崩溃脏状态
        let wd = RecoveryWatchdog::new(self.journal.clone());
        wd.recover_if_needed(|dev, step| driver.execute_recovery_step(dev, step))?;

        let mut lc = RadioLifecycle::new(instance_id, original_driver);

        // 3. 检查点（写入日志先于任何硬件操作）
        lc.apply(TakeoverTransition::SaveCheckpoint)?;
        self.journal
            .write(&JournalEntry::from_lifecycle(&lc, "before_takeover"))?;
        driver.save_checkpoint(instance_id, original_driver)?;

        // 4. 分步接管：任何一步失败立即触发逆序看门狗回滚
        let setup_res = (|| -> FdResult<()> {
            lc.apply(TakeoverTransition::UnbindOriginalDriver)?;
            self.journal
                .write(&JournalEntry::from_lifecycle(&lc, "before_unbind"))?;
            driver.unbind_original_driver(instance_id)?;

            lc.apply(TakeoverTransition::AttachProxy)?;
            self.journal
                .write(&JournalEntry::from_lifecycle(&lc, "before_proxy"))?;
            driver.attach_proxy(instance_id)?;

            lc.apply(TakeoverTransition::StartRadio)?;
            self.journal
                .write(&JournalEntry::from_lifecycle(&lc, "radio_active"))?;
            driver.start_radio(instance_id)?;
            Ok(())
        })();

        if let Err(err) = setup_res {
            let _ = lc.apply(TakeoverTransition::MarkFault);
            let _ = self
                .journal
                .write(&JournalEntry::from_lifecycle(&lc, format!("setup_failed:{err}")));
            let report =
                wd.recover_if_needed(|dev, step| driver.execute_recovery_step(dev, step))?;
            let _ = driver.verify_adapter_online(instance_id);
            return Ok(TakeoverOutcome {
                entered_radio_active: false,
                rolled_back: true,
                executed_recovery_steps: report.executed_steps,
                final_phase: "system_owned".to_string(),
            });
        }

        // 5. 执行 AirDrop / AWDL 传输会话，无论成功或失败都必须完整归还原厂驱动
        let session_res = session_body();

        let _ = lc.apply(TakeoverTransition::BeginRelease);
        let _ = self
            .journal
            .write(&JournalEntry::from_lifecycle(&lc, "releasing"));

        let wd_report = wd.recover_if_needed(|dev, step| driver.execute_recovery_step(dev, step))?;
        driver.verify_adapter_online(instance_id)?;

        // 若会话业务本身出错，在安全归还原厂驱动之后再把状态呈现给上层
        let rolled_back = session_res.is_err();
        Ok(TakeoverOutcome {
            entered_radio_active: true,
            rolled_back,
            executed_recovery_steps: wd_report.executed_steps,
            final_phase: "system_owned".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_core::FdError;

    struct FakeDriver {
        fail_at_start_radio: bool,
        events: Vec<String>,
    }

    impl TakeoverDriver for FakeDriver {
        fn save_checkpoint(&mut self, _device_id: &str, _original_driver: &str) -> FdResult<()> {
            self.events.push("save_checkpoint".to_string());
            Ok(())
        }
        fn unbind_original_driver(&mut self, _device_id: &str) -> FdResult<()> {
            self.events.push("unbind_original_driver".to_string());
            Ok(())
        }
        fn attach_proxy(&mut self, _device_id: &str) -> FdResult<()> {
            self.events.push("attach_proxy".to_string());
            Ok(())
        }
        fn start_radio(&mut self, _device_id: &str) -> FdResult<()> {
            if self.fail_at_start_radio {
                return Err(FdError::Backend("模拟固件加载失败".to_string()));
            }
            self.events.push("start_radio".to_string());
            Ok(())
        }
        fn execute_recovery_step(&mut self, _device_id: &str, step: &str) -> FdResult<()> {
            self.events.push(format!("recover:{step}"));
            Ok(())
        }
        fn verify_adapter_online(&mut self, _device_id: &str) -> FdResult<()> {
            self.events.push("verify_adapter_online".to_string());
            Ok(())
        }
    }

    #[test]
    fn rolls_back_cleanly_when_firmware_start_fails() {
        let dir = std::env::temp_dir().join("fuckdrop_test_rtl8922ae_rollback");
        let journal = RecoveryJournal::new(dir.join("state.journal"));
        let ctrl = TakeoverController::new(journal.clone(), RegisterWhitelist::with_default_profiles());
        let mut drv = FakeDriver {
            fail_at_start_radio: true,
            events: Vec::new(),
        };

        let outcome = ctrl
            .run_session(
                "PCI\\VEN_10EC&DEV_8922",
                "PCI\\VEN_10EC&DEV_8922&SUBSYS_00000000&REV_01\\000000000000000000",
                "rtwlane711",
                4 * 1024 * 1024,
                &mut drv,
                || Ok(()),
            )
            .unwrap();

        assert!(!outcome.entered_radio_active);
        assert!(outcome.rolled_back);
        assert_eq!(outcome.final_phase, "system_owned");
        assert!(outcome
            .executed_recovery_steps
            .iter()
            .any(|s| s == "rebind_original_driver"));
        assert!(journal.read().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_excessive_dma_before_touching_hardware() {
        let dir = std::env::temp_dir().join("fuckdrop_test_rtl8922ae_dma");
        let journal = RecoveryJournal::new(dir.join("state.journal"));
        let ctrl = TakeoverController::new(journal, RegisterWhitelist::with_default_profiles());
        let mut drv = FakeDriver {
            fail_at_start_radio: false,
            events: Vec::new(),
        };

        let err = ctrl
            .run_session(
                "PCI\\VEN_10EC&DEV_8922",
                "PCI\\VEN_10EC&DEV_8922&SUBSYS_00000000&REV_01\\000000000000000000",
                "rtwlane711",
                128 * 1024 * 1024,
                &mut drv,
                || Ok(()),
            )
            .unwrap_err();

        assert!(matches!(err, FdError::PolicyDenied(_)));
        assert!(drv.events.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
