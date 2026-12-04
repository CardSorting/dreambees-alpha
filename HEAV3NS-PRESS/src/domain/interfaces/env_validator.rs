// [LAYER: DOMAIN]
//! Formal trait contract for Environment and Host Resource validation.
//! Pure Domain abstraction (0% I/O, no concrete dependencies).

/// Report on disk space availability.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DiskSpaceReport {
    pub available_bytes: u64,
    pub total_bytes: u64,
    pub is_critical: bool,
}

/// Comprehensive environment assessment report.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentReport {
    pub filesystem_writable: bool,
    pub disk: DiskSpaceReport,
    pub memory_rss_bytes: u64,
    pub system_healthy: bool,
    pub issues: Vec<String>,
}

/// Abstract contract for environmental probing and host safety checks.
pub trait IEnvironmentValidator: Send + Sync {
    /// Validates directory permissions, disk headroom, and system health.
    fn validate_environment(&self) -> Result<EnvironmentReport, String>;

    /// Inspects available disk space.
    fn check_disk_space(&self) -> Result<DiskSpaceReport, String>;

    /// Validates write access to data directories.
    fn check_permissions(&self) -> Result<bool, String>;
}

/// Formal trait alias for SysInspector implementations.
pub trait ISysInspector: IEnvironmentValidator {}
impl<T: IEnvironmentValidator + ?Sized> ISysInspector for T {}
