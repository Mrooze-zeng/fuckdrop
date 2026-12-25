use fd_radio::Channel;

/// AWDL Availability Window (AW) 基础调度器。
///
/// 在经典 16-slot 周期内分配 6 / 44 / 149 信道窗口，供无线后端与仿真器复用。
#[derive(Debug, Clone)]
pub struct AwScheduler {
    slots: [Channel; 16],
    slot_duration_us: u64,
}

impl Default for AwScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl AwScheduler {
    pub fn new() -> Self {
        Self {
            slots: [
                Channel::Ch6,
                Channel::Ch149,
                Channel::Ch44,
                Channel::Ch149,
                Channel::Ch6,
                Channel::Ch149,
                Channel::Ch44,
                Channel::Ch149,
                Channel::Ch6,
                Channel::Ch149,
                Channel::Ch44,
                Channel::Ch149,
                Channel::Ch6,
                Channel::Ch149,
                Channel::Ch44,
                Channel::Ch149,
            ],
            slot_duration_us: 16_384,
        }
    }

    pub fn channel_for_slot(&self, slot: usize) -> Channel {
        self.slots[slot % self.slots.len()]
    }

    pub fn channel_at_time_us(&self, timestamp_us: u64) -> Channel {
        let slot = (timestamp_us / self.slot_duration_us) as usize;
        self.channel_for_slot(slot)
    }

    pub fn slot_duration_us(&self) -> u64 {
        self.slot_duration_us
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_expected_channels() {
        let s = AwScheduler::new();
        assert_eq!(s.channel_for_slot(0), Channel::Ch6);
        assert_eq!(s.channel_for_slot(1), Channel::Ch149);
        assert_eq!(s.channel_for_slot(2), Channel::Ch44);
        assert_eq!(s.channel_at_time_us(16_384), Channel::Ch149);
    }
}
