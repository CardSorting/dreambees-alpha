// [LAYER: INFRASTRUCTURE]
//! Atomic disk persistence for user-authored BYOK model experience overviews & field notes.
//! Stores up to `MAX_BYOK_MODEL_REVIEWS` records in `<data_dir>/byok_model_reviews.json`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::{ByokModelExperienceReview, FabricError};
use crate::infrastructure::r2_coherence::atomic_write_file;

pub const MAX_BYOK_MODEL_REVIEWS: usize = 1024;
const REVIEWS_FILENAME: &str = "byok_model_reviews.json";

#[derive(Debug, Serialize, Deserialize)]
struct PersistedModelReviews {
    version: u8,
    reviews: Vec<ByokModelExperienceReview>,
}

fn reviews_path(data_dir: &Path) -> PathBuf {
    data_dir.join(REVIEWS_FILENAME)
}

/// Loads persisted BYOK model experience reviews from `<data_dir>/byok_model_reviews.json`.
/// Returns an empty list if the file does not exist or cannot be parsed.
pub fn load_byok_model_reviews(data_dir: &Path) -> Vec<ByokModelExperienceReview> {
    let path = reviews_path(data_dir);
    let Ok(bytes) = fs::read(&path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_slice::<PersistedModelReviews>(&bytes) else {
        return Vec::new();
    };
    parsed
        .reviews
        .into_iter()
        .take(MAX_BYOK_MODEL_REVIEWS)
        .collect()
}

/// Atomically persists BYOK model experience reviews to `<data_dir>/byok_model_reviews.json`.
pub fn save_byok_model_reviews(
    data_dir: &Path,
    reviews: &[ByokModelExperienceReview],
) -> Result<(), FabricError> {
    fs::create_dir_all(data_dir).map_err(|e| {
        FabricError::Internal(format!("failed to create data dir for model reviews: {e}"))
    })?;
    let payload = PersistedModelReviews {
        version: 1,
        reviews: reviews
            .iter()
            .take(MAX_BYOK_MODEL_REVIEWS)
            .cloned()
            .collect(),
    };
    let bytes = serde_json::to_vec_pretty(&payload)
        .map_err(|e| FabricError::Internal(format!("failed to serialize model reviews: {e}")))?;
    atomic_write_file(&reviews_path(data_dir), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ByokChannel;
    use tempfile::TempDir;

    #[test]
    fn model_reviews_roundtrip_atomically_on_disk() {
        let tmp = TempDir::new().expect("tempdir");
        assert!(load_byok_model_reviews(tmp.path()).is_empty());

        let sample = vec![ByokModelExperienceReview {
            review_id: "rev_1".to_string(),
            channel: ByokChannel::Image,
            provider_id: "ideogram".to_string(),
            model_id: "ideogram-v3-quality".to_string(),
            author: "Alex".to_string(),
            rating: 5,
            headline: "Clean poster lettering".to_string(),
            experience_notes: "Quoted titles render sharply without garbled letters.".to_string(),
            prompt_tip: Some("Wrap exact text in double quotes".to_string()),
            best_for_tags: vec!["Typography".to_string(), "Posters".to_string()],
            created_at: "2026-12-10T21:00:00Z".to_string(),
        }];

        save_byok_model_reviews(tmp.path(), &sample).expect("save reviews");
        let loaded = load_byok_model_reviews(tmp.path());
        assert_eq!(loaded, sample);
    }
}
