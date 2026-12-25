use fd_core::{FdError, FdResult};

/// AirDrop 默认 HTTPS 端口。
pub const AIRDROP_DEFAULT_PORT: u16 = 8771;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverRequest {
    pub sender_id: String,
    pub sender_computer_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverResponse {
    pub receiver_computer_name: String,
    pub receiver_model_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRequest {
    pub sender_computer_name: String,
    pub file_name: String,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskResponse {
    pub accepted: bool,
    pub reason: String,
}

/// 接收端 AirDrop HTTPS 会话状态机（`Idle -> Discovered -> Asking -> Uploading -> Done`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverPhase {
    Idle,
    Discovered,
    Accepted,
    Rejected,
    Completed,
}

#[derive(Debug, Clone)]
pub struct ReceiverSession {
    pub computer_name: String,
    pub model_name: String,
    pub auto_accept: bool,
    pub phase: ReceiverPhase,
    pub accepted_file: Option<String>,
    pub received_bytes: u64,
}

impl ReceiverSession {
    pub fn new(
        computer_name: impl Into<String>,
        model_name: impl Into<String>,
        auto_accept: bool,
    ) -> Self {
        Self {
            computer_name: computer_name.into(),
            model_name: model_name.into(),
            auto_accept,
            phase: ReceiverPhase::Idle,
            accepted_file: None,
            received_bytes: 0,
        }
    }

    pub fn handle_discover(&mut self, _req: &DiscoverRequest) -> DiscoverResponse {
        self.phase = ReceiverPhase::Discovered;
        DiscoverResponse {
            receiver_computer_name: self.computer_name.clone(),
            receiver_model_name: self.model_name.clone(),
        }
    }

    pub fn handle_ask(&mut self, req: &AskRequest) -> FdResult<AskResponse> {
        if self.phase != ReceiverPhase::Discovered {
            return Err(FdError::InvalidTransition {
                from: format!("{:?}", self.phase),
                action: "ask".to_string(),
            });
        }
        if self.auto_accept {
            self.phase = ReceiverPhase::Accepted;
            self.accepted_file = Some(req.file_name.clone());
            Ok(AskResponse {
                accepted: true,
                reason: "ok".to_string(),
            })
        } else {
            self.phase = ReceiverPhase::Rejected;
            Ok(AskResponse {
                accepted: false,
                reason: "declined_by_user".to_string(),
            })
        }
    }

    pub fn handle_upload(&mut self, payload: &[u8]) -> FdResult<u64> {
        if self.phase != ReceiverPhase::Accepted {
            return Err(FdError::InvalidTransition {
                from: format!("{:?}", self.phase),
                action: "upload".to_string(),
            });
        }
        self.received_bytes = payload.len() as u64;
        self.phase = ReceiverPhase::Completed;
        Ok(self.received_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_discover_ask_upload_state_machine() {
        let mut sess = ReceiverSession::new("Windows-PC", "MacBookPro", true);
        let d = sess.handle_discover(&DiscoverRequest {
            sender_id: "0123456789ab".to_string(),
            sender_computer_name: "iPhone".to_string(),
        });
        assert_eq!(d.receiver_computer_name, "Windows-PC");

        let ask = sess
            .handle_ask(&AskRequest {
                sender_computer_name: "iPhone".to_string(),
                file_name: "photo.heic".to_string(),
                total_bytes: 5,
            })
            .unwrap();
        assert!(ask.accepted);

        let n = sess.handle_upload(b"hello").unwrap();
        assert_eq!(n, 5);
        assert_eq!(sess.phase, ReceiverPhase::Completed);
    }

    #[test]
    fn rejects_upload_before_ask_accepted() {
        let mut sess = ReceiverSession::new("Windows-PC", "MacBookPro", false);
        sess.handle_discover(&DiscoverRequest {
            sender_id: "id".to_string(),
            sender_computer_name: "iPhone".to_string(),
        });
        let ask = sess
            .handle_ask(&AskRequest {
                sender_computer_name: "iPhone".to_string(),
                file_name: "secret.pdf".to_string(),
                total_bytes: 10,
            })
            .unwrap();
        assert!(!ask.accepted);
        assert!(sess.handle_upload(b"0123456789").is_err());
    }
}
