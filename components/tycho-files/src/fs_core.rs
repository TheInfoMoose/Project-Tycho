use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};

use crate::{FilesError, SortKey};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<PathBuf>,
    pub size: u64,
    pub modified_epoch_secs: i64,
    pub is_hidden: bool,
    pub extension: Option<String>,
    pub permissions_mode: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirListing {
    pub dir: PathBuf,
    pub entries: Vec<FileEntry>,
    pub total_count: usize,
    pub filtered_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterQuery {
    pub text: String,
    pub show_hidden: bool,
    pub sort_by: SortKey,
    pub sort_descending: bool,
    pub dirs_first: bool,
}

impl Default for FilterQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            show_hidden: false,
            sort_by: SortKey::Name,
            sort_descending: false,
            dirs_first: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MillerSnapshot {
    pub parent: Option<DirListing>,
    pub current: DirListing,
    pub preview_dir: Option<DirListing>,
    #[serde(default)]
    pub preview_error: Option<(PathBuf, String)>,
}

fn system_time_to_epoch_secs(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(dur) => i64::try_from(dur.as_secs()).unwrap_or(i64::MAX),
        Err(err) => {
            let secs = err.duration().as_secs();
            i64::try_from(secs).map(|s| -s).unwrap_or(i64::MIN)
        }
    }
}

#[cfg(unix)]
fn permissions_mode(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode()
}

#[cfg(not(unix))]
fn permissions_mode(_meta: &std::fs::Metadata) -> u32 {
    0
}

fn compare_entries(a: &FileEntry, b: &FileEntry, query: &FilterQuery) -> Ordering {
    if query.dirs_first {
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        if dir_ord != Ordering::Equal {
            return dir_ord;
        }
    }

    let primary = match query.sort_by {
        SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        SortKey::Size => a.size.cmp(&b.size),
        SortKey::Modified => a.modified_epoch_secs.cmp(&b.modified_epoch_secs),
        SortKey::Extension => {
            let ext_a = a.extension.as_deref().unwrap_or("").to_lowercase();
            let ext_b = b.extension.as_deref().unwrap_or("").to_lowercase();
            ext_a.cmp(&ext_b)
        }
    };

    let primary = if query.sort_descending {
        primary.reverse()
    } else {
        primary
    };

    if primary != Ordering::Equal {
        return primary;
    }

    a.name
        .to_lowercase()
        .cmp(&b.name.to_lowercase())
        .then_with(|| a.name.cmp(&b.name))
}

pub async fn index_directory(dir: &Path, query: &FilterQuery) -> Result<DirListing, FilesError> {
    let mut read_dir = tokio::fs::read_dir(dir).await?;
    let needle_lower = query.text.to_lowercase();
    let mut entries = Vec::new();
    let mut total_count = 0usize;

    while let Some(dir_entry) = read_dir.next_entry().await? {
        total_count += 1;
        let name = dir_entry.file_name().to_string_lossy().into_owned();
        let is_hidden = name.starts_with('.');

        if !query.show_hidden && is_hidden {
            continue;
        }

        if !needle_lower.is_empty() && !name.to_lowercase().contains(&needle_lower) {
            continue;
        }

        let path = dir_entry.path();
        let sym_meta = match tokio::fs::symlink_metadata(&path).await {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(FilesError::Io(err)),
        };

        let is_symlink = sym_meta.file_type().is_symlink();
        let (is_dir, symlink_target) = if is_symlink {
            let target = tokio::fs::read_link(&path).await.ok();
            let target_is_dir = tokio::fs::metadata(&path)
                .await
                .map(|m| m.is_dir())
                .unwrap_or(false);
            (target_is_dir, target)
        } else {
            (sym_meta.is_dir(), None)
        };

        let size = sym_meta.len();
        let modified_epoch_secs = sym_meta
            .modified()
            .map(system_time_to_epoch_secs)
            .unwrap_or(0);
        let extension = if is_dir {
            None
        } else {
            Path::new(&name)
                .extension()
                .map(|ext| ext.to_string_lossy().into_owned())
        };
        let permissions_mode = permissions_mode(&sym_meta);

        entries.push(FileEntry {
            name,
            path,
            is_dir,
            is_symlink,
            symlink_target,
            size,
            modified_epoch_secs,
            is_hidden,
            extension,
            permissions_mode,
        });
    }

    entries.sort_by(|a, b| compare_entries(a, b, query));
    let filtered_count = entries.len();

    Ok(DirListing {
        dir: dir.to_path_buf(),
        entries,
        total_count,
        filtered_count,
    })
}

