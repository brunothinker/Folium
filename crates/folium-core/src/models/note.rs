use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::block::Block;

/// Persistent document model for a single note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,

    #[serde(default)]
    pub pinned: bool,

    #[serde(default)]
    pub archived: bool,

    #[serde(default)]
    pub locked: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_color: Option<String>,

    #[serde(default)]
    pub tags: Vec<String>,

    pub created_at: i64,
    pub updated_at: i64,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_accessed_at: Option<i64>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub trashed_with_folder: Option<String>,

    #[serde(default)]
    pub blocks: Vec<Block>,
}

impl Note {
    /// Creates a new note with a generated UUID v4.
    pub fn new(title: impl Into<String>, now_unix: i64) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            folder_id: None,
            pinned: false,
            archived: false,
            locked: false,
            card_color: None,
            tags: Vec::new(),
            created_at: now_unix,
            updated_at: now_unix,
            last_accessed_at: Some(now_unix),
            deleted_at: None,
            trashed_with_folder: None,
            blocks: Vec::new(),
        }
    }
}
