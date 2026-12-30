pub mod vault;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::FoliumError;

pub use vault::Vault;

/// Writes a value as pretty JSON atomically using a temporary file, fsync, and rename.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), FoliumError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| FoliumError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let tmp_path = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let json = serde_json::to_vec_pretty(value)?;

    let mut file = File::create(&tmp_path).map_err(|source| FoliumError::Io {
        path: tmp_path.clone(),
        source,
    })?;

    file.write_all(&json).map_err(|source| FoliumError::Io {
        path: tmp_path.clone(),
        source,
    })?;

    file.sync_all().map_err(|source| FoliumError::Io {
        path: tmp_path.clone(),
        source,
    })?;

    fs::rename(&tmp_path, path).map_err(|source| FoliumError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(())
}

/// Reads and deserializes a JSON file from disk.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, FoliumError> {
    let content = fs::read_to_string(path).map_err(|source| FoliumError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let value = serde_json::from_str(&content)?;
    Ok(value)
}
