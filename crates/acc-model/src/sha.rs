//! SHA-256 hash value with hex serialization and canonical hashing helper.

use crate::ModelError;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use sha2::{Digest, Sha256 as Sha256Engine};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sha256(pub [u8; 32]);

impl Sha256 {
    #[must_use]
    pub fn digest(bytes: &[u8]) -> Self {
        let mut hasher = Sha256Engine::new();
        hasher.update(bytes);
        let out: [u8; 32] = hasher.finalize().into();
        Self(out)
    }

    /// Hash a sequence of byte slices with length prefixes so that boundaries
    /// are part of the hash input.
    #[must_use]
    pub fn digest_canonical(parts: &[&[u8]]) -> Self {
        let mut hasher = Sha256Engine::new();
        hasher.update(parts.len().to_string().as_bytes());
        hasher.update(b":");
        for part in parts {
            hasher.update(part.len().to_string().as_bytes());
            hasher.update(b":");
            hasher.update(part);
            hasher.update(b";");
        }
        let out: [u8; 32] = hasher.finalize().into();
        Self(out)
    }
}

impl fmt::Display for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl FromStr for Sha256 {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() != 64 {
            return Err(ModelError::InvalidHash);
        }
        let mut out = [0u8; 32];
        let (pairs, rest) = s.as_bytes().as_chunks::<2>();
        if !rest.is_empty() {
            return Err(ModelError::InvalidHash);
        }
        for (slot, pair) in out.iter_mut().zip(pairs) {
            let text = std::str::from_utf8(pair).map_err(|_| ModelError::InvalidHash)?;
            *slot = u8::from_str_radix(text, 16).map_err(|_| ModelError::InvalidHash)?;
        }
        Ok(Self(out))
    }
}

impl Serialize for Sha256 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Sha256 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse::<Self>().map_err(D::Error::custom)
    }
}

/// Incremental SHA-256 hasher for streaming file hashes.
#[derive(Clone, Default)]
pub struct Sha256Hasher {
    inner: Sha256Engine,
}

impl Sha256Hasher {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Sha256Engine::new(),
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.inner.update(bytes);
    }

    #[must_use]
    pub fn finish(self) -> Sha256 {
        let out: [u8; 32] = self.inner.finalize().into();
        Sha256(out)
    }
}
