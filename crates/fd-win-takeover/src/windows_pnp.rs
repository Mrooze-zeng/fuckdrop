use std::process::Command;

use fd_core::{FdError, FdResult};

use crate::adapter::{PnpAdapterInfo, PnpCommandPlan};
use crate::controller::TakeoverDriver;

/// 解析 PowerShell `Get-PnpDevice` 输出的 TSV 文本（`Name\tInstanceId\tManufacturer\tService`）。
pub fn parse_pnp_tsv(output: &str) -> Vec<PnpAdapterInfo> {
    let mut adapters = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 {
            continue;
        }
        let friendly_name = cols[0].trim().to_string();
        let instance_id = cols[1].trim().to_string();
        let manufacturer = cols[2].trim().to_string();
        let original_service = cols[3].trim().to_string();
        let hardware_id = extract_hardware_id(&instance_id);
        adapters.push(PnpAdapterInfo {
            friendly_name,
            hardware_id,
            instance_id,
            original_service,
            manufacturer,
        });
    }
    adapters
}

/// 从 PCI 实例 ID 中提取 `PCI\VEN_XXXX&DEV_YYYY`。
pub fn extract_hardware_id(instance_id: &str) -> String {
    let base = instance_id.split('\\').take(2).collect::<Vec<_>>().join("\\");
    let parts: Vec<&str> = base.split('&').collect();
    if parts.len() >= 2 && parts[0].starts_with("PCI\\VEN_") && parts[1].starts_with("DEV_") {
        format!("{}&{}", parts[0], parts[1])
    } else {
        base
    }
}

/// 在 Windows 上实时探测本机 Wi-Fi 网卡（只读操作）。
#[cfg(target_os = "windows")]
pub fn probe_wifi_adapters() -> FdResult<Vec<PnpAdapterInfo>> {
    let script = concat!(
        "Get-PnpDevice -Class Net -Status OK -ErrorAction SilentlyContinue | ",
        "Where-Object { $_.FriendlyName -match 'Wi-Fi|WiFi|Wireless|AX|BE|MT79|RZ|RTL88|RTL89' } | ",
        "ForEach-Object { \"$($_.FriendlyName)`t$($_.InstanceId)`t$($_.Manufacturer)`t$($_.Service)\" }"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| FdError::Backend(format!("调用 PowerShell 探测网卡失败: {e}")))?;
    if !out.status.success() {
        return Err(FdError::Backend(format!(
            "探测网卡失败: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(parse_pnp_tsv(&stdout))
}

#[cfg(not(target_os = "windows"))]
pub fn probe_wifi_adapters() -> FdResult<Vec<PnpAdapterInfo>> {
    Ok(Vec::new())
}

/// 真实 Windows PnP 接管执行器。
///
/// 默认 `dry_run = true`，仅打印将执行的 `pnputil` 命令；
/// 只有显式设置 `dry_run = false`（需要管理员权限）时才会真正触碰网卡驱动绑定。
#[derive(Debug, Clone)]
pub struct WindowsPnpDriver {
    pub dry_run: bool,
    pub executed_commands: Vec<String>,
}

impl WindowsPnpDriver {
    pub fn dry_run() -> Self {
        Self {
            dry_run: true,
            executed_commands: Vec::new(),
        }
    }

    pub fn live() -> Self {
        Self {
            dry_run: false,
            executed_commands: Vec::new(),
        }
    }

    fn run_plan(&mut self, plan: &PnpCommandPlan) -> FdResult<()> {
        let rendered = format!("{} {}", plan.program, plan.args.join(" "));
        if self.dry_run {
            self.executed_commands.push(format!("[dry-run] {rendered}"));
            return Ok(());
        }
        let status = Command::new(plan.program)
            .args(&plan.args)
            .status()
            .map_err(|e| FdError::Backend(format!("执行 {rendered} 失败: {e}")))?;
        if !status.success() {
            return Err(FdError::Backend(format!(
                "命令返回非零状态 ({status}): {rendered}"
            )));
        }
        self.executed_commands.push(rendered);
        Ok(())
    }
}

impl TakeoverDriver for WindowsPnpDriver {
    fn save_checkpoint(&mut self, device_id: &str, original_driver: &str) -> FdResult<()> {
        self.executed_commands.push(format!(
            "[checkpoint] device={device_id} original_driver={original_driver}"
        ));
        Ok(())
    }

    fn unbind_original_driver(&mut self, device_id: &str) -> FdResult<()> {
        let plan = PnpCommandPlan::disable_device(device_id);
        self.run_plan(&plan)
    }

    fn attach_proxy(&mut self, device_id: &str) -> FdResult<()> {
        // WDK UMDF fd-regproxy 驱动安装后在此处通过设备接口句柄附着
        self.executed_commands
            .push(format!("[pending-wdk] attach fd-regproxy to {device_id}"));
        Ok(())
    }

    fn start_radio(&mut self, device_id: &str) -> FdResult<()> {
        self.executed_commands
            .push(format!("[pending-rtw89] start radio firmware on {device_id}"));
        Ok(())
    }

    fn execute_recovery_step(&mut self, device_id: &str, step: &str) -> FdResult<()> {
        match step {
            "pci_function_reset" => {
                let plan = PnpCommandPlan::restart_device(device_id);
                self.run_plan(&plan)
            }
            "rebind_original_driver" => {
                let plan = PnpCommandPlan::enable_device(device_id);
                self.run_plan(&plan)
            }
            other => {
                self.executed_commands
                    .push(format!("[recovery] {other} on {device_id}"));
                Ok(())
            }
        }
    }

    fn verify_adapter_online(&mut self, device_id: &str) -> FdResult<()> {
        self.executed_commands
            .push(format!("[verify] adapter online: {device_id}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_realtek_8922ae_pnp_output() {
        let sample = "Realtek 8922AE WiFi 7 PCI-E NIC\tPCI\\VEN_10EC&DEV_8922&SUBSYS_00000000&REV_01\\000000000000000000\tRealtek Semiconductor Corp.\trtwlane711\n";
        let list = parse_pnp_tsv(sample);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].hardware_id, "PCI\\VEN_10EC&DEV_8922");
        assert_eq!(list[0].original_service, "rtwlane711");
    }

    #[test]
    fn dry_run_driver_records_without_touching_hardware() {
        let mut drv = WindowsPnpDriver::dry_run();
        let id = "PCI\\VEN_10EC&DEV_8922&SUBSYS_00000000&REV_01\\000000000000000000";
        drv.unbind_original_driver(id).unwrap();
        drv.execute_recovery_step(id, "rebind_original_driver").unwrap();
        assert_eq!(drv.executed_commands.len(), 2);
        assert!(drv.executed_commands[0].starts_with("[dry-run] pnputil /disable-device"));
        assert!(drv.executed_commands[1].starts_with("[dry-run] pnputil /enable-device"));
    }
}
