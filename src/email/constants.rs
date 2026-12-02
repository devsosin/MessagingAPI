use std::time::Duration;

/// Connections kept in the SMTP pool.
pub(super) const POOL_SIZE: u32 = 5;
/// How long a pooled connection may sit idle.
pub(super) const POOL_IDLE: Duration = Duration::from_secs(60);
/// SMTP command timeout.
pub(super) const TIMEOUT: Duration = Duration::from_secs(20);
