/// 消息以 i18n 键开头 界面据此译
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct AppError(String);

impl AppError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }

    pub fn io_at(context: &str, e: &std::io::Error) -> Self {
        use std::io::ErrorKind;
        let key = match e.kind() {
            ErrorKind::PermissionDenied => "error.access_denied",
            ErrorKind::NotFound => "error.not_found",
            _ => "error.io",
        };
        Self(format!("{key}: {context}: {e}"))
    }
}

impl From<String> for AppError {
    fn from(msg: String) -> Self {
        Self(msg)
    }
}

impl From<&str> for AppError {
    fn from(msg: &str) -> Self {
        Self(msg.to_string())
    }
}

impl From<island_windows::WinError> for AppError {
    fn from(e: island_windows::WinError) -> Self {
        Self(format!("error.io: {e}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;
