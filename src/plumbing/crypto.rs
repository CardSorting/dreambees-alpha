// [LAYER: PLUMBING]
//! Pure cryptographic primitives: SHA-256 hashing, Argon2id password hashing,
//! constant-time equality, and CSPRNG token generation.

use aes_gcm::{
    aead::{rand_core::RngCore, Aead, OsRng},
    Aes256Gcm, KeyInit, Nonce,
};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CryptoError {
    #[error("invalid cryptographic input: {0}")]
    InvalidInput(String),
    #[error("cryptographic operation failed: {0}")]
    CipherFailure(String),
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn generate_random_token(byte_len: usize) -> String {
    let mut buf = vec![0u8; byte_len.max(16)];
    OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

fn argon2_instance() -> &'static Argon2<'static> {
    static INSTANCE: OnceLock<Argon2<'static>> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        let params = Params::new(19_456, 2, 1, None).expect("valid argon2 params");
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
    })
}

pub fn hash_password(password: &str) -> Result<String, CryptoError> {
    if password.len() < 8 || password.len() > 128 {
        return Err(CryptoError::InvalidInput(
            "password must be between 8 and 128 characters".to_string(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    argon2_instance()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| CryptoError::CipherFailure(format!("password hash failed: {e}")))
}

pub fn verify_password(password: &str, password_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(password_hash) else {
        return false;
    };
    argon2_instance()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Generates a fresh 256-bit symmetric key for local at-rest secret encryption.
pub fn generate_aes256_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    key
}

/// Encrypts a UTF-8 secret with AES-256-GCM and a fresh 96-bit random nonce.
/// Output format: `v1:<24-hex-nonce>:<ciphertext-hex>`.
pub fn encrypt_secret_aes256_gcm(key: &[u8; 32], plaintext: &str) -> Result<String, CryptoError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| CryptoError::CipherFailure(format!("invalid AES-256 key: {e}")))?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|e| CryptoError::CipherFailure(format!("AES-256-GCM encryption failed: {e}")))?;
    Ok(format!(
        "v1:{}:{}",
        hex::encode(nonce_bytes),
        hex::encode(ciphertext)
    ))
}

/// Decrypts a `v1:<nonce_hex>:<ciphertext_hex>` payload sealed by `encrypt_secret_aes256_gcm`.
pub fn decrypt_secret_aes256_gcm(key: &[u8; 32], encoded: &str) -> Result<String, CryptoError> {
    let mut parts = encoded.trim().split(':');
    let version = parts.next().unwrap_or("");
    let nonce_hex = parts.next().unwrap_or("");
    let ct_hex = parts.next().unwrap_or("");
    if version != "v1" || nonce_hex.is_empty() || ct_hex.is_empty() || parts.next().is_some() {
        return Err(CryptoError::InvalidInput(
            "malformed encrypted secret envelope".to_string(),
        ));
    }
    let nonce_bytes = hex::decode(nonce_hex)
        .map_err(|e| CryptoError::InvalidInput(format!("invalid nonce hex: {e}")))?;
    if nonce_bytes.len() != 12 {
        return Err(CryptoError::InvalidInput(
            "invalid AES-256-GCM nonce length".to_string(),
        ));
    }
    let ciphertext = hex::decode(ct_hex)
        .map_err(|e| CryptoError::InvalidInput(format!("invalid ciphertext hex: {e}")))?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| CryptoError::CipherFailure(format!("invalid AES-256 key: {e}")))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
        .map_err(|_| {
            CryptoError::CipherFailure(
                "AES-256-GCM authentication or decryption failed".to_string(),
            )
        })?;
    String::from_utf8(plaintext)
        .map_err(|e| CryptoError::CipherFailure(format!("decrypted secret is not UTF-8: {e}")))
}

/// Produces a safe masked display hint for an API key without leaking the secret body.
pub fn mask_api_key_hint(raw: &str) -> String {
    let trimmed = raw.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() >= 12 {
        let head: String = chars[..5].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}••••{tail}")
    } else if chars.len() >= 6 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        format!("{head}••••{tail}")
    } else {
        "••••".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes256_gcm_roundtrip_and_tamper_detection() {
        let key = generate_aes256_key();
        let other_key = generate_aes256_key();
        let secret = "sk-proj-test-secret-998877665544";

        let sealed = encrypt_secret_aes256_gcm(&key, secret).expect("encrypt");
        assert!(sealed.starts_with("v1:"));
        assert!(!sealed.contains(secret));

        let opened = decrypt_secret_aes256_gcm(&key, &sealed).expect("decrypt");
        assert_eq!(opened, secret);

        assert!(decrypt_secret_aes256_gcm(&other_key, &sealed).is_err());

        let tampered = format!("{sealed}00");
        assert!(decrypt_secret_aes256_gcm(&key, &tampered).is_err());
    }

    #[test]
    fn mask_api_key_hint_redacts_middle_characters() {
        assert_eq!(
            mask_api_key_hint("sk-proj-1234567890abcdef"),
            "sk-pr••••cdef"
        );
        assert_eq!(mask_api_key_hint("sk-12345"), "sk••••45");
        assert_eq!(mask_api_key_hint("abc"), "••••");
    }
}
