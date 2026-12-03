use thiserror::Error;

/// Errors are written to be shown to users: plain language, no internal jargon.
#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Unsupported(String),

    #[error("The file could not be read: {0}")]
    Read(String),

    #[error("The file appears to be damaged or is not a valid {kind} file ({detail}).")]
    Corrupt { kind: &'static str, detail: String },

    #[error("The result could not be saved: {0}")]
    Write(String),

    #[error("PDF rendering failed: {0}")]
    Render(String),

    #[error("Cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Write(friendly_io(&err))
    }
}

pub(crate) fn friendly_io(err: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match err.kind() {
        PermissionDenied => "permission denied — the folder may be read-only or protected".into(),
        NotFound => "the file or folder no longer exists".into(),
        StorageFull => "the disk is full".into(),
        _ => err.to_string(),
    }
}
