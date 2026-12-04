// [LAYER: DOMAIN]
//! Formal trait contract for Autonomous Backup creation, verification, and restoration.
//! Pure Domain abstraction (0% I/O, no concrete dependencies).

use crate::domain::backup::{BackupManifest, BackupSummary};
use crate::domain::content::ContentItem;

/// Abstract contract for atomic backup generation and verified restores.
pub trait IBackupEngine: Send + Sync {
    /// Creates an atomic verified backup package and returns its unique ID.
    fn create_backup(
        &mut self,
        manifest: &BackupManifest,
        items: &[ContentItem],
        blobs: &[String],
    ) -> Result<String, String>;

    /// Verifies cryptographic integrity (Merkle root + SHA-256 hashes) of a backup.
    fn verify_backup(&self, backup_id: &str) -> Result<bool, String>;

    /// Restores content items from an uncorrupted verified backup.
    fn restore_backup(&mut self, backup_id: &str) -> Result<Vec<ContentItem>, String>;

    /// Lists all available backups with their verification status.
    fn list_backups(&self) -> Result<Vec<BackupSummary>, String>;

    /// Prunes older backups to respect retention policy while preserving at least one verified backup.
    fn prune_backups(&mut self, max_retain: usize) -> Result<usize, String>;
}

/// Formal trait alias for BackupManager implementations.
pub trait IBackupManager: IBackupEngine {}
impl<T: IBackupEngine + ?Sized> IBackupManager for T {}
