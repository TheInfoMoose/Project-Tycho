use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod fs_core;
pub mod ops;
pub mod preview;
pub mod tui;

pub use fs_core::{
    index_directory, index_miller_columns, DirListing, FileEntry, FilterQuery, IndexWorker,
    MillerSnapshot,
};
pub use ops::{
    copy_entries, delete_entries_permanent, discover_mounts, execute_bulk_rename, inspect_archive,
    move_entries, parse_proc_mounts, plan_bulk_rename, restore_trashed_item, trash_entries,
    ArchiveEntry, ArchiveSummary, CopyConflictPolicy, MountActionRunner, MountEntry,
    RenamePlanEntry, SystemMountRunner, TrashedItem,
};

pub const FILES_CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum FilesError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("destination already exists: {}", .0.display())]
    DestinationExists(PathBuf),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("bulk rename count mismatch: expected {expected}, got {actual}")]
    BulkRenameMismatch { expected: usize, actual: usize },
    #[error("archive error: {0}")]
    Archive(String),
    #[error("mount error: {0}")]
    Mount(String),
    #[error("validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    #[default]
    Name,
    Size,
    Modified,
    Extension,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesConfig {
    pub show_hidden: bool,
    pub sort_by: SortKey,
    pub sort_descending: bool,
    pub dirs_first: bool,
    pub preview_max_bytes: usize,
    pub preview_max_lines: usize,
    pub mount_root: PathBuf,
    pub trash_dir: Option<PathBuf>,
    pub kitty_graphics: bool,
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self {
            show_hidden: false,
            sort_by: SortKey::Name,
            sort_descending: false,
            dirs_first: true,
            preview_max_bytes: 65_536,
            preview_max_lines: 200,
            mount_root: PathBuf::from("/run/media"),
            trash_dir: None,
            kitty_graphics: true,
        }
    }
}

impl FilesConfig {
    pub fn load_from_str(raw: &str) -> Result<Self, FilesError> {
        let cfg: Self = toml::from_str(raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, FilesError> {
        let raw = std::fs::read_to_string(path)?;
        Self::load_from_str(&raw)
    }

    pub fn validate(&self) -> Result<(), FilesError> {
        if self.preview_max_bytes == 0 {
            return Err(FilesError::Validation(
                "preview_max_bytes must be greater than 0".to_string(),
            ));
        }
        if self.preview_max_lines == 0 {
            return Err(FilesError::Validation(
                "preview_max_lines must be greater than 0".to_string(),
            ));
        }
        if self.mount_root.as_os_str().is_empty() {
            return Err(FilesError::Validation(
                "mount_root must not be empty".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_config_defaults_and_validation() {
        let cfg = FilesConfig::default();
        assert!(!cfg.show_hidden);
        assert_eq!(cfg.sort_by, SortKey::Name);
        assert!(!cfg.sort_descending);
        assert!(cfg.dirs_first);
        assert_eq!(cfg.preview_max_bytes, 65_536);
        assert_eq!(cfg.preview_max_lines, 200);
        assert_eq!(cfg.mount_root, PathBuf::from("/run/media"));
        assert_eq!(cfg.trash_dir, None);
        assert!(cfg.kitty_graphics);
        assert!(cfg.validate().is_ok());

        assert!(FilesConfig::load_from_str("preview_max_bytes = 0\n").is_err());
        assert!(FilesConfig::load_from_str("preview_max_lines = 0\n").is_err());
        assert!(FilesConfig::load_from_str("mount_root = \"\"\n").is_err());

        let parsed = FilesConfig::load_from_str(
            "show_hidden = true\nsort_by = \"modified\"\nsort_descending = true\n",
        )
        .expect("valid TOML should parse");
        assert!(parsed.show_hidden);
        assert_eq!(parsed.sort_by, SortKey::Modified);
        assert!(parsed.sort_descending);
    }
}
