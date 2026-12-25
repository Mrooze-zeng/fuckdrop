use crate::error::{FdError, FdResult};

/// 支持的传输后端模式，按“侵入性由低到高”设计。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransportMode {
    /// 同局域网零入侵加密直传（默认首选：零断网、零驱动风险、满速）
    LanDirect,
    /// 标准 Wi-Fi Aware / NAN（面向 iOS 26+ 及新一代跨平台标准直连）
    WifiAwareNan,
    /// 外置协处理器（ESP32-S3/C6 或独立 Linux SBC，彻底解耦 Windows 驱动）
    ExternalCoprocessor,
    /// 专用 USB 网卡跑 AWDL（主网卡完全不受影响）
    DedicatedUsbAwdl,
    /// 内置网卡按需接管（最后兜底，必须用户显式授权且受看门狗保护）
    BuiltInOnDemandTakeover,
}

impl TransportMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LanDirect => "lan_direct",
            Self::WifiAwareNan => "wifi_aware_nan",
            Self::ExternalCoprocessor => "external_coprocessor",
            Self::DedicatedUsbAwdl => "dedicated_usb_awdl",
            Self::BuiltInOnDemandTakeover => "builtin_on_demand_takeover",
        }
    }

    pub fn disrupts_primary_wifi(&self) -> bool {
        matches!(self, Self::BuiltInOnDemandTakeover)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteCandidate {
    pub mode: TransportMode,
    pub available: bool,
    pub estimated_mbps: u32,
    pub requires_user_consent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteRequest {
    pub peer_on_same_lan: bool,
    pub want_native_airdrop_popup: bool,
    pub peer_supports_wifi_aware: bool,
    pub allow_builtin_takeover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteDecision {
    pub selected: TransportMode,
    pub reason: String,
    pub disrupts_primary_wifi: bool,
}

/// 智能传输路由器：默认绝不为了能走局域网的传输而去劫持主网卡。
#[derive(Debug, Default)]
pub struct SmartRouter;

impl SmartRouter {
    pub fn decide(&self, req: &RouteRequest, candidates: &[RouteCandidate]) -> FdResult<RouteDecision> {
        let is_available = |mode: TransportMode| -> bool {
            candidates
                .iter()
                .any(|c| c.mode == mode && c.available)
        };

        // 1. 不强求原生 iOS AirDrop 弹窗且同局域网 -> 优先满速零入侵 LAN
        if req.peer_on_same_lan && !req.want_native_airdrop_popup && is_available(TransportMode::LanDirect) {
            return Ok(RouteDecision {
                selected: TransportMode::LanDirect,
                reason: "对端在同一局域网且无需原生 AirDrop 弹窗，优先走零入侵满速 LAN 直传".to_string(),
                disrupts_primary_wifi: false,
            });
        }

        // 2. 支持标准 Wi-Fi Aware / NAN -> 零逆向标准直连
        if req.peer_supports_wifi_aware && is_available(TransportMode::WifiAwareNan) {
            return Ok(RouteDecision {
                selected: TransportMode::WifiAwareNan,
                reason: "对端支持 Wi-Fi Aware (NAN)，走标准化免劫持直连".to_string(),
                disrupts_primary_wifi: false,
            });
        }

        // 3. 原生 AWDL 首选独立射频：协处理器或专用 USB 网卡（主网卡零影响）
        if is_available(TransportMode::ExternalCoprocessor) {
            return Ok(RouteDecision {
                selected: TransportMode::ExternalCoprocessor,
                reason: "使用外置无线协处理器运行 AWDL，主网卡零中断".to_string(),
                disrupts_primary_wifi: false,
            });
        }
        if is_available(TransportMode::DedicatedUsbAwdl) {
            return Ok(RouteDecision {
                selected: TransportMode::DedicatedUsbAwdl,
                reason: "使用专用 USB 网卡运行 AWDL，主网卡零中断、零 Code 10 风险".to_string(),
                disrupts_primary_wifi: false,
            });
        }

        // 4. 若用户允许，才退回内置网卡接管
        if req.allow_builtin_takeover && is_available(TransportMode::BuiltInOnDemandTakeover) {
            return Ok(RouteDecision {
                selected: TransportMode::BuiltInOnDemandTakeover,
                reason: "无独立射频且用户已显式授权，启用受恢复日志保护的内置网卡按需接管".to_string(),
                disrupts_primary_wifi: true,
            });
        }

        // 5. 若 LAN 可用，作为安全降级建议
        if req.peer_on_same_lan && is_available(TransportMode::LanDirect) {
            return Ok(RouteDecision {
                selected: TransportMode::LanDirect,
                reason: "原生 AWDL 后端不可用或未授权接管，安全降级到 LAN 直传".to_string(),
                disrupts_primary_wifi: false,
            });
        }

        Err(FdError::NoAvailableBackend(
            "没有满足当前策略的可用后端（建议插上专用 USB 网卡、接入协处理器或在同一局域网传输）"
                .to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_candidates() -> Vec<RouteCandidate> {
        vec![
            RouteCandidate {
                mode: TransportMode::LanDirect,
                available: true,
                estimated_mbps: 800,
                requires_user_consent: false,
            },
            RouteCandidate {
                mode: TransportMode::DedicatedUsbAwdl,
                available: true,
                estimated_mbps: 250,
                requires_user_consent: false,
            },
            RouteCandidate {
                mode: TransportMode::BuiltInOnDemandTakeover,
                available: true,
                estimated_mbps: 180,
                requires_user_consent: true,
            },
        ]
    }

    #[test]
    fn prefers_lan_when_possible() {
        let router = SmartRouter;
        let decision = router
            .decide(
                &RouteRequest {
                    peer_on_same_lan: true,
                    want_native_airdrop_popup: false,
                    peer_supports_wifi_aware: false,
                    allow_builtin_takeover: true,
                },
                &default_candidates(),
            )
            .unwrap();
        assert_eq!(decision.selected, TransportMode::LanDirect);
        assert!(!decision.disrupts_primary_wifi);
    }

    #[test]
    fn prefers_dedicated_usb_over_builtin_takeover() {
        let router = SmartRouter;
        let decision = router
            .decide(
                &RouteRequest {
                    peer_on_same_lan: true,
                    want_native_airdrop_popup: true,
                    peer_supports_wifi_aware: false,
                    allow_builtin_takeover: true,
                },
                &default_candidates(),
            )
            .unwrap();
        assert_eq!(decision.selected, TransportMode::DedicatedUsbAwdl);
        assert!(!decision.disrupts_primary_wifi);
    }

    #[test]
    fn never_uses_builtin_without_explicit_consent() {
        let router = SmartRouter;
        let candidates = vec![RouteCandidate {
            mode: TransportMode::BuiltInOnDemandTakeover,
            available: true,
            estimated_mbps: 180,
            requires_user_consent: true,
        }];
        let err = router
            .decide(
                &RouteRequest {
                    peer_on_same_lan: false,
                    want_native_airdrop_popup: true,
                    peer_supports_wifi_aware: false,
                    allow_builtin_takeover: false,
                },
                &candidates,
            )
            .unwrap_err();
        assert!(matches!(err, FdError::NoAvailableBackend(_)));
    }
}
