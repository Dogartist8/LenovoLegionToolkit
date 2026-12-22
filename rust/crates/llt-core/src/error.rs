pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("access denied: run as administrator")]
    AccessDenied,
    #[error("not supported on this machine: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
    #[error(transparent)]
    Windows(windows::core::Error),
    #[error(transparent)]
    Hid(#[from] hidapi::HidError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("invalid settings file: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        // WBEM_E_ACCESS_DENIED, E_ACCESSDENIED / HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)
        match e.code().0 as u32 {
            0x8004_1003 | 0x8007_0005 => Self::AccessDenied,
            _ => Self::Windows(e),
        }
    }
}
