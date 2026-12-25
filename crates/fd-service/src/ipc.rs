use fd_core::{FdResult, RegisterWhitelist, RouteRequest, SmartRouter};
use fd_radio::BackendRegistry;

/// 非特权 UI/CLI 与特权服务之间的强类型语义级 IPC。
///
/// 刻意不暴露“任意 BAR 读写”或“任意 shell 命令”接口，彻底收敛攻击面。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceRequest {
    QueryStatus,
    DecideRoute(RouteRequest),
    ValidateRegisterAccess {
        hardware_id: String,
        bar_index: u8,
        offset: u32,
        width: u32,
        is_write: bool,
    },
    ValidateDmaBudget {
        hardware_id: String,
        bytes: usize,
    },
    TriggerRecovery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceResponse {
    Ok(String),
    Denied(String),
}

pub fn handle_request(
    req: ServiceRequest,
    registry: &BackendRegistry,
    whitelist: &RegisterWhitelist,
) -> FdResult<ServiceResponse> {
    match req {
        ServiceRequest::QueryStatus => {
            let count = registry.list().len();
            let avail = registry.list().iter().filter(|b| b.available).count();
            Ok(ServiceResponse::Ok(format!(
                "backends_total={count}, backends_available={avail}"
            )))
        }
        ServiceRequest::DecideRoute(route_req) => {
            let router = SmartRouter;
            let decision = router.decide(&route_req, &registry.candidates())?;
            Ok(ServiceResponse::Ok(format!(
                "selected={} disrupts_primary_wifi={} reason=\"{}\"",
                decision.selected.as_str(),
                decision.disrupts_primary_wifi,
                decision.reason
            )))
        }
        ServiceRequest::ValidateRegisterAccess {
            hardware_id,
            bar_index,
            offset,
            width,
            is_write,
        } => match whitelist.check_register_access(&hardware_id, bar_index, offset, width, is_write)
        {
            Ok(()) => Ok(ServiceResponse::Ok("寄存器访问通过白名单校验".to_string())),
            Err(e) => Ok(ServiceResponse::Denied(e.to_string())),
        },
        ServiceRequest::ValidateDmaBudget { hardware_id, bytes } => {
            match whitelist.check_dma_allocation(&hardware_id, bytes) {
                Ok(()) => Ok(ServiceResponse::Ok("DMA 预算通过安全校验".to_string())),
                Err(e) => Ok(ServiceResponse::Denied(e.to_string())),
            }
        }
        ServiceRequest::TriggerRecovery => Ok(ServiceResponse::Ok("recovery_requested".to_string())),
    }
}
