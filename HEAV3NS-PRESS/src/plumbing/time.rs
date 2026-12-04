// [LAYER: PLUMBING]
//! RFC 3339 / ISO 8601 time handling and formatting.
//! Pure stateless utilities with 0% I/O and zero upward zone dependencies.

use chrono::{DateTime, Utc};

/// Returns the current UTC time.
pub fn now_utc() -> DateTime<Utc> {
    Utc::now()
}

/// Returns the current UTC time formatted as an ISO 8601 string.
pub fn now_iso8601() -> String {
    format_iso8601(&now_utc())
}

/// Formats a DateTime<Utc> into standard RFC 3339 / ISO 8601 string.
pub fn format_iso8601(dt: &DateTime<Utc>) -> String {
    dt.to_rfc3339()
}

/// Parses an RFC 3339 / ISO 8601 string into DateTime<Utc>.
pub fn parse_iso8601(s: &str) -> Result<DateTime<Utc>, String> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("Failed to parse ISO 8601 timestamp '{s}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_time_roundtrip() {
        let now = now_utc();
        let formatted = format_iso8601(&now);
        let parsed = parse_iso8601(&formatted).expect("Must parse valid RFC 3339");
        assert_eq!(now.timestamp(), parsed.timestamp());
    }

    #[test]
    fn test_parse_invalid() {
        assert!(parse_iso8601("not-a-date").is_err());
    }
}
