// [LAYER: PLUMBING]
//! Deterministic slugification and slug validation.
//! Pure stateless utilities with 0% I/O and zero upward zone dependencies.

/// Transforms raw text into a clean, URL-safe slug.
/// Converts to lowercase, strips diacritics/non-alphanumerics, replaces whitespace and underscores
/// with hyphens, collapses sequential hyphens, and trims leading/trailing hyphens.
pub fn slugify(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut last_was_dash = true; // prevent leading dash

    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_was_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !last_was_dash {
            slug.push('-');
            last_was_dash = true;
        }
    }

    if slug.ends_with('-') {
        slug.pop();
    }

    if slug.is_empty() {
        "untitled".to_string()
    } else {
        slug
    }
}

/// Checks whether a slug meets strict publication standards:
/// - 1 to 100 characters in length
/// - Only lowercase ASCII alphanumerics, hyphens, and underscores
/// - Does not start or end with a hyphen or underscore
pub fn is_valid_slug(slug: &str) -> bool {
    if slug.is_empty() || slug.len() > 100 {
        return false;
    }

    if slug.starts_with('-') || slug.starts_with('_') || slug.ends_with('-') || slug.ends_with('_')
    {
        return false;
    }

    slug.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slugify() {
        assert_eq!(slugify("Hello World! 2026"), "hello-world-2026");
        assert_eq!(
            slugify("   multiple   spaces  -- and dashes  "),
            "multiple-spaces-and-dashes"
        );
        assert_eq!(slugify("Special #$%^&* Characters!"), "special-characters");
        assert_eq!(slugify(""), "untitled");
    }

    #[test]
    fn test_is_valid_slug() {
        assert!(is_valid_slug("valid-slug-123"));
        assert!(is_valid_slug("my_post"));
        assert!(!is_valid_slug("-invalid"));
        assert!(!is_valid_slug("invalid-"));
        assert!(!is_valid_slug("Invalid-Uppercase"));
        assert!(!is_valid_slug("invalid spaces"));
        assert!(!is_valid_slug(""));
    }
}
