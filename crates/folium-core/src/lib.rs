pub mod config;
pub mod error;
pub mod models;
pub mod storage;

pub use config::{AppConfig, ShortcutsConfig, SidebarSize, SortOrder, TabsMode, ThemeMode};
pub use error::FoliumError;
pub use models::{Block, Folder, Note, Span, TableCell, TextAlign};
pub use storage::Vault;
pub mod search;
