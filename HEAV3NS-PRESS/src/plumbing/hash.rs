// [LAYER: PLUMBING]
//! Cryptographic hashing primitives and Merkle root calculation.
//! Pure stateless utilities with 0% I/O and zero upward zone dependencies.

use sha2::{Digest, Sha256};

/// Computes the lowercase hex-encoded SHA-256 digest of arbitrary bytes.
pub fn sha256_digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Computes the raw 32-byte SHA-256 digest of arbitrary bytes.
pub fn sha256_raw(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let result = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

/// Verifies whether the given bytes match the expected lowercase hex hash.
pub fn verify_hash(bytes: &[u8], expected_hex: &str) -> bool {
    let computed = sha256_digest(bytes);
    computed.eq_ignore_ascii_case(expected_hex)
}

/// Computes a deterministic Merkle root from a slice of hex-encoded hashes.
/// Sorts the leaf hashes canonically, then hashes pairs iteratively until a single root remains.
pub fn compute_merkle_root(hashes: &[String]) -> String {
    if hashes.is_empty() {
        return sha256_digest(b"empty_tree");
    }
    if hashes.len() == 1 {
        return hashes[0].clone();
    }

    let mut current_level: Vec<String> = hashes.to_vec();
    current_level.sort();

    while current_level.len() > 1 {
        let mut next_level = Vec::new();
        for chunk in current_level.chunks(2) {
            if chunk.len() == 2 {
                let combined = format!("{}:{}", chunk[0], chunk[1]);
                next_level.push(sha256_digest(combined.as_bytes()));
            } else {
                // Odd element: hash with itself for balanced pairing
                let combined = format!("{}:{}", chunk[0], chunk[0]);
                next_level.push(sha256_digest(combined.as_bytes()));
            }
        }
        current_level = next_level;
    }

    current_level
        .into_iter()
        .next()
        .unwrap_or_else(|| sha256_digest(b"empty_tree"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_digest() {
        let digest = sha256_digest(b"hello world");
        assert_eq!(
            digest,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn test_verify_hash() {
        assert!(verify_hash(
            b"hello world",
            "B94D27B9934D3E08A52E52D7DA7DABFAC484EFE37A5380EE9088F7ACE2EFCDE9"
        ));
        assert!(!verify_hash(b"hello world", "deadbeef"));
    }

    #[test]
    fn test_merkle_root_deterministic() {
        let hashes = vec![
            sha256_digest(b"item1"),
            sha256_digest(b"item2"),
            sha256_digest(b"item3"),
        ];
        let root1 = compute_merkle_root(&hashes);
        let mut reversed = hashes.clone();
        reversed.reverse();
        let root2 = compute_merkle_root(&reversed);
        assert_eq!(root1, root2);
    }
}
