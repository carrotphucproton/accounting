use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IngestError {
    Unreadable(String),
    Unsupported(String),
    Encrypted,
    Limit(String),
    TruncatedOrCorrupt(String),
    Cancelled,
}

impl IngestError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "ING-2001",
            Self::Unsupported(_) => "ING-2002",
            Self::Encrypted => "ING-2003",
            Self::Limit(_) => "ING-2004",
            Self::TruncatedOrCorrupt(_) => "ING-2005",
            Self::Cancelled => "ING-2006",
        }
    }

    #[must_use]
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "error.ingest.unreadable",
            Self::Unsupported(_) => "error.ingest.unsupported",
            Self::Encrypted => "error.ingest.encrypted",
            Self::Limit(_) => "error.ingest.limit",
            Self::TruncatedOrCorrupt(_) => "error.ingest.truncated",
            Self::Cancelled => "error.ingest.cancelled",
        }
    }
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(m)
            | Self::Unsupported(m)
            | Self::Limit(m)
            | Self::TruncatedOrCorrupt(m) => write!(f, "{}: {m}", self.code()),
            Self::Encrypted => write!(f, "{}: encrypted file", self.code()),
            Self::Cancelled => write!(f, "{}: cancelled", self.code()),
        }
    }
}

impl std::error::Error for IngestError {}
