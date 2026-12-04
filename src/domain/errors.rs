// [LAYER: DOMAIN]
//! Domain error taxonomy for Dreambees Omega.

use thiserror::Error;

use crate::plumbing::crypto::CryptoError;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FabricError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("internal error: {0}")]
    Internal(String),
    #[error("encryption error: {0}")]
    EncryptionError(String),
}

impl From<CryptoError> for FabricError {
    fn from(err: CryptoError) -> Self {
        match err {
            CryptoError::InvalidInput(msg) | CryptoError::CipherFailure(msg) => {
                FabricError::EncryptionError(msg)
            }
        }
    }
}