pub fn resolve_start_dir(path: &Path) -> Result<PathBuf, FilesError> {
    let base = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };

    let mut normalized = PathBuf::new();
    for comp in base.components() {
        match comp {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }

    if normalized.as_os_str().is_empty() {
        normalized.push(Path::new("/"));
    }

    Ok(normalized)
}

pub async fn index_miller_columns(
    current_dir: &Path,
    selected_path: Option<&Path>,
    query: &FilterQuery,
) -> Result<MillerSnapshot, FilesError> {
    let resolved_current = resolve_start_dir(current_dir)?;

    let context_query = FilterQuery {
        text: String::new(),
        show_hidden: query.show_hidden,
        sort_by: query.sort_by,
        sort_descending: query.sort_descending,
        dirs_first: query.dirs_first,
    };

    let parent_dir = resolved_current
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf);

    let parent_fut = async {
        match parent_dir {
            Some(ref p) => index_directory(p, &context_query).await.ok(),
            None => None,
        }
    };

    let current_fut = index_directory(&resolved_current, query);

    let preview_fut = async {
        let Some(sel) = selected_path else {
            return (None, None);
        };
        match tokio::fs::metadata(sel).await {
            Err(err) => (
                None,
                Some((sel.to_path_buf(), format!("cannot read directory: {err}"))),
            ),
            Ok(meta) if !meta.is_dir() => (None, None),
            Ok(_) => match index_directory(sel, &context_query).await {
                Ok(listing) => (Some(listing), None),
                Err(err) => (
                    None,
                    Some((sel.to_path_buf(), format!("cannot read directory: {err}"))),
                ),
            },
        }
    };

    let (parent, current_res, (preview_dir, preview_error)) =
        tokio::join!(parent_fut, current_fut, preview_fut);
    let current = current_res?;

    Ok(MillerSnapshot {
        parent,
        current,
        preview_dir,
        preview_error,
    })
}

#[derive(Debug, Clone)]
struct IndexRequest {
    generation: u64,
    current_dir: PathBuf,
    selected_path: Option<PathBuf>,
    query: FilterQuery,
}

pub struct IndexWorker {
    next_generation: Arc<AtomicU64>,
    req_tx: watch::Sender<Option<IndexRequest>>,
    res_rx: mpsc::UnboundedReceiver<(u64, Result<MillerSnapshot, FilesError>)>,
}

impl IndexWorker {
    pub fn spawn() -> Self {
        let next_generation = Arc::new(AtomicU64::new(0));
        let (req_tx, mut req_rx) = watch::channel::<Option<IndexRequest>>(None);
        let (res_tx, res_rx) = mpsc::unbounded_channel();
        let latest_gen = Arc::clone(&next_generation);

        tokio::spawn(async move {
            while req_rx.changed().await.is_ok() {
                loop {
                    let req = match req_rx.borrow_and_update().clone() {
                        Some(req) => req,
                        None => break,
                    };

                    tokio::select! {
                        biased;
                        changed = req_rx.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            continue;
                        }
                        result = index_miller_columns(
                            &req.current_dir,
                            req.selected_path.as_deref(),
                            &req.query,
                        ) => {
                            if req.generation == latest_gen.load(AtomicOrdering::SeqCst)
                                && res_tx.send((req.generation, result)).is_err()
                            {
                                return;
                            }
                            break;
                        }
                    }
                }
            }
        });

