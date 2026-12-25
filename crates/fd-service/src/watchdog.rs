use fd_core::{FdResult, RecoveryJournal, TakeoverTransition};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    pub had_dirty_state: bool,
    pub device_id: Option<String>,
    pub previous_phase: Option<String>,
    pub executed_steps: Vec<String>,
}

/// 独立崩溃恢复看门狗。
///
/// 在服务重启、系统启动或用户手动执行 `fd-cli recover` 时读取原子日志，
/// 若发现网卡停留在任何非 `SystemOwned` 状态，立即按逆序计划幂等回滚并清理日志。
pub struct RecoveryWatchdog {
    journal: RecoveryJournal,
}

impl RecoveryWatchdog {
    pub fn new(journal: RecoveryJournal) -> Self {
        Self { journal }
    }

    pub fn recover_if_needed<F>(&self, mut executor: F) -> FdResult<RecoveryReport>
    where
        F: FnMut(&str, &str) -> FdResult<()>,
    {
        let Some(entry) = self.journal.read()? else {
            return Ok(RecoveryReport {
                had_dirty_state: false,
                device_id: None,
                previous_phase: None,
                executed_steps: Vec::new(),
            });
        };

        if !entry.phase.needs_recovery() {
            self.journal.clear()?;
            return Ok(RecoveryReport {
                had_dirty_state: false,
                device_id: Some(entry.device_id),
                previous_phase: Some(entry.phase.as_str().to_string()),
                executed_steps: Vec::new(),
            });
        }

        let mut lc = entry.into_lifecycle();
        let prev_phase = lc.phase.as_str().to_string();
        let device_id = lc.device_id.clone();
        let plan = lc.rollback_plan();
        let mut executed = Vec::with_capacity(plan.len());

        for step in plan {
            executor(&device_id, step)?;
            executed.push(step.to_string());
        }

        lc.apply(TakeoverTransition::ResetToSystem)?;
        self.journal.clear()?;

        Ok(RecoveryReport {
            had_dirty_state: true,
            device_id: Some(device_id),
            previous_phase: Some(prev_phase),
            executed_steps: executed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_core::{JournalEntry, TakeoverPhase};

    #[test]
    fn watchdog_recovers_dirty_radio_state() {
        let dir = std::env::temp_dir().join("fuckdrop_test_watchdog");
        let journal = RecoveryJournal::new(dir.join("state.journal"));
        journal
            .write(&JournalEntry {
                device_id: "PCI\\VEN_14C3&DEV_0616".to_string(),
                original_driver: "mtkwl6ex".to_string(),
                phase: TakeoverPhase::RadioActive,
                generation: 4,
                reason: "simulated_crash".to_string(),
            })
            .unwrap();

        let wd = RecoveryWatchdog::new(journal.clone());
        let mut log = Vec::new();
        let report = wd
            .recover_if_needed(|dev, step| {
                log.push(format!("{dev}:{step}"));
                Ok(())
            })
            .unwrap();

        assert!(report.had_dirty_state);
        assert_eq!(report.previous_phase.as_deref(), Some("radio_active"));
        assert!(report
            .executed_steps
            .iter()
            .any(|s| s == "rebind_original_driver"));
        assert!(journal.read().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
