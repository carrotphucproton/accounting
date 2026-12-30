//! Application error structure and codes (architecture/14).

use crate::{FileId, SheetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ModelError {
    #[error("invalid error code")]
    InvalidErrorCode,
    #[error("invalid region")]
    InvalidRegion,
    #[error("invalid match group")]
    InvalidMatchGroup,
    #[error("invalid decision")]
    InvalidDecision,
    #[error("invalid progress")]
    InvalidProgress,
    #[error("invalid hash")]
    InvalidHash,
    #[error("invalid message key")]
    InvalidMessageKey,
    #[error("invalid dataset")]
    InvalidDataset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    User,
    FileParsing,
    Validation,
    Patch,
    Matching,
    Resources,
    Export,
    Storage,
    Internal,
}

impl Category {
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let prefix = code.split_once('-')?.0;
        match prefix {
            "USR" => Some(Self::User),
            "ING" => Some(Self::FileParsing),
            "VAL" => Some(Self::Validation),
            "PAT" => Some(Self::Patch),
            "REC" => Some(Self::Matching),
            "RES" => Some(Self::Resources),
            "EXP" => Some(Self::Export),
            "STO" => Some(Self::Storage),
            "INT" => Some(Self::Internal),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
    Fatal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SafeValue {
    Text(Box<str>),
    Count(u64),
    Flag(bool),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub file: Option<FileId>,
    pub sheet: Option<SheetId>,
    pub row: Option<u32>,
    pub col: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserAction(pub Box<str>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ErrorCode(Box<str>);

impl TryFrom<String> for ErrorCode {
    type Error = ModelError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl ErrorCode {
    /// Reject codes without a known prefix or numeric suffix.
    pub fn new(code: &str) -> Result<Self, ModelError> {
        let (_prefix, suffix) = code.split_once('-').ok_or(ModelError::InvalidErrorCode)?;
        if Category::from_code(code).is_none()
            || suffix.is_empty()
            || !suffix.chars().all(|c| c.is_ascii_digit())
        {
            return Err(ModelError::InvalidErrorCode);
        }
        Ok(Self(code.into()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn category(&self) -> Category {
        Category::from_code(&self.0).unwrap_or(Category::Internal)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AppErrorDef")]
pub struct AppError {
    code: ErrorCode,
    category: Category,
    severity: Severity,
    message_key: Box<str>,
    params: BTreeMap<String, SafeValue>,
    context: Vec<Location>,
    retryable: bool,
    action: Option<UserAction>,
    correlation_id: Uuid,
}

#[derive(Deserialize)]
struct AppErrorDef {
    code: String,
    category: Category,
    severity: Severity,
    message_key: Box<str>,
    params: BTreeMap<String, SafeValue>,
    context: Vec<Location>,
    retryable: bool,
    action: Option<UserAction>,
    correlation_id: Uuid,
}

impl TryFrom<AppErrorDef> for AppError {
    type Error = ModelError;

    fn try_from(def: AppErrorDef) -> Result<Self, Self::Error> {
        if def.message_key.is_empty() {
            return Err(ModelError::InvalidMessageKey);
        }
        let code = ErrorCode::new(&def.code)?;
        if def.category != code.category() {
            return Err(ModelError::InvalidErrorCode);
        }
        Ok(Self {
            code,
            category: def.category,
            severity: def.severity,
            message_key: def.message_key,
            params: def.params,
            context: def.context,
            retryable: def.retryable,
            action: def.action,
            correlation_id: def.correlation_id,
        })
    }
}

impl AppError {
    /// Build an error with no parameters/context and a nil correlation id.
    /// Invalid codes fall back to `INT-9000` so callers with static codes do not
    /// need a fallible path.
    #[must_use]
    pub fn from_code(code: &str, message_key: &str, retryable: bool) -> Self {
        let code = ErrorCode::new(code).unwrap_or_else(|_| ErrorCode("INT-9000".into()));
        let category = code.category();
        Self {
            code,
            category,
            severity: Severity::Error,
            message_key: message_key.into(),
            params: BTreeMap::new(),
            context: Vec::new(),
            retryable,
            action: None,
            correlation_id: Uuid::nil(),
        }
    }

    /// Build an error; the category is derived from the code prefix and an
    /// unknown prefix is rejected.
    pub fn new(
        code: &str,
        message_key: &str,
        params: BTreeMap<String, SafeValue>,
        context: Vec<Location>,
        retryable: bool,
        action: Option<UserAction>,
        correlation_id: Uuid,
    ) -> Result<Self, ModelError> {
        if message_key.is_empty() {
            return Err(ModelError::InvalidMessageKey);
        }
        let code = ErrorCode::new(code)?;
        let category = code.category();
        Ok(Self {
            code,
            category,
            severity: Severity::Error,
            message_key: message_key.into(),
            params,
            context,
            retryable,
            action,
            correlation_id,
        })
    }

    #[must_use]
    pub const fn code(&self) -> &ErrorCode {
        &self.code
    }

    #[must_use]
    pub const fn category(&self) -> Category {
        self.category
    }

    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    #[must_use]
    pub fn message_key(&self) -> &str {
        &self.message_key
    }

    #[must_use]
    pub const fn params(&self) -> &BTreeMap<String, SafeValue> {
        &self.params
    }

    #[must_use]
    pub fn context(&self) -> &[Location] {
        &self.context
    }

    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.retryable
    }

    #[must_use]
    pub const fn action(&self) -> Option<&UserAction> {
        self.action.as_ref()
    }

    #[must_use]
    pub const fn correlation_id(&self) -> Uuid {
        self.correlation_id
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message_key)
    }
}

impl std::error::Error for AppError {}
