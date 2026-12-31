use std::fs;
use std::path::{Path, PathBuf};

use crate::error::FoliumError;
use crate::models::{Block, Folder, Note};
use crate::storage::{read_json, write_json_atomic};

/// Local vault handle managing note, folder, and trash storage.
#[derive(Debug, Clone)]
pub struct Vault {
    root: PathBuf,
}

impl Vault {
    /// Opens a vault at `root` and ensures its directories exist.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, FoliumError> {
        let vault = Self { root: root.into() };
        vault.ensure_layout()?;
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn notes_dir(&self) -> PathBuf {
        self.root.join("notes")
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.root.join(".trash")
    }

    pub fn folders_path(&self) -> PathBuf {
        self.root.join("folders.json")
    }

    fn note_path(&self, id: &str) -> PathBuf {
        self.notes_dir().join(format!("{id}.json"))
    }

    fn trash_note_path(&self, id: &str) -> PathBuf {
        self.trash_dir().join(format!("{id}.json"))
    }

    fn ensure_layout(&self) -> Result<(), FoliumError> {
        for dir in [self.notes_dir(), self.trash_dir()] {
            fs::create_dir_all(&dir).map_err(|source| FoliumError::Io { path: dir, source })?;
        }
        Ok(())
    }

    // --- Notes ---

    /// Saves a note atomically inside `notes/<id>.json`.
    pub fn save_note(&self, note: &Note) -> Result<(), FoliumError> {
        write_json_atomic(&self.note_path(&note.id), note)
    }

    /// Updates title and content of an existing note, writing only if something changed.
    /// Fails for trashed or deleted notes, so they are never written back.
    pub fn update_note_content(
        &self,
        id: &str,
        title: String,
        blocks: Vec<Block>,
        now_unix: i64,
    ) -> Result<Note, FoliumError> {
        let disk = self.load_note(id)?;
        let mut updated = disk.clone();
        updated.title = title;
        updated.blocks = blocks;
        if updated != disk {
            updated.updated_at = now_unix;
            self.save_note(&updated)?;
        }
        Ok(updated)
    }

    /// Loads a single active note by ID.
    pub fn load_note(&self, id: &str) -> Result<Note, FoliumError> {
        let path = self.note_path(id);
        if !path.exists() {
            return Err(FoliumError::NoteNotFound(id.to_string()));
        }
        read_json(&path)
    }

    /// Lists all active notes in `notes/`, sorted by `updated_at` descending.
    pub fn list_notes(&self) -> Result<Vec<Note>, FoliumError> {
        self.read_notes_from_dir(&self.notes_dir())
    }

    /// Moves a note to another virtual folder (`None` = vault root).
    pub fn move_note_to_folder(
        &self,
        note_id: &str,
        folder_id: Option<String>,
        now_unix: i64,
    ) -> Result<Note, FoliumError> {
        if let Some(ref fid) = folder_id {
            let folders = self.load_folders()?;
            if !folders.iter().any(|f| &f.id == fid) {
                return Err(FoliumError::FolderNotFound(fid.clone()));
            }
        }

        let mut note = self.load_note(note_id)?;
        note.folder_id = folder_id;
        note.updated_at = now_unix;
        self.save_note(&note)?;
        Ok(note)
    }

    /// Sets the pinned state of an active note without altering `updated_at`.
    pub fn set_note_pinned(&self, note_id: &str, pinned: bool) -> Result<Note, FoliumError> {
        let mut note = self.load_note(note_id)?;
        if note.pinned != pinned {
            note.pinned = pinned;
            self.save_note(&note)?;
        }
        Ok(note)
    }

    // --- Folders ---

    /// Loads all virtual folders from `folders.json`.
    pub fn load_folders(&self) -> Result<Vec<Folder>, FoliumError> {
        let path = self.folders_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        read_json(&path)
    }

    /// Saves the full list of virtual folders atomically.
    pub fn save_folders(&self, folders: &[Folder]) -> Result<(), FoliumError> {
        write_json_atomic(&self.folders_path(), &folders)
    }

    /// Creates and persists a new virtual folder.
    pub fn create_folder(
        &self,
        name: impl Into<String>,
        parent_id: Option<String>,
        now_unix: i64,
    ) -> Result<Folder, FoliumError> {
        let mut folders = self.load_folders()?;
        let folder = Folder::new(name, parent_id, now_unix);
        folders.push(folder.clone());
        self.save_folders(&folders)?;
        Ok(folder)
    }

