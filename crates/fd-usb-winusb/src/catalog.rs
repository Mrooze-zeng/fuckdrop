/// 常见适合走用户态 WinUSB 驱动、专门跑 AWDL 原始帧收发的 USB 无线网卡芯片清单。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedUsbAdapter {
    pub vid: u16,
    pub pid: u16,
    pub chipset: &'static str,
    pub example_model: &'static str,
    pub supports_5ghz: bool,
}

const CATALOG: &[SupportedUsbAdapter] = &[
    SupportedUsbAdapter {
        vid: 0x2357,
        pid: 0x011E,
        chipset: "RTL8812BU / RTL8822BU",
        example_model: "TP-Link Archer T3U / T3U Nano",
        supports_5ghz: true,
    },
    SupportedUsbAdapter {
        vid: 0x0BDA,
        pid: 0xB812,
        chipset: "RTL8812BU / RTL8822BU",
        example_model: "Realtek 8812BU Reference USB",
        supports_5ghz: true,
    },
    SupportedUsbAdapter {
        vid: 0x0BDA,
        pid: 0x8812,
        chipset: "RTL8812AU",
        example_model: "Realtek 8812AU 802.11ac USB",
        supports_5ghz: true,
    },
    SupportedUsbAdapter {
        vid: 0x0E8D,
        pid: 0x7612,
        chipset: "MT7612U",
        example_model: "MediaTek MT7612U Dual-Band USB",
        supports_5ghz: true,
    },
];

pub fn supported_adapters() -> &'static [SupportedUsbAdapter] {
    CATALOG
}

pub fn find_supported(vid: u16, pid: u16) -> Option<SupportedUsbAdapter> {
    CATALOG.iter().copied().find(|a| a.vid == vid && a.pid == pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_known_archer_t3u_nano() {
        let hit = find_supported(0x2357, 0x011E).expect("应命中 Archer T3U Nano");
        assert!(hit.supports_5ghz);
        assert!(find_supported(0xFFFF, 0xFFFF).is_none());
    }
}
