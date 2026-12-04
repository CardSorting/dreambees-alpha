// [LAYER: PLUMBING]
//! Identifiers generation and validation.
//! Generates time-ordered UUIDv7 tokens with human-readable prefixes.
//! Pure stateless utilities with 0% I/O and zero upward zone dependencies.

use uuid::Uuid;

/// Generates a time-ordered unique identifier with a given prefix (e.g. "cnt_...", "rev_...").
pub fn generate_id(prefix: &str) -> String {
    let u = Uuid::now_v7();
    if prefix.is_empty() {
        u.to_string()
    } else {
        format!("{}_{}", prefix, u.simple())
    }
}

/// Generates a purely random UUIDv4 string for nonces or API keys.
pub fn generate_token() -> String {
    Uuid::new_v4().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_id() {
        let id1 = generate_id("post");
        assert!(id1.starts_with("post_"));
        assert_eq!(id1.len(), 5 + 32);

        let id2 = generate_id("post");
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_generate_token() {
        let t1 = generate_token();
        let t2 = generate_token();
        assert_eq!(t1.len(), 32);
        assert_ne!(t1, t2);
    }
}
