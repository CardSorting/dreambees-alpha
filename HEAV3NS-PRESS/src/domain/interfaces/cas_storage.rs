// [LAYER: DOMAIN]
//! Formal trait contract for Content-Addressable Storage (CAS).
//! Pure Domain abstraction (0% I/O, no concrete dependencies).

/// Abstract contract for storing and retrieving immutable blobs by SHA-256 hash.
pub trait ICasStorage: Send + Sync {
    /// Stores binary data and returns its lowercase hex SHA-256 hash.
    fn put_blob(&mut self, data: &[u8]) -> Result<String, String>;

    /// Retrieves binary data for a given SHA-256 hash.
    fn get_blob(&self, hash: &str) -> Result<Option<Vec<u8>>, String>;

    /// Checks if a blob exists in storage.
    fn has_blob(&self, hash: &str) -> bool;

    /// Verifies that the stored blob has not suffered bitrot or corruption.
    fn verify_blob_integrity(&self, hash: &str) -> Result<bool, String>;

    /// Lists all stored blob hashes.
    fn list_blobs(&self) -> Result<Vec<String>, String>;

    /// Deletes a blob if no longer referenced.
    fn delete_blob(&mut self, hash: &str) -> Result<bool, String>;

    /// Returns the total bytes consumed by all stored blobs.
    fn total_bytes(&self) -> u64;

    /// Verifies all blobs in storage and returns list of corrupted hashes, if any.
    fn audit_all_blobs(&self) -> Result<Vec<String>, String>;
}

/// Formal trait alias for CasStore implementations.
pub trait ICasStore: ICasStorage {}
impl<T: ICasStorage + ?Sized> ICasStore for T {}
