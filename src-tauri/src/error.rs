use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PaperkiteError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Entity not found: {0}")]
    NotFound(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Unsupported schema version {found} (max supported: {supported})")]
    UnsupportedSchemaVersion { found: u32, supported: u32 },

    #[error("Workspace is in degraded recovery mode: {0}")]
    StartupDegraded(String),

    #[error("Sync error: {0}")]
    Sync(String),

    #[error("Sync precondition failed: {0}")]
    SyncPreconditionFailed(String),

    #[error("Sync plan stale: {0}")]
    SyncPlanStale(String),

    #[error("Sync paused due to unresolved conflicts: {0}")]
    SyncConflictsPending(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Sync rate limited (retry after {retry_after_secs}s): {message}")]
    RateLimited {
        retry_after_secs: u64,
        message: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SerializedError {
    code: &'static str,
    message: String,
}

impl PaperkiteError {
    pub fn code(&self) -> &'static str {
        match self {
            PaperkiteError::Io(_) => "IO_ERROR",
            PaperkiteError::Serde(_) => "SERDE_ERROR",
            PaperkiteError::NotFound(_) => "NOT_FOUND",
            PaperkiteError::InvalidInput(_) => "INVALID_INPUT",
            PaperkiteError::UnsupportedSchemaVersion { .. } => "UNSUPPORTED_SCHEMA",
            PaperkiteError::StartupDegraded(_) => "STARTUP_DEGRADED",
            PaperkiteError::Sync(_) => "SYNC_ERROR",
            PaperkiteError::SyncPreconditionFailed(_) => "SYNC_PRECONDITION_FAILED",
            PaperkiteError::SyncPlanStale(_) => "SYNC_PLAN_STALE",
            PaperkiteError::SyncConflictsPending(_) => "SYNC_CONFLICTS_PENDING",
            PaperkiteError::Network(_) => "NETWORK_ERROR",
            PaperkiteError::RateLimited { .. } => "RATE_LIMITED",
        }
    }
}

impl Serialize for PaperkiteError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        SerializedError {
            code: self.code(),
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type PaperkiteResult<T> = Result<T, PaperkiteError>;
