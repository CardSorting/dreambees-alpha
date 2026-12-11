// [LAYER: INFRASTRUCTURE]
//! Local encrypted BYOK (Bring Your Own Key) configuration vault.
//!
//! Seals independent Image Generation and AI Text Generation API keys at rest
//! using AES-256-GCM (`plumbing::crypto`) backed by a machine-local 256-bit
//! keyfile (`0o600` on Unix) inside `data_dir`. Supports transparent v1 → v2
//! migration. Plaintext API keys are never written to disk or logged.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::{
    infer_provider_id_from_url_for_channel, ByokChannel, FabricError, HybridExecutionMode,
    LunaEscalationPolicy,
};
use crate::infrastructure::r2_coherence::atomic_write_file;
use crate::plumbing::crypto::{
    decrypt_secret_aes256_gcm, encrypt_secret_aes256_gcm, generate_aes256_key,
};

const VAULT_FILE_NAME: &str = "byok_vault.json";
const MASTER_KEY_FILE_NAME: &str = ".byok_master.key";

/// Decrypted configuration for a single BYOK modality channel (`image` or `text`).
#[derive(Debug, Clone)]
pub struct PersistedByokChannel {
    pub provider_id: String,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

/// Decrypted dual-channel BYOK configuration persisted in `data_dir`.
#[derive(Debug, Clone)]
pub struct PersistedByokConfig {
    pub image: PersistedByokChannel,
    pub text: PersistedByokChannel,
    pub default_mode: HybridExecutionMode,
    pub default_luna_policy: LunaEscalationPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SealedByokChannel {
    provider_id: String,
    base_url: String,
    model: String,
    #[serde(default)]
    encrypted_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ByokVaultEnvelopeV2 {
    version: u8,
    image: SealedByokChannel,
    text: SealedByokChannel,
    default_mode: HybridExecutionMode,
    default_luna_policy: LunaEscalationPolicy,
    updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ByokVaultEnvelopeV1 {
    provider_id: String,
    base_url: String,
    model: String,
    luna_model: String,
    default_mode: HybridExecutionMode,
    default_luna_policy: LunaEscalationPolicy,
    #[serde(default)]
    encrypted_api_key: Option<String>,
}

fn vault_path(data_dir: &Path) -> PathBuf {
    data_dir.join(VAULT_FILE_NAME)
}

fn master_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(MASTER_KEY_FILE_NAME)
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

fn load_or_create_master_key(data_dir: &Path) -> Result<[u8; 32], FabricError> {
    let key_path = master_key_path(data_dir);
    if key_path.exists() {
        let raw = fs::read_to_string(&key_path).map_err(|e| {
            FabricError::Internal(format!("failed to read BYOK master key file: {e}"))
        })?;
        let decoded = hex::decode(raw.trim())
            .map_err(|e| FabricError::Internal(format!("corrupt BYOK master key encoding: {e}")))?;
        if decoded.len() != 32 {
            return Err(FabricError::Internal(
                "corrupt BYOK master key length".to_string(),
            ));
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&decoded);
        return Ok(out);
    }

    fs::create_dir_all(data_dir)
        .map_err(|e| FabricError::Internal(format!("failed to create BYOK data directory: {e}")))?;
    let key = generate_aes256_key();
    let encoded = hex::encode(key);
    atomic_write_file(&key_path, encoded.as_bytes())?;
    restrict_file_permissions(&key_path);
    Ok(key)
}

fn decrypt_optional_key(
    data_dir: &Path,
    sealed: Option<&str>,
) -> Result<Option<String>, FabricError> {
    match sealed {
        Some(blob) if !blob.trim().is_empty() => {
            let key = load_or_create_master_key(data_dir)?;
            let plain = decrypt_secret_aes256_gcm(&key, blob)
                .map_err(|e| FabricError::Internal(format!("failed to decrypt BYOK key: {e}")))?;
            let trimmed = plain.trim().to_string();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        _ => Ok(None),
    }
}

fn seal_optional_key(data_dir: &Path, plain: Option<&str>) -> Result<Option<String>, FabricError> {
    match plain {
        Some(secret) if !secret.trim().is_empty() => {
            let key = load_or_create_master_key(data_dir)?;
            let sealed = encrypt_secret_aes256_gcm(&key, secret.trim())
                .map_err(|e| FabricError::Internal(format!("failed to encrypt BYOK key: {e}")))?;
            Ok(Some(sealed))
        }
        _ => Ok(None),
    }
}

/// Loads and decrypts the persisted dual-channel BYOK vault if present in `data_dir`.
/// Transparently migrates v1 single-channel vaults into independent `image` + `text` channels.
pub fn load_byok_vault(data_dir: &Path) -> Result<Option<PersistedByokConfig>, FabricError> {
    let path = vault_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path)
        .map_err(|e| FabricError::Internal(format!("failed to read BYOK vault: {e}")))?;
    let raw: Value = serde_json::from_slice(&bytes)
        .map_err(|e| FabricError::Internal(format!("invalid BYOK vault JSON: {e}")))?;

    let version = raw.get("version").and_then(Value::as_u64).unwrap_or(1);
    if version >= 2 {
        let env: ByokVaultEnvelopeV2 = serde_json::from_value(raw)
            .map_err(|e| FabricError::Internal(format!("invalid BYOK v2 vault JSON: {e}")))?;
        let image_key = decrypt_optional_key(data_dir, env.image.encrypted_api_key.as_deref())?;
        let text_key = decrypt_optional_key(data_dir, env.text.encrypted_api_key.as_deref())?;
        return Ok(Some(PersistedByokConfig {
            image: PersistedByokChannel {
                provider_id: env.image.provider_id,
                base_url: env.image.base_url,
                model: env.image.model,
                api_key: image_key,
            },
            text: PersistedByokChannel {
                provider_id: env.text.provider_id,
                base_url: env.text.base_url,
                model: env.text.model,
                api_key: text_key,
            },
            default_mode: env.default_mode,
            default_luna_policy: env.default_luna_policy,
        }));
    }

    // Migrate legacy v1 single-channel vault cleanly into both channels.
    let v1: ByokVaultEnvelopeV1 = serde_json::from_value(raw)
        .map_err(|e| FabricError::Internal(format!("invalid BYOK v1 vault JSON: {e}")))?;
    let shared_key = decrypt_optional_key(data_dir, v1.encrypted_api_key.as_deref())?;
    let text_provider = infer_provider_id_from_url_for_channel(&v1.base_url, ByokChannel::Text);
    Ok(Some(PersistedByokConfig {
        image: PersistedByokChannel {
            provider_id: v1.provider_id,
            base_url: v1.base_url.clone(),
            model: v1.model,
            api_key: shared_key.clone(),
        },
        text: PersistedByokChannel {
            provider_id: text_provider,
            base_url: v1.base_url,
            model: v1.luna_model,
            api_key: shared_key,
        },
        default_mode: v1.default_mode,
        default_luna_policy: v1.default_luna_policy,
    }))
}

/// Independently encrypts and atomically persists both BYOK channels to `data_dir`.
pub fn save_byok_vault(data_dir: &Path, cfg: &PersistedByokConfig) -> Result<(), FabricError> {
    fs::create_dir_all(data_dir)
        .map_err(|e| FabricError::Internal(format!("failed to create BYOK data directory: {e}")))?;
    let image_sealed = seal_optional_key(data_dir, cfg.image.api_key.as_deref())?;
    let text_sealed = seal_optional_key(data_dir, cfg.text.api_key.as_deref())?;

    let envelope = ByokVaultEnvelopeV2 {
        version: 2,
        image: SealedByokChannel {
            provider_id: cfg.image.provider_id.clone(),
            base_url: cfg.image.base_url.clone(),
            model: cfg.image.model.clone(),
            encrypted_api_key: image_sealed,
        },
        text: SealedByokChannel {
            provider_id: cfg.text.provider_id.clone(),
            base_url: cfg.text.base_url.clone(),
            model: cfg.text.model.clone(),
            encrypted_api_key: text_sealed,
        },
        default_mode: cfg.default_mode,
        default_luna_policy: cfg.default_luna_policy,
        updated_at: Utc::now().to_rfc3339(),
    };
    let payload = serde_json::to_vec_pretty(&envelope)
        .map_err(|e| FabricError::Internal(format!("failed to serialize BYOK vault: {e}")))?;
    let path = vault_path(data_dir);
    atomic_write_file(&path, &payload)?;
    restrict_file_permissions(&path);
    Ok(())
}

/// Removes the persisted BYOK vault file if it exists.
pub fn delete_byok_vault(data_dir: &Path) -> Result<(), FabricError> {
    let path = vault_path(data_dir);
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| FabricError::Internal(format!("failed to delete BYOK vault: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn byok_vault_seals_independent_image_and_text_keys_at_rest() {
        let dir = TempDir::new().expect("tempdir");
        let image_secret = "sk-proj-image-secret-1111";
        let text_secret = "sk-or-v1-text-secret-2222";
        let cfg = PersistedByokConfig {
            image: PersistedByokChannel {
                provider_id: "openai".to_string(),
                base_url: "https://api.openai.com/v1".to_string(),
                model: "gpt-image-2.6-sunburst".to_string(),
                api_key: Some(image_secret.to_string()),
            },
            text: PersistedByokChannel {
                provider_id: "openrouter".to_string(),
                base_url: "https://openrouter.ai/api/v1".to_string(),
                model: "openai/gpt-6-luna".to_string(),
                api_key: Some(text_secret.to_string()),
            },
            default_mode: HybridExecutionMode::Hybrid,
            default_luna_policy: LunaEscalationPolicy::Auto,
        };

        save_byok_vault(dir.path(), &cfg).expect("save vault");

        // Ensure raw JSON on disk does NOT contain either plaintext API key.
        let disk_raw = fs::read_to_string(vault_path(dir.path())).expect("read raw vault");
        assert!(!disk_raw.contains(image_secret));
        assert!(!disk_raw.contains(text_secret));
        assert!(disk_raw.contains("\"version\": 2"));

        let loaded = load_byok_vault(dir.path())
            .expect("load vault")
            .expect("vault present");
        assert_eq!(loaded.image.provider_id, "openai");
        assert_eq!(loaded.image.api_key.as_deref(), Some(image_secret));
        assert_eq!(loaded.text.provider_id, "openrouter");
        assert_eq!(loaded.text.base_url, "https://openrouter.ai/api/v1");
        assert_eq!(loaded.text.model, "openai/gpt-6-luna");
        assert_eq!(loaded.text.api_key.as_deref(), Some(text_secret));

        // Clearing only the text key preserves the image key intact.
        let mut only_image = cfg;
        only_image.text.api_key = None;
        save_byok_vault(dir.path(), &only_image).expect("save without text key");
        let reloaded = load_byok_vault(dir.path())
            .expect("reload")
            .expect("vault present");
        assert_eq!(reloaded.image.api_key.as_deref(), Some(image_secret));
        assert!(reloaded.text.api_key.is_none());

        delete_byok_vault(dir.path()).expect("delete");
        assert!(load_byok_vault(dir.path()).expect("after delete").is_none());
    }
}
