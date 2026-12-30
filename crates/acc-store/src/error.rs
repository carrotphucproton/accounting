use std::fmt;

#[derive(Debug)]
pub enum StoreError {
    Model(acc_model::ModelError),
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    NewerSchema { found: u32, supported: u32 },
    Locked,
    ReadOnly,
    TamperDetected(String),
    ChunkCorrupt { column: String, chunk_no: u32 },
    Encoding(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(e) => write!(f, "model error: {e}"),
            Self::Sqlite(e) => write!(f, "sqlite error: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::NewerSchema { found, supported } => {
                write!(
                    f,
                    "database schema {found} is newer than supported {supported}"
                )
            }
            Self::Locked => write!(f, "project is already open by another process"),
            Self::ReadOnly => write!(f, "project is open read-only after a verification failure"),
            Self::TamperDetected(msg) => write!(f, "audit chain tampered: {msg}"),
            Self::ChunkCorrupt { column, chunk_no } => {
                write!(f, "chunk corrupt for column {column} chunk {chunk_no}")
            }
            Self::Encoding(msg) => write!(f, "encoding error: {msg}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<acc_model::ModelError> for StoreError {
    fn from(value: acc_model::ModelError) -> Self {
        Self::Model(value)
    }
}
