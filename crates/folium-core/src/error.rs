use std::path::PathBuf;

use thiserror::Error;

/// Core error type for vault and persistence operations.
#[derive(Debug, Error)]
pub enum FoliumError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Note not found: {0}")]
    NoteNotFound(String),

    #[error("Folder not found: {0}")]
    FolderNotFound(String),
}
