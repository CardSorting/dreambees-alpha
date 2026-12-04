// [LAYER: UI]
//! CLI Output Formatter and Terminal Presenter.
//! Formats system diagnostics, content tables, and audit logs for terminal display.

use crate::domain::content::{ContentItem, ContentRevision};
use crate::domain::health::{HealthState, SystemDiagnostics};
use crate::domain::quarantine::QuarantineEntry;
use crate::plumbing::time::format_iso8601;

/// Formats a list of content items into a terminal table.
pub fn format_content_table(items: &[ContentItem]) -> String {
    if items.is_empty() {
        return "No content items found.\n".to_string();
    }

    let mut out = String::new();
    out.push_str(&format!(
        "{:<36} | {:<20} | {:<12} | {:<10} | {}\n",
        "ID", "SLUG", "STATUS", "AUTHOR", "TITLE"
    ));
    out.push_str(&format!(
        "{:-<36}-+-{:-<20}-+-{:-<12}-+-{:-<10}-+-{:-<30}\n",
        "", "", "", "", ""
    ));

    for item in items {
        let status_str = match item.status {
            crate::domain::content::ContentStatus::Draft => "Draft".to_string(),
            crate::domain::content::ContentStatus::Published(_) => "Published".to_string(),
            crate::domain::content::ContentStatus::Scheduled(_) => "Scheduled".to_string(),
            crate::domain::content::ContentStatus::Archived(_) => "Archived".to_string(),
        };

        out.push_str(&format!(
            "{:<36} | {:<20} | {:<12} | {:<10} | {}\n",
            item.id,
            truncate(&item.slug, 20),
            status_str,
            truncate(&item.author, 10),
            truncate(&item.title, 40)
        ));
    }

    out
}

/// Formats revision history for a content item into a terminal table.
pub fn format_revisions_table(revisions: &[ContentRevision]) -> String {
    if revisions.is_empty() {
        return "No revisions recorded for this content item.\n".to_string();
    }

    let mut out = String::new();
    out.push_str(&format!(
        "{:<6} | {:<36} | {:<25} | {:<16} | {:<16} | {}\n",
        "VER", "REVISION ID", "TIMESTAMP", "AUTHOR", "INTEGRITY", "TITLE"
    ));
    out.push_str(&format!(
        "{:-<6}-+-{:-<36}-+-{:-<25}-+-{:-<16}-+-{:-<16}-+-{:-<25}\n",
        "", "", "", "", "", ""
    ));

    for rev in revisions {
        let intact = if rev.verify_integrity() {
            "INTACT (VALID)"
        } else {
            "CORRUPTED"
        };
        out.push_str(&format!(
            "{:<6} | {:<36} | {:<25} | {:<16} | {:<16} | {}\n",
            format!("v{}", rev.version),
            rev.id,
            format_iso8601(&rev.created_at),
            truncate(&rev.author, 16),
            intact,
            truncate(&rev.title, 25)
        ));
    }

    out
}

/// Formats quarantined items into a terminal table.
pub fn format_quarantine_table(entries: &[QuarantineEntry]) -> String {
    if entries.is_empty() {
        return "Quarantine is empty. Zero corrupted or isolated records.\n".to_string();
    }

    let mut out = String::new();
    out.push_str(&format!(
        "{:<36} | {:<25} | {:<20} | {}\n",
        "QUARANTINE ID", "TIMESTAMP", "REASON", "RESOLUTION"
    ));
    out.push_str(&format!(
        "{:-<36}-+-{:-<25}-+-{:-<20}-+-{:-<25}\n",
        "", "", "", ""
    ));

    for entry in entries {
        let reason_str = match &entry.reason {
            crate::domain::quarantine::QuarantineReason::HashMismatch { .. } => {
                "Hash Mismatch".to_string()
            }
            crate::domain::quarantine::QuarantineReason::CorruptedRecord { details } => {
                format!("Corrupt: {}", truncate(details, 15))
            }
            crate::domain::quarantine::QuarantineReason::DanglingCasReference { missing_hash } => {
                format!("Dangling CAS: {}", truncate(missing_hash, 15))
            }
            crate::domain::quarantine::QuarantineReason::InterruptedWrite { partial_bytes } => {
                format!("Torn Write ({partial_bytes} bytes)")
            }
        };

        let res_str = match &entry.resolution {
            crate::domain::quarantine::QuarantineResolution::Pending => "Pending".to_string(),
            crate::domain::quarantine::QuarantineResolution::RestoredFromRevision {
                revision_id,
            } => format!("Restored ({})", truncate(revision_id, 10)),
            crate::domain::quarantine::QuarantineResolution::PreservedForForensics => {
                "Preserved Forensics".to_string()
            }
        };

        out.push_str(&format!(
            "{:<36} | {:<25} | {:<20} | {}\n",
            entry.id,
            format_iso8601(&entry.isolated_at),
            reason_str,
            res_str
        ));
    }

    out
}