    /// Renames an existing virtual folder.
    pub fn rename_folder(
        &self,
        folder_id: &str,
        new_name: impl Into<String>,
    ) -> Result<Folder, FoliumError> {
        let mut folders = self.load_folders()?;
        let folder = folders
            .iter_mut()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| FoliumError::FolderNotFound(folder_id.to_string()))?;

        folder.name = new_name.into();
        let updated = folder.clone();
        self.save_folders(&folders)?;
        Ok(updated)
    }

    /// Sets the pinned state of a folder in `folders.json`.
    pub fn set_folder_pinned(&self, folder_id: &str, pinned: bool) -> Result<Folder, FoliumError> {
        let mut folders = self.load_folders()?;
        let folder = folders
            .iter_mut()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| FoliumError::FolderNotFound(folder_id.to_string()))?;

        if folder.pinned != pinned {
            folder.pinned = pinned;
            let updated = folder.clone();
            self.save_folders(&folders)?;
            return Ok(updated);
        }
        Ok(folder.clone())
    }

    /// Deletes a folder (and its subfolders) and moves contained notes to `.trash/`.
    pub fn delete_folder(&self, folder_id: &str, now_unix: i64) -> Result<(), FoliumError> {
        let folders = self.load_folders()?;
        if !folders.iter().any(|f| f.id == folder_id) {
            return Err(FoliumError::FolderNotFound(folder_id.to_string()));
        }

        // Collect the target folder and all descendants.
        let to_remove = Self::collect_folder_tree(&folders, folder_id);

        // Persist removed folders in `.trash/folders.json`.
        let mut trashed_folders = self.list_trashed_folders()?;
        for f in &folders {
            if to_remove.contains(&f.id) && !trashed_folders.iter().any(|tf| tf.id == f.id) {
                trashed_folders.push(f.clone());
            }
        }
        write_json_atomic(&self.trash_folders_path(), &trashed_folders)?;

        // Trash notes belonging to removed folders, preserving `folder_id` and marking origin.
        for mut note in self.list_notes()? {
            if let Some(ref fid) = note.folder_id
                && to_remove.contains(fid)
            {
                let active_path = self.note_path(&note.id);
                note.deleted_at = Some(now_unix);
                note.updated_at = now_unix;
                note.trashed_with_folder = Some(fid.clone());
                write_json_atomic(&self.trash_note_path(&note.id), &note)?;
                fs::remove_file(&active_path).map_err(|source| FoliumError::Io {
                    path: active_path,
                    source,
                })?;
            }
        }

        // Remove deleted folders from `folders.json`.
        let remaining: Vec<Folder> = folders
            .into_iter()
            .filter(|f| !to_remove.contains(&f.id))
            .collect();
        self.save_folders(&remaining)?;
        Ok(())
    }

    // --- Trash ---

    /// Moves an active note into `.trash/` and sets `deleted_at`.
    pub fn trash_note(&self, id: &str, now_unix: i64) -> Result<Note, FoliumError> {
        let active_path = self.note_path(id);
        let mut note = self.load_note(id)?;
        note.deleted_at = Some(now_unix);
        note.updated_at = now_unix;
        note.trashed_with_folder = None;

        write_json_atomic(&self.trash_note_path(id), &note)?;
        fs::remove_file(&active_path).map_err(|source| FoliumError::Io {
            path: active_path,
            source,
        })?;
        Ok(note)
    }

    /// Restores a trashed note back into `notes/` and clears `deleted_at`.
    pub fn restore_note(&self, id: &str, now_unix: i64) -> Result<Note, FoliumError> {
        let trash_path = self.trash_note_path(id);
        if !trash_path.exists() {
            return Err(FoliumError::NoteNotFound(id.to_string()));
        }

        let mut note: Note = read_json(&trash_path)?;
        if let Some(ref fid) = note.folder_id {
            let active_folders = self.load_folders()?;
            if !active_folders.iter().any(|f| &f.id == fid) {
                note.folder_id = None;
            }
        }
        note.deleted_at = None;
        note.trashed_with_folder = None;
        note.updated_at = now_unix;

        self.save_note(&note)?;
        fs::remove_file(&trash_path).map_err(|source| FoliumError::Io {
            path: trash_path,
            source,
        })?;
        Ok(note)
    }

    /// Permanently deletes a note from `.trash/`.
    pub fn delete_trashed_note(&self, id: &str) -> Result<(), FoliumError> {
        let trash_path = self.trash_note_path(id);
        if !trash_path.exists() {
            return Err(FoliumError::NoteNotFound(id.to_string()));
        }

        fs::remove_file(&trash_path).map_err(|source| FoliumError::Io {
            path: trash_path,
            source,
        })?;
        Ok(())
    }

    /// Lists all notes currently in `.trash/`, sorted by `updated_at` descending.
    pub fn list_trashed_notes(&self) -> Result<Vec<Note>, FoliumError> {
        self.read_notes_from_dir(&self.trash_dir())
    }

    fn trash_folders_path(&self) -> PathBuf {
        self.trash_dir().join("folders.json")
    }

    /// Lists all folders currently in `.trash/folders.json`.
    pub fn list_trashed_folders(&self) -> Result<Vec<Folder>, FoliumError> {
        let path = self.trash_folders_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        read_json(&path)
    }

    /// Restores a folder (and its subfolders and notes) from `.trash/`.
    pub fn restore_folder(&self, folder_id: &str, now_unix: i64) -> Result<(), FoliumError> {
        let trashed_folders = self.list_trashed_folders()?;
        if !trashed_folders.iter().any(|f| f.id == folder_id) {
            return Err(FoliumError::FolderNotFound(folder_id.to_string()));
        }

        let to_restore = Self::collect_folder_tree(&trashed_folders, folder_id);

        // Restore folders into `folders.json`.
        let mut active_folders = self.load_folders()?;
        for f in &trashed_folders {
            if to_restore.contains(&f.id) && !active_folders.iter().any(|af| af.id == f.id) {
                active_folders.push(f.clone());
            }
        }
        self.save_folders(&active_folders)?;

        // Restore only notes that were trashed together with the restored folder(s).
        for mut note in self.list_trashed_notes()? {
            if let Some(ref twf) = note.trashed_with_folder
                && to_restore.contains(twf)
            {
                let trash_path = self.trash_note_path(&note.id);
                note.deleted_at = None;
                note.trashed_with_folder = None;
                note.updated_at = now_unix;
                self.save_note(&note)?;
                if trash_path.exists() {
                    fs::remove_file(&trash_path).map_err(|source| FoliumError::Io {
                        path: trash_path,
                        source,
                    })?;
                }
            }
        }

        let remaining: Vec<Folder> = trashed_folders
            .into_iter()
            .filter(|f| !to_restore.contains(&f.id))
            .collect();
        write_json_atomic(&self.trash_folders_path(), &remaining)?;
        Ok(())
    }

    /// Permanently deletes a folder (and its subfolders and notes) from `.trash/`.
    pub fn delete_trashed_folder(&self, folder_id: &str) -> Result<(), FoliumError> {
        let trashed_folders = self.list_trashed_folders()?;
        let to_remove = Self::collect_folder_tree(&trashed_folders, folder_id);

        for note in self.list_trashed_notes()? {
            if let Some(ref fid) = note.folder_id
                && to_remove.contains(fid)
            {
                self.delete_trashed_note(&note.id)?;
            }
        }

        let remaining: Vec<Folder> = trashed_folders
            .into_iter()
            .filter(|f| !to_remove.contains(&f.id))
            .collect();
        write_json_atomic(&self.trash_folders_path(), &remaining)?;
        Ok(())
    }

    /// Empties all folders metadata from `.trash/folders.json`.
    pub fn clear_trashed_folders(&self) -> Result<(), FoliumError> {
        let path = self.trash_folders_path();
        if path.exists() {
            fs::remove_file(&path).map_err(|source| FoliumError::Io { path, source })?;
        }
        Ok(())
    }

    fn collect_folder_tree(folders: &[Folder], root_id: &str) -> Vec<String> {
        let mut ids = vec![root_id.to_string()];
        let mut idx = 0;
        while idx < ids.len() {
            let cur = ids[idx].clone();
            for f in folders {
                if f.parent_id.as_deref() == Some(cur.as_str()) && !ids.contains(&f.id) {
                    ids.push(f.id.clone());
                }
            }
            idx += 1;
        }
        ids
    }

    fn read_notes_from_dir(&self, dir: &Path) -> Result<Vec<Note>, FoliumError> {
        let mut notes = Vec::new();

        for entry in fs::read_dir(dir).map_err(|source| FoliumError::Io {
            path: dir.to_path_buf(),
            source,
        })? {
            let path = entry
                .map_err(|source| FoliumError::Io {
                    path: dir.to_path_buf(),
                    source,
                })?
                .path();

            if path.extension().and_then(|ext| ext.to_str()) == Some("json")
                && path.file_name().and_then(|n| n.to_str()) != Some("folders.json")
            {
                match read_json::<Note>(&path) {
                    Ok(note) => notes.push(note),
                    Err(err) => eprintln!("Skipping corrupt note {}: {err}", path.display()),
                }
            }
        }

        notes.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        Ok(notes)
    }
}
