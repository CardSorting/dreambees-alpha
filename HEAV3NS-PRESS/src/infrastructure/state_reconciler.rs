// [LAYER: INFRASTRUCTURE]
//! Autonomous State Reconciler & Quarantine Ledger.
//! Implements IStateReconciler to isolate corrupt records and manage self-healing state.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::interfaces::{IStateReconciler, QuarantineEntry, QuarantineResolution};

pub struct StateReconciler {
    quarantine_dir: PathBuf,
    ledger_path: PathBuf,
}

impl StateReconciler {
    pub fn new<P: AsRef<Path>>(quarantine_dir: P) -> Result<Self, String> {
        let p = quarantine_dir.as_ref().to_path_buf();
        fs::create_dir_all(&p)
            .map_err(|e| format!("Failed to create quarantine dir {p:?}: {e}"))?;
        let ledger_path = p.join("ledger.json");
        Ok(Self {
            quarantine_dir: p,
            ledger_path,
        })
    }

    /// Sanitizes an ID string so it cannot perform directory traversal.
    pub fn sanitize_id(id: &str) -> String {
        let sanitized: String = id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if sanitized.is_empty() {
            "quarantine_unnamed".to_string()
        } else {
            sanitized
        }
    }

    fn read_ledger(&self) -> Result<Vec<QuarantineEntry>, String> {
        if !self.ledger_path.exists() {
            return Ok(Vec::new());
        }
        let data = fs::read_to_string(&self.ledger_path).map_err(|e| {
            format!(
                "Failed to read quarantine ledger {:?}: {}",
                self.ledger_path, e
            )
        })?;
        if data.trim().is_empty() {
            return Ok(Vec::new());
        }
        match serde_json::from_str(&data) {
            Ok(entries) => Ok(entries),
            Err(_) => {
                // Self-preserve corrupted ledger to raw forensic file and start clean
                let corrupt_path = self.quarantine_dir.join(format!(
                    "ledger.corrupted.{}.json",
                    chrono::Utc::now().timestamp_millis()
                ));
                let _ = fs::write(&corrupt_path, &data);
                Ok(Vec::new())
            }
        }
    }

    fn write_ledger(&self, entries: &[QuarantineEntry]) -> Result<(), String> {
        let temp = self.ledger_path.with_extension(format!(
            "tmp_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let json = serde_json::to_string_pretty(entries)
            .map_err(|e| format!("Failed to serialize quarantine ledger: {e}"))?;
        fs::write(&temp, json).map_err(|e| format!("Failed to write quarantine temp: {e}"))?;
        fs::rename(&temp, &self.ledger_path)
            .map_err(|e| format!("Failed to atomically rename quarantine ledger: {e}"))?;
        Ok(())
    }
}

impl IStateReconciler for StateReconciler {
    fn isolate_to_quarantine(&mut self, entry: &QuarantineEntry) -> Result<(), String> {
        // 1. Preserve the raw payload as a dedicated forensic file with sanitized name
        let safe_id = Self::sanitize_id(&entry.id);
        let raw_file = self.quarantine_dir.join(format!("{safe_id}.raw"));
        fs::write(&raw_file, &entry.raw_payload)
            .map_err(|e| format!("Failed to preserve raw quarantine payload {raw_file:?}: {e}"))?;

        // 2. Append to ledger atomically
        let mut entries = self.read_ledger()?;
        entries.push(entry.clone());
        self.write_ledger(&entries)?;

        Ok(())
    }

    fn list_quarantine(&self) -> Result<Vec<QuarantineEntry>, String> {
        self.read_ledger()
    }

    fn resolve_quarantine(
        &mut self,
        id: &str,
        resolution: QuarantineResolution,
    ) -> Result<bool, String> {
        let mut entries = self.read_ledger()?;
        let mut found = false;
        for entry in &mut entries {
            if entry.id == id {
                entry.resolution = resolution.clone();
                found = true;
                break;
            }
        }
        if found {
            self.write_ledger(&entries)?;
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::interfaces::QuarantineReason;
    use tempfile::tempdir;

    #[test]
    fn test_quarantine_isolation_and_resolution() {
        let dir = tempdir().unwrap();
        let mut reconciler = StateReconciler::new(dir.path()).unwrap();

        let entry = QuarantineEntry::new(
            "item_123",
            QuarantineReason::CorruptedRecord {
                details: "Unparseable line".to_string(),
            },
            "{bad:json}",
        );

        reconciler.isolate_to_quarantine(&entry).unwrap();
        let list = reconciler.list_quarantine().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].item_id, "item_123");

        reconciler
            .resolve_quarantine(
                &entry.id,
                QuarantineResolution::RestoredFromRevision {
                    revision_id: "rev_456".to_string(),
                },
            )
            .unwrap();

        let updated = reconciler.list_quarantine().unwrap();
        assert_eq!(
            updated[0].resolution,
            QuarantineResolution::RestoredFromRevision {
                revision_id: "rev_456".to_string()
            }
        );
    }
}
