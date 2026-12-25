use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{FdError, FdResult};
use crate::state::{RadioLifecycle, TakeoverPhase};

/// 持久化恢复日志条目（纯文本 KV 行格式，零外部序列化依赖，便于人工排障与审计）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub device_id: String,
    pub original_driver: String,
    pub phase: TakeoverPhase,
    pub generation: u64,
    pub reason: String,
}

impl JournalEntry {
    pub fn from_lifecycle(lc: &RadioLifecycle, reason: impl Into<String>) -> Self {
        Self {
            device_id: lc.device_id.clone(),
            original_driver: lc.original_driver.clone(),
            phase: lc.phase,
            generation: lc.generation,
            reason: reason.into(),
        }
    }

    pub fn encode(&self) -> String {
        format!(
            "device_id={}\noriginal_driver={}\nphase={}\ngeneration={}\nreason={}\n",
            self.device_id,
            self.original_driver,
            self.phase.as_str(),
            self.generation,
            self.reason.replace('\n', " ")
        )
    }

    pub fn decode(raw: &str) -> FdResult<Self> {
        let mut device_id = None;
        let mut original_driver = None;
        let mut phase = None;
        let mut generation = None;
        let mut reason = String::new();

        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| FdError::JournalCorrupt(format!("无法解析日志行: {line}")))?;
            match k {
                "device_id" => device_id = Some(v.to_string()),
                "original_driver" => original_driver = Some(v.to_string()),
                "phase" => {
                    phase = TakeoverPhase::from_str_name(v);
                    if phase.is_none() {
                        return Err(FdError::JournalCorrupt(format!("未知阶段: {v}")));
                    }
                }
                "generation" => {
                    generation = Some(
                        v.parse::<u64>()
                            .map_err(|_| FdError::JournalCorrupt(format!("非法版本号: {v}")))?,
                    );
                }
                "reason" => reason = v.to_string(),
                _ => {}
            }
        }

        Ok(Self {
            device_id: device_id
                .ok_or_else(|| FdError::JournalCorrupt("缺少 device_id".to_string()))?,
            original_driver: original_driver
                .ok_or_else(|| FdError::JournalCorrupt("缺少 original_driver".to_string()))?,
            phase: phase.ok_or_else(|| FdError::JournalCorrupt("缺少 phase".to_string()))?,
            generation: generation
                .ok_or_else(|| FdError::JournalCorrupt("缺少 generation".to_string()))?,
            reason,
        })
    }

    pub fn into_lifecycle(self) -> RadioLifecycle {
        RadioLifecycle {
            device_id: self.device_id,
            original_driver: self.original_driver,
            phase: self.phase,
            generation: self.generation,
        }
    }
}

/// 原子写入的崩溃恢复日志。
///
/// 每次修改原厂驱动绑定前先写入临时文件并重命名覆盖，确保断电或强杀后看门狗可读到一致状态。
#[derive(Debug, Clone)]
pub struct RecoveryJournal {
    path: PathBuf,
}

impl RecoveryJournal {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, entry: &JournalEntry) -> FdResult<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| FdError::JournalIo(format!("创建日志目录失败: {e}")))?;
            }
        }
        let tmp_path = self.path.with_extension("tmp");
        fs::write(&tmp_path, entry.encode())
            .map_err(|e| FdError::JournalIo(format!("写入临时日志失败: {e}")))?;
        fs::rename(&tmp_path, &self.path)
            .map_err(|e| FdError::JournalIo(format!("原子替换日志失败: {e}")))?;
        Ok(())
    }

    pub fn read(&self) -> FdResult<Option<JournalEntry>> {
        if !self.path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&self.path)
            .map_err(|e| FdError::JournalIo(format!("读取日志失败: {e}")))?;
        Ok(Some(JournalEntry::decode(&raw)?))
    }

    pub fn clear(&self) -> FdResult<()> {
        if self.path.exists() {
            fs::remove_file(&self.path)
                .map_err(|e| FdError::JournalIo(format!("清理日志失败: {e}")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_roundtrip_and_clear() {
        let dir = std::env::temp_dir().join("fuckdrop_test_journal");
        let path = dir.join("radio_state.journal");
        let journal = RecoveryJournal::new(&path);

        let entry = JournalEntry {
            device_id: "PCI\\VEN_14C3&DEV_0616".to_string(),
            original_driver: "mtkwl6ex".to_string(),
            phase: TakeoverPhase::RadioActive,
            generation: 4,
            reason: "airdrop_session".to_string(),
        };
        journal.write(&entry).unwrap();

        let loaded = journal.read().unwrap().expect("应存在日志");
        assert_eq!(loaded, entry);

        journal.clear().unwrap();
        assert!(journal.read().unwrap().is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