        Self {
            next_generation,
            req_tx,
            res_rx,
        }
    }

    pub fn request(
        &self,
        current_dir: PathBuf,
        selected_path: Option<PathBuf>,
        query: FilterQuery,
    ) -> u64 {
        let generation = self.next_generation.fetch_add(1, AtomicOrdering::SeqCst) + 1;
        let _ = self.req_tx.send(Some(IndexRequest {
            generation,
            current_dir,
            selected_path,
            query,
        }));
        generation
    }

    pub fn try_recv(&mut self) -> Option<(u64, Result<MillerSnapshot, FilesError>)> {
        self.res_rx.try_recv().ok()
    }

    pub async fn recv(&mut self) -> Option<(u64, Result<MillerSnapshot, FilesError>)> {
        self.res_rx.recv().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn tycho_files_async_indexing_miller_and_worker_supersede() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let current = root.join("workspace");
        let preview_sub = current.join("alpha_dir");
        let second_sub = current.join("zeta_dir");
        tokio::fs::create_dir_all(&preview_sub)
            .await
            .expect("create alpha_dir");
        tokio::fs::create_dir_all(&second_sub)
            .await
            .expect("create zeta_dir");
        tokio::fs::write(root.join("sibling.txt"), b"parent-entry")
            .await
            .expect("write sibling");
        tokio::fs::write(preview_sub.join("inside.rs"), b"fn main() {}")
            .await
            .expect("write inside.rs");

        tokio::fs::write(current.join(".hidden"), b"secret")
            .await
            .expect("write hidden");
        tokio::fs::write(current.join("small.txt"), b"12")
            .await
            .expect("write small.txt");
        tokio::time::sleep(Duration::from_millis(20)).await;
        tokio::fs::write(current.join("Large.MD"), b"0123456789abcdef")
            .await
            .expect("write Large.MD");
        tokio::fs::write(current.join("mid.rs"), b"123456")
            .await
            .expect("write mid.rs");

        #[cfg(unix)]
        tokio::fs::symlink(
            current.join("does_not_exist_target"),
            current.join("broken_link"),
        )
        .await
        .expect("create broken symlink");

        // Default query hides dotfiles and places directories first.
        let default_query = FilterQuery::default();
        let listing = index_directory(&current, &default_query)
            .await
            .expect("index_directory default");
        assert!(listing.entries.iter().all(|e| !e.is_hidden));
        assert_eq!(listing.entries[0].name, "alpha_dir");
        assert_eq!(listing.entries[1].name, "zeta_dir");
        assert!(listing.entries[0].is_dir);
        #[cfg(unix)]
        {
            let broken = listing
                .entries
                .iter()
                .find(|e| e.name == "broken_link")
                .expect("broken symlink should be listed without error");
            assert!(broken.is_symlink);
            assert!(!broken.is_dir);
            assert!(broken.symlink_target.is_some());
        }

        // show_hidden = true exposes dotfiles.
        let hidden_query = FilterQuery {
            show_hidden: true,
            ..FilterQuery::default()
        };
        let with_hidden = index_directory(&current, &hidden_query)
            .await
            .expect("index_directory with hidden");
        assert!(with_hidden.entries.iter().any(|e| e.name == ".hidden"));
        assert_eq!(with_hidden.total_count, with_hidden.filtered_count);

        // Case-insensitive substring filter.
        let filtered_query = FilterQuery {
            text: "large".to_string(),
            ..FilterQuery::default()
        };
        let filtered = index_directory(&current, &filtered_query)
            .await
            .expect("index_directory filtered");
        assert_eq!(filtered.filtered_count, 1);
        assert_eq!(filtered.entries[0].name, "Large.MD");
        assert!(filtered.total_count > filtered.filtered_count);

        // SortKey::Size descending still keeps dirs_first.
        let size_desc_query = FilterQuery {
            sort_by: SortKey::Size,
            sort_descending: true,
            dirs_first: true,
            ..FilterQuery::default()
        };
        let by_size = index_directory(&current, &size_desc_query)
            .await
            .expect("sort by size");
        assert!(by_size.entries[0].is_dir);
        assert!(by_size.entries[1].is_dir);
        let file_names: Vec<&str> = by_size
            .entries
            .iter()
            .filter(|e| !e.is_dir && !e.is_symlink)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(file_names, vec!["Large.MD", "mid.rs", "small.txt"]);

        // SortKey::Extension ascending.
        let ext_query = FilterQuery {
            sort_by: SortKey::Extension,
            sort_descending: false,
            dirs_first: true,
            ..FilterQuery::default()
        };
        let by_ext = index_directory(&current, &ext_query)
            .await
            .expect("sort by extension");
        let ext_files: Vec<&str> = by_ext
            .entries
            .iter()
            .filter(|e| !e.is_dir && !e.is_symlink)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(ext_files, vec!["Large.MD", "mid.rs", "small.txt"]);

        // SortKey::Modified ascending / descending exercises modified_epoch_secs ordering.
        let mod_query = FilterQuery {
            sort_by: SortKey::Modified,
            sort_descending: false,
            dirs_first: true,
            ..FilterQuery::default()
        };
        let by_mod = index_directory(&current, &mod_query)
            .await
            .expect("sort by modified");
        assert!(by_mod.entries[0].is_dir);

        // Miller columns: parent and preview ignore query.text filter.
        let miller = index_miller_columns(&current, Some(&preview_sub), &filtered_query)
            .await
            .expect("index_miller_columns");
        let parent = miller.parent.expect("parent listing should exist");
        assert!(parent.entries.iter().any(|e| e.name == "sibling.txt"));
        assert_eq!(miller.current.filtered_count, 1);
        let preview = miller.preview_dir.expect("preview_dir should exist");
        assert_eq!(preview.entries.len(), 1);
        assert_eq!(preview.entries[0].name, "inside.rs");

        // IndexWorker supersedes older pending requests and delivers the latest generation cleanly.
        let mut worker = IndexWorker::spawn();
        let gen1 = worker.request(root.to_path_buf(), None, FilterQuery::default());
        let gen2 = worker.request(
            current.clone(),
            Some(preview_sub.clone()),
            FilterQuery {
                text: "mid".to_string(),
                ..FilterQuery::default()
            },
        );
        assert!(gen2 > gen1);

        let mut latest_received = None;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            if let Ok(Some((gen, res))) =
                tokio::time::timeout(Duration::from_millis(250), worker.recv()).await
            {
                latest_received = Some((gen, res.expect("worker snapshot ok")));
                if gen == gen2 {
                    break;
                }
            }
        }
        let (final_gen, snapshot) = latest_received.expect("should receive latest snapshot");
        assert_eq!(final_gen, gen2);
        assert_eq!(snapshot.current.dir, current);
        assert_eq!(snapshot.current.filtered_count, 1);
        assert_eq!(snapshot.current.entries[0].name, "mid.rs");
        assert!(snapshot.preview_dir.is_some());
    }

    #[tokio::test]
    async fn tycho_files_resolve_start_dir_and_miller_relative_path() {
        let cwd = std::env::current_dir().expect("current_dir");

        let resolved_dot = resolve_start_dir(Path::new(".")).expect("resolve '.'");
        assert!(resolved_dot.is_absolute());
        assert_eq!(resolved_dot, cwd);

        let resolved_rel = resolve_start_dir(Path::new("a/../b")).expect("resolve 'a/../b'");
        assert!(resolved_rel.is_absolute());
        assert_eq!(resolved_rel, cwd.join("b"));

        let resolved_abs = resolve_start_dir(Path::new("/tmp/a/../b")).expect("resolve abs");
        assert_eq!(resolved_abs, PathBuf::from("/tmp/b"));

        let resolved_root = resolve_start_dir(Path::new("/../..")).expect("resolve root");
        assert_eq!(resolved_root, PathBuf::from("/"));

        let snapshot = index_miller_columns(Path::new("."), None, &FilterQuery::default())
            .await
            .expect("index_miller_columns('.')");
        assert!(snapshot.current.dir.is_absolute());
        assert_eq!(snapshot.current.dir, cwd);
        if cwd != Path::new("/") {
            assert!(snapshot.parent.is_some());
        }
    }
}
