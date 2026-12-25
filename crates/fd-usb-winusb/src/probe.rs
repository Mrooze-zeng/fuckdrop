#[cfg(target_os = "windows")]
use std::process::Command;

#[cfg(target_os = "windows")]
use fd_core::FdError;
use fd_core::FdResult;

use crate::catalog::{SupportedUsbAdapter, find_supported};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedUsbDevice {
    pub friendly_name: String,
    pub instance_id: String,
    pub service: String,
    pub vid: u16,
    pub pid: u16,
    pub supported: Option<SupportedUsbAdapter>,
}

impl DetectedUsbDevice {
    pub fn is_winusb_bound(&self) -> bool {
        self.service.eq_ignore_ascii_case("WINUSB")
    }
}

fn parse_hex_after(s: &str, key: &str) -> Option<u16> {
    let idx = s.find(key)?;
    let rest = &s[idx + key.len()..];
    if rest.len() < 4 {
        return None;
    }
    u16::from_str_radix(&rest[..4], 16).ok()
}

/// 解析 PowerShell USB `Get-PnpDevice` TSV 输出（`Name\tInstanceId\tService`）。
pub fn parse_usb_pnp_tsv(output: &str) -> Vec<DetectedUsbDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let friendly_name = cols[0].trim().to_string();
        let instance_id = cols[1].trim().to_string();
        let service = cols[2].trim().to_string();
        let upper = instance_id.to_ascii_uppercase();
        if let (Some(vid), Some(pid)) = (parse_hex_after(&upper, "VID_"), parse_hex_after(&upper, "PID_")) {
            let supported = find_supported(vid, pid);
            if supported.is_some()
                || friendly_name.to_ascii_lowercase().contains("wireless")
                || friendly_name.to_ascii_lowercase().contains("wi-fi")
                || friendly_name.to_ascii_lowercase().contains("wifi")
                || friendly_name.to_ascii_lowercase().contains("802.11")
            {
                devices.push(DetectedUsbDevice {
                    friendly_name,
                    instance_id,
                    service,
                    vid,
                    pid,
                    supported,
                });
            }
        }
    }
    devices
}

/// 只读扫描本机当前已插入的兼容 USB 无线网卡（绝不影响内置网卡与 VPN）。
#[cfg(target_os = "windows")]
pub fn probe_usb_adapters() -> FdResult<Vec<DetectedUsbDevice>> {
    let script = concat!(
        "Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | ",
        "Where-Object { $_.InstanceId -like 'USB\\VID_*' } | ",
        "ForEach-Object { \"$($_.FriendlyName)`t$($_.InstanceId)`t$($_.Service)\" }"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| FdError::Backend(format!("扫描 USB 设备失败: {e}")))?;
    if !out.status.success() {
        return Err(FdError::Backend(format!(
            "扫描 USB 设备返回错误: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(parse_usb_pnp_tsv(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(not(target_os = "windows"))]
pub fn probe_usb_adapters() -> FdResult<Vec<DetectedUsbDevice>> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_usb_and_winusb_status() {
        let sample = "TP-Link Archer T3U Nano\tUSB\\VID_2357&PID_011E\\00E04C0001\tWINUSB\nUSB Mouse\tUSB\\VID_046D&PID_C077\\1234\tHidUsb\n";
        let list = parse_usb_pnp_tsv(sample);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].vid, 0x2357);
        assert_eq!(list[0].pid, 0x011E);
        assert!(list[0].is_winusb_bound());
        assert!(list[0].supported.is_some());
    }
}
