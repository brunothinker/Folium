pub mod config;
pub mod error;
pub mod models;
pub mod storage;

pub use config::{AppConfig, AutoSaveMode, ShortcutsConfig, SidebarSize, SortOrder, ThemeMode};
pub use error::FoliumError;
pub use models::{Block, Folder, Note, Span, TextAlign};
pub use storage::Vault;
