use std::fmt;

pub type FdResult<T> = Result<T, FdError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FdError {
    InvalidTransition {
        from: String,
        action: String,
    },
    PolicyDenied(String),
    JournalIo(String),
    JournalCorrupt(String),
    NoAvailableBackend(String),
    Backend(String),
    Protocol(String),
    Io(String),
}

impl fmt::Display for FdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTransition { from, action } => {
                write!(f, "非法状态迁移: 当前状态={from}, 操作={action}")
            }
            Self::PolicyDenied(msg) => write!(f, "安全策略拒绝: {msg}"),
            Self::JournalIo(msg) => write!(f, "恢复日志 I/O 错误: {msg}"),
            Self::JournalCorrupt(msg) => write!(f, "恢复日志损坏: {msg}"),
            Self::NoAvailableBackend(msg) => write!(f, "无可用传输后端: {msg}"),
            Self::Backend(msg) => write!(f, "无线后端错误: {msg}"),
            Self::Protocol(msg) => write!(f, "协议错误: {msg}"),
            Self::Io(msg) => write!(f, "I/O 错误: {msg}"),
        }
    }
}

impl std::error::Error for FdError {}

impl From<std::io::Error> for FdError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}
