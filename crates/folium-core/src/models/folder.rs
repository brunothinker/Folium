use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Virtual folder entry stored in `folders.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,

    #[serde(default)]
    pub sort_order: i32,

    #[serde(default)]
    pub pinned: bool,

    pub created_at: i64,
}

impl Folder {
    /// Creates a new virtual folder with a generated UUID v4.
    pub fn new(name: impl Into<String>, parent_id: Option<String>, now_unix: i64) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            parent_id,
            color: None,
            sort_order: 0,
            pinned: false,
            created_at: now_unix,
        }
    }
}
