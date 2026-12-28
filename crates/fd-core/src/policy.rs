use crate::error::{FdError, FdResult};

/// 受控寄存器区间，替代 NekoDrop `regproxy` 中宽松的任意 BAR 偏移读写。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterRange {
    pub bar_index: u8,
    pub start_offset: u32,
    pub end_offset: u32,
    pub allow_write: bool,
}

impl RegisterRange {
    pub fn contains(&self, bar_index: u8, offset: u32, width: u32, is_write: bool) -> bool {
        if self.bar_index != bar_index {
            return false;
        }
        if is_write && !self.allow_write {
            return false;
        }
        let end = match offset.checked_add(width) {
            Some(v) => v,
            None => return false,
        };
        offset >= self.start_offset && end <= self.end_offset
    }
}

/// 网卡安全配置档：按硬件 ID 绑定最小允许的寄存器与 DMA 上限。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceProfile {
    pub hardware_id: String,
    pub name: String,
    pub max_dma_bytes: usize,
    pub allowed_ranges: Vec<RegisterRange>,
}

/// 最小权限寄存器访问白名单校验器。
#[derive(Debug, Clone, Default)]
pub struct RegisterWhitelist {
    profiles: Vec<DeviceProfile>,
}

impl RegisterWhitelist {
    pub fn new() -> Self {
        Self {
            profiles: Vec::new(),
        }
    }

    /// 内置默认最小白名单示例（按实际驱动适配逐步补齐偏移）。
    pub fn with_default_profiles() -> Self {
        let mut wl = Self::new();
        wl.register(DeviceProfile {
            hardware_id: "PCI\\VEN_8086&DEV_2725".to_string(),
            name: "Intel AX210".to_string(),
            max_dma_bytes: 16 * 1024 * 1024,
            allowed_ranges: vec![
                // CSR / 控制状态寄存器（示例受控窗口）
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0x0000,
                    end_offset: 0x0400,
                    allow_write: true,
                },
                // 仅允许读取的设备信息窗口
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0x0400,
                    end_offset: 0x0500,
                    allow_write: false,
                },
            ],
        });
        wl.register(DeviceProfile {
            hardware_id: "PCI\\VEN_10EC&DEV_8922".to_string(),
            name: "Realtek 8922AE WiFi 7 (rtwlane711)".to_string(),
            max_dma_bytes: 16 * 1024 * 1024,
            allowed_ranges: vec![
                // 已对齐 Linux rtw89/reg.h BE 系统上电控制窗口 (SYS_ISO_CTRL..WCPU_FW_CTRL)
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0x0000,
                    end_offset: 0x0200,
                    allow_write: true,
                },
                // 已对齐 Linux rtw89/reg.h BE HAXI/DMA 控制窗口 (HAXI_INIT_CFG1=0xB000, HAXI_DMA_STOP1=0xB010)
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0xB000,
                    end_offset: 0xB100,
                    allow_write: true,
                },
                // 仅允许读取的设备状态/信息窗口
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0x0200,
                    end_offset: 0x0400,
                    allow_write: false,
                },
                // R_BE_AFE_ON_CTRL1 (0x0244): 仅允许清除 B_BE_REG_CK_MON_CK960M_EN
                RegisterRange {
                    bar_index: 0,
                    start_offset: 0x0244,
                    end_offset: 0x0248,
                    allow_write: true,
                },
            ],
        });
        wl
    }

    pub fn register(&mut self, profile: DeviceProfile) {
        self.profiles.push(profile);
    }

    pub fn check_register_access(
        &self,
        hardware_id: &str,
        bar_index: u8,
        offset: u32,
        width: u32,
        is_write: bool,
    ) -> FdResult<()> {
        if !matches!(width, 1 | 2 | 4) {
            return Err(FdError::PolicyDenied(format!(
                "非法的寄存器访问宽度: {width}"
            )));
        }
        if offset % width != 0 {
            return Err(FdError::PolicyDenied(format!(
                "未对齐的寄存器访问: offset=0x{offset:x}, width={width}"
            )));
        }
        let profile = self
            .profiles
            .iter()
            .find(|p| p.hardware_id.eq_ignore_ascii_case(hardware_id))
            .ok_or_else(|| {
                FdError::PolicyDenied(format!("未知硬件 ID，拒绝裸寄存器访问: {hardware_id}"))
            })?;

        let permitted = profile
            .allowed_ranges
            .iter()
            .any(|r| r.contains(bar_index, offset, width, is_write));

        if permitted {
            Ok(())
        } else {
            Err(FdError::PolicyDenied(format!(
                "寄存器访问越界或只读拒绝: device={}, bar={bar_index}, offset=0x{offset:x}, write={is_write}",
                profile.name
            )))
        }
    }

    pub fn check_dma_allocation(&self, hardware_id: &str, bytes: usize) -> FdResult<()> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.hardware_id.eq_ignore_ascii_case(hardware_id))
            .ok_or_else(|| {
                FdError::PolicyDenied(format!("未知硬件 ID，拒绝 DMA 分配: {hardware_id}"))
            })?;

        if bytes == 0 || bytes > profile.max_dma_bytes {
            return Err(FdError::PolicyDenied(format!(
                "DMA 分配大小超出安全上限: requested={bytes}, max={}",
                profile.max_dma_bytes
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_whitelisted_and_blocks_arbitrary_bar_writes() {
        let wl = RegisterWhitelist::with_default_profiles();
        assert!(wl
            .check_register_access("PCI\\VEN_8086&DEV_2725", 0, 0x20, 4, true)
            .is_ok());
        // 只读区域禁止写入
        assert!(wl
            .check_register_access("PCI\\VEN_8086&DEV_2725", 0, 0x410, 4, true)
            .is_err());
        assert!(wl
            .check_register_access("PCI\\VEN_8086&DEV_2725", 0, 0x410, 4, false)
            .is_ok());
        // 越界偏移禁止
        assert!(wl
            .check_register_access("PCI\\VEN_8086&DEV_2725", 0, 0x9000, 4, true)
            .is_err());
        // 未对齐禁止
        assert!(wl
            .check_register_access("PCI\\VEN_8086&DEV_2725", 0, 0x22, 4, false)
            .is_err());
        // 未知硬件禁止
        assert!(wl
            .check_register_access("PCI\\VEN_9999&DEV_0001", 0, 0x0, 4, false)
            .is_err());
    }

    #[test]
    fn enforces_dma_budget() {
        let wl = RegisterWhitelist::with_default_profiles();
        assert!(wl
            .check_dma_allocation("PCI\\VEN_8086&DEV_2725", 4 * 1024 * 1024)
            .is_ok());
        assert!(wl
            .check_dma_allocation("PCI\\VEN_8086&DEV_2725", 64 * 1024 * 1024)
            .is_err());
    }
}