/// Formats a concise operational status summary.
pub fn format_status_summary(diag: &SystemDiagnostics) -> String {
    let state_str = match diag.state {
        HealthState::Green => "GREEN (HEALTHY)",
        HealthState::Degraded => "DEGRADED (WARNING)",
        HealthState::Critical => "CRITICAL (LOCKDOWN)",
    };

    format!(
        "Status: {} | Uptime: {}s | Total Items: {} | Published: {} | Quarantine: {} | Storage: {}\n",
        state_str,
        diag.uptime_seconds,
        diag.total_items,
        diag.published_items,
        diag.quarantined_items,
        format_bytes(diag.total_storage_bytes)
    )
}

/// Formats a raw byte count into human-readable units (B, KB, MB, GB).
pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Formats system health diagnostics with status badges.
pub fn format_doctor_report(diag: &SystemDiagnostics) -> String {
    let mut out = String::new();
    out.push_str("======================================================================\n");
    out.push_str("  HEAV3NS-PRESS AUTONOMOUS HEALTH DOCTOR REPORT\n");
    out.push_str("======================================================================\n");

    let badge = match diag.state {
        HealthState::Green => "[STATE: GREEN / HEALTHY]",
        HealthState::Degraded => "[STATE: DEGRADED / WARNING]",
        HealthState::Critical => "[STATE: CRITICAL / LOCKDOWN]",
    };
    out.push_str(&format!("System Status   : {badge}\n"));
    out.push_str(&format!(
        "Uptime          : {} seconds\n",
        diag.uptime_seconds
    ));
    out.push_str(&format!(
        "Total Items     : {} (Published: {})\n",
        diag.total_items, diag.published_items
    ));
    out.push_str(&format!("Quarantine Items: {}\n", diag.quarantined_items));
    out.push_str(&format!(
        "CAS Blobs       : {} (Storage: {} KB)\n",
        diag.cas_blobs,
        diag.total_storage_bytes / 1024
    ));
    out.push_str(&format!(
        "Autonomous Ticks: {}\n",
        diag.autonomous_ticks_total
    ));
    if let Some(ref t) = diag.last_tick_at {
        out.push_str(&format!("Last Tick At    : {}\n", format_iso8601(t)));
    }
    out.push_str("----------------------------------------------------------------------\n");
    out.push_str("SUBSYSTEM CHECKS:\n");
    for check in &diag.checks {
        let tag = if check.healthy { "[PASS]" } else { "[FAIL]" };
        out.push_str(&format!(
            "  {:<6} {:<20} : {}\n",
            tag, check.name, check.message
        ));
    }

    if !diag.active_alerts.is_empty() {
        out.push_str("----------------------------------------------------------------------\n");
        out.push_str("ACTIVE ALERTS:\n");
        for alert in &diag.active_alerts {
            out.push_str(&format!("  ! {alert}\n"));
        }
    }
    out.push_str("======================================================================\n");

    out
}

fn truncate(s: &str, max: usize) -> String {
    let char_count = s.chars().count();
    if char_count > max {
        let take_len = max.saturating_sub(3);
        let prefix: String = s.chars().take(take_len).collect();
        format!("{prefix}...")
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_truncate_multibyte_utf8() {
        let s = "你好世界，这是测试文章！".repeat(3);
        let truncated = truncate(&s, 10);
        assert!(truncated.ends_with("..."));
        assert_eq!(truncated.chars().count(), 10);
    }

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.00 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.00 MB");
    }
}
