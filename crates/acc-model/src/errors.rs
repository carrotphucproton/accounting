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
#[serde(transparent)]
pub struct ErrorCode(Box<str>);

impl ErrorCode {
    /// Reject codes without a known prefix or numeric suffix.
    pub fn new(code: &str) -> Result<Self, ModelError> {
        let (prefix, suffix) = code.split_once('-').ok_or(ModelError::InvalidErrorCode)?;
        if Category::from_code(code).is_none()
            || suffix.is_empty()
            || !suffix.chars().all(|c| c.is_ascii_digit())
        {
            return Err(ModelError::InvalidErrorCode);
        }
        let _ = prefix;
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
pub struct AppError {
    pub code: ErrorCode,
    pub category: Category,
    pub severity: Severity,
    pub message_key: Box<str>,
    pub params: BTreeMap<String, SafeValue>,
    pub context: Vec<Location>,
    pub retryable: bool,
    pub action: Option<UserAction>,
    pub correlation_id: Uuid,
}

impl AppError {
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
}
