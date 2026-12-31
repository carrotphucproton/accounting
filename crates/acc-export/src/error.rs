use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportError {
    pub code: &'static str,
    pub message: String,
}

impl ExportError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ExportError {}
