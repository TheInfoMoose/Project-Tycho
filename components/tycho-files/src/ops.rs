use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Local;
use flate2::read::GzDecoder;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use tar::Archive;

use crate::FilesError;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

const TRASH_PATH_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyConflictPolicy {
    Error,
    Overwrite,
    AutoRename,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedItem {
    pub original_path: PathBuf,
    pub trash_file_path: PathBuf,
    pub trash_info_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenamePlanEntry {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveSummary {
    pub format: String,
    pub entries: Vec<ArchiveEntry>,
    pub total_entries: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountEntry {
    pub device: String,
    pub mount_point: PathBuf,
    pub fs_type: String,
    pub label: String,
    pub removable: bool,
}

pub trait MountActionRunner {
    fn mount_device(&self, device: &str) -> Result<String, FilesError>;
    fn unmount_device(&self, device: &str) -> Result<String, FilesError>;
    fn eject_device(&self, device: &str) -> Result<String, FilesError>;
}

#[derive(Debug, Clone)]
pub struct SystemMountRunner {
    ctl_bin: PathBuf,
}

impl Default for SystemMountRunner {
    fn default() -> Self {
        Self {
            ctl_bin: PathBuf::from("tycho-removable-media-ctl"),
        }
    }
}

impl SystemMountRunner {
    pub fn new(ctl_bin: impl Into<PathBuf>) -> Self {
        Self {
            ctl_bin: ctl_bin.into(),
        }
    }

    pub fn validate_device_path(device: &str) -> Result<(), FilesError> {
        let Some(rest) = device.strip_prefix("/dev/") else {
            return Err(FilesError::Mount(format!(
                "invalid block device path (must start with /dev/): {device}"
            )));
        };
        if rest.is_empty() || device.contains("..") {
            return Err(FilesError::Mount(format!(
                "invalid block device path: {device}"
            )));
        }
        let valid_chars = rest.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'+' | b'/' | b'-')
        });
        if !valid_chars {
            return Err(FilesError::Mount(format!(
                "invalid characters in block device path: {device}"
            )));
        }
        Ok(())
    }

    fn run_action(&self, action: &str, device: &str) -> Result<String, FilesError> {
        Self::validate_device_path(device)?;
        let output = Command::new(&self.ctl_bin)
            .arg(action)
            .arg(device)
            .output()
            .map_err(|err| {
                FilesError::Mount(format!(
                    "failed to invoke {} {action} {device}: {err}",
                    self.ctl_bin.display()
                ))
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(FilesError::Mount(format!(
                "{} {action} {device} failed ({}): {stderr}",
                self.ctl_bin.display(),
                output.status
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

impl MountActionRunner for SystemMountRunner {
    fn mount_device(&self, device: &str) -> Result<String, FilesError> {
        self.run_action("mount", device)
    }

    fn unmount_device(&self, device: &str) -> Result<String, FilesError> {
        self.run_action("unmount", device)
    }

    fn eject_device(&self, device: &str) -> Result<String, FilesError> {
        self.run_action("eject", device)
    }
}

fn is_cross_device_error(err: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        err.raw_os_error() == Some(18)
    }
    #[cfg(not(unix))]
    {
        let _ = err;
        false
    }
}

async fn path_exists_no_follow(path: &Path) -> bool {
    tokio::fs::symlink_metadata(path).await.is_ok()
}

fn split_name_for_autorename(name: &str, is_dir: bool) -> (String, Option<String>) {
    if is_dir {
        return (name.to_string(), None);
    }
    let p = Path::new(name);
    match (p.file_stem(), p.extension()) {
        (Some(stem), Some(ext)) => (
            stem.to_string_lossy().into_owned(),
            Some(ext.to_string_lossy().into_owned()),
        ),
        _ => (name.to_string(), None),
    }
}

fn format_autorename_candidate(stem: &str, ext: Option<&str>, index: u64) -> String {
    match ext {
        Some(ext) => format!("{stem} ({index}).{ext}"),
        None => format!("{stem} ({index})"),
    }
}

async fn resolve_destination_path(
    dest_dir: &Path,
    file_name: &str,
    is_dir: bool,
    policy: CopyConflictPolicy,
) -> Result<(PathBuf, bool), FilesError> {
    let initial = dest_dir.join(file_name);
    if !path_exists_no_follow(&initial).await {
        return Ok((initial, false));
    }

    match policy {
        CopyConflictPolicy::Error => Err(FilesError::DestinationExists(initial)),
        CopyConflictPolicy::Overwrite => Ok((initial, true)),
        CopyConflictPolicy::AutoRename => {
            let (stem, ext) = split_name_for_autorename(file_name, is_dir);
            let mut idx = 1u64;
            loop {
                let candidate_name = format_autorename_candidate(&stem, ext.as_deref(), idx);
                let candidate = dest_dir.join(candidate_name);
                if !path_exists_no_follow(&candidate).await {
                    return Ok((candidate, false));
                }
                idx = idx.checked_add(1).ok_or_else(|| {
                    FilesError::Conflict(format!("exhausted auto-rename suffixes for {file_name}"))
                })?;
            }
        }
    }
}

async fn remove_entry_no_follow(path: &Path) -> Result<(), FilesError> {
    let meta = tokio::fs::symlink_metadata(path).await?;
    if meta.is_dir() {
        tokio::fs::remove_dir_all(path).await?;
    } else {
        tokio::fs::remove_file(path).await?;
    }
    Ok(())
}

async fn copy_single_entry(src: &Path, dst: &Path) -> Result<(), FilesError> {
    let root_meta = tokio::fs::symlink_metadata(src).await?;
    if root_meta.file_type().is_symlink() {
        let target = tokio::fs::read_link(src).await?;
        #[cfg(unix)]
        tokio::fs::symlink(&target, dst).await?;
        #[cfg(not(unix))]
        {
            let _ = target;
            return Err(FilesError::InvalidPath(
                "symlink copy unsupported on non-unix platforms".to_string(),
            ));
        }
        return Ok(());
    }

    if !root_meta.is_dir() {
        tokio::fs::copy(src, dst).await?;
        return Ok(());
    }

    let mut queue = VecDeque::new();
    queue.push_back((src.to_path_buf(), dst.to_path_buf()));

    while let Some((cur_src, cur_dst)) = queue.pop_front() {
        tokio::fs::create_dir(&cur_dst).await?;
        let mut rd = tokio::fs::read_dir(&cur_src).await?;
        while let Some(entry) = rd.next_entry().await? {
            let child_src = entry.path();
            let child_dst = cur_dst.join(entry.file_name());
            let child_meta = tokio::fs::symlink_metadata(&child_src).await?;
            if child_meta.file_type().is_symlink() {
                let link_target = tokio::fs::read_link(&child_src).await?;
                #[cfg(unix)]
                tokio::fs::symlink(&link_target, &child_dst).await?;
                #[cfg(not(unix))]
                {
                    let _ = link_target;
                    return Err(FilesError::InvalidPath(
                        "symlink copy unsupported on non-unix platforms".to_string(),
                    ));
                }
            } else if child_meta.is_dir() {
                queue.push_back((child_src, child_dst));
            } else {
                tokio::fs::copy(&child_src, &child_dst).await?;
            }
        }
    }

    Ok(())
}

async fn validate_dest_dir(dest_dir: &Path) -> Result<PathBuf, FilesError> {
    let meta = tokio::fs::metadata(dest_dir).await.map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            FilesError::InvalidPath(format!(
                "destination directory does not exist: {}",
                dest_dir.display()
            ))
        } else {
            FilesError::Io(err)
        }
    })?;
    if !meta.is_dir() {
        return Err(FilesError::InvalidPath(format!(
            "destination is not a directory: {}",
            dest_dir.display()
        )));
    }
    Ok(tokio::fs::canonicalize(dest_dir).await?)
}

async fn check_not_self_or_descendant(src: &Path, dest_canon: &Path) -> Result<(), FilesError> {
    let src_meta = tokio::fs::symlink_metadata(src).await?;
    if src_meta.is_dir() {
        let src_canon = tokio::fs::canonicalize(src).await?;
        if dest_canon == src_canon || dest_canon.starts_with(&src_canon) {
            return Err(FilesError::InvalidPath(format!(
                "cannot copy or move directory {} into itself or descendant {}",
                src.display(),
                dest_canon.display()
            )));
        }
    }
    Ok(())
}

async fn resolve_canonical_for_containment(path: &Path) -> Result<PathBuf, FilesError> {
    if let Ok(canon) = tokio::fs::canonicalize(path).await {
        return Ok(canon);
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| FilesError::InvalidPath(format!("missing file name: {}", path.display())))?;
    let parent_canon = tokio::fs::canonicalize(parent).await?;
    Ok(parent_canon.join(file_name))
}

async fn move_single_path(src: &Path, dst: &Path) -> Result<(), FilesError> {
    match tokio::fs::rename(src, dst).await {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device_error(&err) => {
            if let Err(copy_err) = copy_single_entry(src, dst).await {
                let _ = remove_entry_no_follow(dst).await;
                return Err(copy_err);
            }
            remove_entry_no_follow(src).await
        }
        Err(err) => Err(FilesError::Io(err)),
    }
}

pub async fn copy_entries(
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: CopyConflictPolicy,
) -> Result<Vec<PathBuf>, FilesError> {
    let dest_canon = validate_dest_dir(dest_dir).await?;
    let mut created = Vec::with_capacity(sources.len());

    for src in sources {
        let file_name = src
            .file_name()
            .ok_or_else(|| FilesError::InvalidPath(format!("invalid source: {}", src.display())))?
            .to_string_lossy()
            .into_owned();
        let src_meta = tokio::fs::symlink_metadata(src).await?;
        check_not_self_or_descendant(src, &dest_canon).await?;

        let (target, needs_overwrite) =
            resolve_destination_path(dest_dir, &file_name, src_meta.is_dir(), policy).await?;
        if needs_overwrite {
            let src_resolved = resolve_canonical_for_containment(src).await?;
            let dst_resolved = resolve_canonical_for_containment(&target).await?;
            if src_resolved == dst_resolved {
                return Err(FilesError::Conflict(format!(
                    "source and destination are identical: {}",
                    src.display()
                )));
            }
            remove_entry_no_follow(&target).await?;
        }

        copy_single_entry(src, &target).await?;
        created.push(target);
    }

    Ok(created)
}

pub async fn move_entries(
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: CopyConflictPolicy,
) -> Result<Vec<PathBuf>, FilesError> {
    let dest_canon = validate_dest_dir(dest_dir).await?;
    let mut moved = Vec::with_capacity(sources.len());

    for src in sources {
        let file_name = src
            .file_name()
            .ok_or_else(|| FilesError::InvalidPath(format!("invalid source: {}", src.display())))?
            .to_string_lossy()
            .into_owned();
        let src_meta = tokio::fs::symlink_metadata(src).await?;
        check_not_self_or_descendant(src, &dest_canon).await?;

        let (target, needs_overwrite) =
            resolve_destination_path(dest_dir, &file_name, src_meta.is_dir(), policy).await?;
        if needs_overwrite {
            let src_resolved = resolve_canonical_for_containment(src).await?;
            let dst_resolved = resolve_canonical_for_containment(&target).await?;
            if src_resolved == dst_resolved {
                moved.push(target);
                continue;
            }
            remove_entry_no_follow(&target).await?;
        }

        move_single_path(src, &target).await?;
        moved.push(target);
    }

    Ok(moved)
}

fn is_root_path(path: &Path) -> bool {
    let mut components = path.components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::RootDir), None)
    )
}

pub async fn delete_entries_permanent(paths: &[PathBuf]) -> Result<usize, FilesError> {
    for path in paths {
        if path.as_os_str().is_empty() || is_root_path(path) {
            return Err(FilesError::InvalidPath(format!(
                "refusing to permanently delete path: {}",
                path.display()
            )));
        }
        if let Ok(canon) = tokio::fs::canonicalize(path).await {
            if is_root_path(&canon) {
                return Err(FilesError::InvalidPath(format!(
                    "refusing to permanently delete root path: {}",
                    path.display()
                )));
            }
        }
    }

    let mut deleted = 0usize;
    for path in paths {
        remove_entry_no_follow(path).await?;
        deleted += 1;
    }
    Ok(deleted)
}

pub async fn trash_entries(
    paths: &[PathBuf],
    trash_root: &Path,
) -> Result<Vec<TrashedItem>, FilesError> {
    let files_dir = trash_root.join("files");
    let info_dir = trash_root.join("info");
    tokio::fs::create_dir_all(&files_dir).await?;
    tokio::fs::create_dir_all(&info_dir).await?;
    let trash_canon = tokio::fs::canonicalize(trash_root).await?;

    let mut trashed = Vec::with_capacity(paths.len());

    for path in paths {
        if path.as_os_str().is_empty() || is_root_path(path) {
            return Err(FilesError::InvalidPath(format!(
                "refusing to trash path: {}",
                path.display()
            )));
        }
        let resolved = resolve_canonical_for_containment(path).await?;
        if is_root_path(&resolved) || resolved == trash_canon || resolved.starts_with(&trash_canon)
        {
            return Err(FilesError::InvalidPath(format!(
                "refusing to trash root or path inside trash root: {}",
                path.display()
            )));
        }

        let sym_meta = tokio::fs::symlink_metadata(path).await?;
        let file_name = path
            .file_name()
            .ok_or_else(|| {
                FilesError::InvalidPath(format!("missing file name: {}", path.display()))
            })?
            .to_string_lossy()
            .into_owned();

        let original_path = if path.is_absolute() {
            path.clone()
        } else {
            std::env::current_dir()?.join(path)
        };

        let (stem, ext) = split_name_for_autorename(&file_name, sym_meta.is_dir());
        let mut candidate_name = file_name.clone();
        let mut idx = 1u64;
        let (trash_file_path, trash_info_path) = loop {
            let file_candidate = files_dir.join(&candidate_name);
            let info_candidate = info_dir.join(format!("{candidate_name}.trashinfo"));
            if !path_exists_no_follow(&file_candidate).await
                && !path_exists_no_follow(&info_candidate).await
            {
                break (file_candidate, info_candidate);
            }
            candidate_name = format_autorename_candidate(&stem, ext.as_deref(), idx);
            idx = idx.checked_add(1).ok_or_else(|| {
                FilesError::Conflict(format!(
                    "exhausted trash collision suffixes for {file_name}"
                ))
            })?;
        };

        let encoded_path =
            utf8_percent_encode(&original_path.to_string_lossy(), TRASH_PATH_ENCODE_SET)
                .to_string();
        let deletion_date = Local::now().format("%Y-%m-%dT%H:%M:%S");
        let trashinfo_body =
            format!("[Trash Info]\nPath={encoded_path}\nDeletionDate={deletion_date}\n");

        let tmp_seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_info_path = info_dir.join(format!(
            ".tycho-trashinfo-{}-{tmp_seq}.tmp",
            std::process::id()
        ));
        tokio::fs::write(&tmp_info_path, trashinfo_body.as_bytes()).await?;
        if let Err(err) = tokio::fs::rename(&tmp_info_path, &trash_info_path).await {
            let _ = tokio::fs::remove_file(&tmp_info_path).await;
            return Err(FilesError::Io(err));
        }

        if let Err(err) = move_single_path(path, &trash_file_path).await {
            let _ = tokio::fs::remove_file(&trash_info_path).await;
            return Err(err);
        }

        trashed.push(TrashedItem {
            original_path,
            trash_file_path,
            trash_info_path,
        });
    }

    Ok(trashed)
}

pub async fn restore_trashed_item(item: &TrashedItem) -> Result<PathBuf, FilesError> {
    if path_exists_no_follow(&item.original_path).await {
        return Err(FilesError::DestinationExists(item.original_path.clone()));
    }
    if let Some(parent) = item.original_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    move_single_path(&item.trash_file_path, &item.original_path).await?;
    if path_exists_no_follow(&item.trash_info_path).await {
        tokio::fs::remove_file(&item.trash_info_path).await?;
    }
    Ok(item.original_path.clone())
}

fn validate_rename_filename(new_name: &str) -> Result<(), FilesError> {
    if new_name.is_empty()
        || new_name == "."
        || new_name == ".."
        || new_name.contains('/')
        || new_name.contains('\\')
        || new_name.contains('\0')
    {
        return Err(FilesError::InvalidPath(format!(
            "invalid bulk rename target name: {new_name:?}"
        )));
    }
    Ok(())
}

pub fn plan_bulk_rename(
    sources: &[PathBuf],
    new_names: &[String],
) -> Result<Vec<RenamePlanEntry>, FilesError> {
    if sources.len() != new_names.len() {
        return Err(FilesError::BulkRenameMismatch {
            expected: sources.len(),
            actual: new_names.len(),
        });
    }

    let mut seen_targets = HashSet::with_capacity(sources.len());
    let mut plan = Vec::new();

    for (src, new_name) in sources.iter().zip(new_names.iter()) {
        validate_rename_filename(new_name)?;
        if src.file_name().is_none() {
            return Err(FilesError::InvalidPath(format!(
                "source path has no file name: {}",
                src.display()
            )));
        }
        let parent = src.parent().unwrap_or_else(|| Path::new(""));
        let to = parent.join(new_name);
        if !seen_targets.insert(to.clone()) {
            return Err(FilesError::Conflict(format!(
                "duplicate bulk rename target: {}",
                to.display()
            )));
        }
        if src != &to {
            plan.push(RenamePlanEntry {
                from: src.clone(),
                to,
            });
        }
    }

    Ok(plan)
}

pub async fn execute_bulk_rename(plan: &[RenamePlanEntry]) -> Result<Vec<PathBuf>, FilesError> {
    let mut source_set = HashSet::with_capacity(plan.len());
    let mut target_set = HashSet::with_capacity(plan.len());

    for entry in plan {
        source_set.insert(entry.from.as_path());
        if !target_set.insert(entry.to.as_path()) {
            return Err(FilesError::Conflict(format!(
                "duplicate destination in bulk rename plan: {}",
                entry.to.display()
            )));
        }
    }

    for entry in plan {
        tokio::fs::symlink_metadata(&entry.from).await?;
        if !source_set.contains(entry.to.as_path()) && path_exists_no_follow(&entry.to).await {
            return Err(FilesError::DestinationExists(entry.to.clone()));
        }
    }

    let pid = std::process::id();
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(plan.len());

    // Phase 1: stage all sources to unique temp paths in their parent directories.
    for (idx, entry) in plan.iter().enumerate() {
        let parent = entry.from.parent().unwrap_or_else(|| Path::new(""));
        let temp_path = loop {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".tycho-rename-{pid}-{idx}-{seq}.tmp"));
            if !path_exists_no_follow(&candidate).await {
                break candidate;
            }
        };

        if let Err(err) = tokio::fs::rename(&entry.from, &temp_path).await {
            for (orig_from, tmp, _) in staged.iter().rev() {
                let _ = tokio::fs::rename(tmp, orig_from).await;
            }
            return Err(FilesError::Io(err));
        }
        staged.push((entry.from.clone(), temp_path, entry.to.clone()));
    }

    // Phase 2: move each staged temp path to its final destination.
    let mut completed: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(staged.len());
    for idx in 0..staged.len() {
        let (orig_from, tmp, dest_to) = &staged[idx];
        if let Err(err) = tokio::fs::rename(tmp, dest_to).await {
            for (_, comp_tmp, comp_to) in completed.iter().rev() {
                let _ = tokio::fs::rename(comp_to, comp_tmp).await;
            }
            for (st_from, st_tmp, _) in staged.iter().rev() {
                let _ = tokio::fs::rename(st_tmp, st_from).await;
            }
            return Err(FilesError::Io(err));
        }
        completed.push((orig_from.clone(), tmp.clone(), dest_to.clone()));
    }

    Ok(plan.iter().map(|e| e.to.clone()).collect())
}

fn inspect_tar_reader<R: Read>(
    reader: R,
    format: &str,
    max_entries: usize,
) -> Result<ArchiveSummary, FilesError> {
    let mut archive = Archive::new(reader);
    let mut entries = Vec::new();
    let mut total_entries = 0usize;
    let mut truncated = false;

    let iter = archive
        .entries()
        .map_err(|err| FilesError::Archive(format!("failed to read {format} entries: {err}")))?;

    for entry_res in iter {
        let entry = entry_res
            .map_err(|err| FilesError::Archive(format!("invalid {format} entry: {err}")))?;
        total_entries += 1;
        if entries.len() < max_entries {
            let path = entry
                .path()
                .map_err(|err| FilesError::Archive(format!("invalid {format} entry path: {err}")))?
                .to_string_lossy()
                .into_owned();
            let size = entry.header().size().map_err(|err| {
                FilesError::Archive(format!("invalid {format} entry size: {err}"))
            })?;
            let is_dir = entry.header().entry_type().is_dir();
            entries.push(ArchiveEntry { path, size, is_dir });
        } else {
            truncated = true;
            break;
        }
    }

    Ok(ArchiveSummary {
        format: format.to_string(),
        entries,
        total_entries,
        truncated,
    })
}

fn inspect_zip_file(path: &Path, max_entries: usize) -> Result<ArchiveSummary, FilesError> {
    const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    const CD_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    const EOCD_MIN_LEN: usize = 22;
    const CD_FIXED_LEN: usize = 46;
    const MAX_COMMENT_LEN: usize = 65_535;

    let mut file = File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < EOCD_MIN_LEN as u64 {
        return Err(FilesError::Archive(
            "zip archive too small for End-Of-Central-Directory record".to_string(),
        ));
    }

    let search_len = usize::try_from(file_len.min((EOCD_MIN_LEN + MAX_COMMENT_LEN) as u64))
        .unwrap_or(EOCD_MIN_LEN + MAX_COMMENT_LEN);
    let search_start = file_len - search_len as u64;
    file.seek(SeekFrom::Start(search_start))?;
    let mut tail = vec![0u8; search_len];
    file.read_exact(&mut tail)?;

    let mut eocd_pos_in_tail = None;
    for pos in (0..=tail.len() - EOCD_MIN_LEN).rev() {
        if tail[pos..pos + 4] == EOCD_SIG {
            let comment_len = u16::from_le_bytes([tail[pos + 20], tail[pos + 21]]) as usize;
            if pos + EOCD_MIN_LEN + comment_len == tail.len() {
                eocd_pos_in_tail = Some(pos);
                break;
            }
        }
    }

    let eocd_rel = eocd_pos_in_tail.ok_or_else(|| {
        FilesError::Archive("zip End-Of-Central-Directory signature not found".to_string())
    })?;
    let eocd_abs = search_start + eocd_rel as u64;
    let eocd = &tail[eocd_rel..eocd_rel + EOCD_MIN_LEN];

    let total_cd_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_size = u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]) as u64;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as u64;

    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| FilesError::Archive("zip central directory bounds overflow".to_string()))?;
    if cd_end > eocd_abs || cd_end > file_len {
        return Err(FilesError::Archive(
            "zip central directory exceeds archive bounds".to_string(),
        ));
    }

    let cd_len = usize::try_from(cd_size)
        .map_err(|_| FilesError::Archive("zip central directory size overflow".to_string()))?;
    file.seek(SeekFrom::Start(cd_offset))?;
    let mut cd_buf = vec![0u8; cd_len];
    file.read_exact(&mut cd_buf)?;

    let mut entries = Vec::new();
    let mut total_entries = 0usize;
    let mut truncated = false;
    let mut cursor = 0usize;

    for _ in 0..total_cd_entries {
        if cursor + CD_FIXED_LEN > cd_buf.len() {
            return Err(FilesError::Archive(
                "truncated zip central directory header".to_string(),
            ));
        }
        if cd_buf[cursor..cursor + 4] != CD_SIG {
            return Err(FilesError::Archive(
                "invalid zip central directory header signature".to_string(),
            ));
        }

        let uncompressed_size = u32::from_le_bytes([
            cd_buf[cursor + 24],
            cd_buf[cursor + 25],
            cd_buf[cursor + 26],
            cd_buf[cursor + 27],
        ]) as u64;
        let name_len = u16::from_le_bytes([cd_buf[cursor + 28], cd_buf[cursor + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd_buf[cursor + 30], cd_buf[cursor + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd_buf[cursor + 32], cd_buf[cursor + 33]]) as usize;

        let name_start = cursor + CD_FIXED_LEN;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| FilesError::Archive("zip entry name bounds overflow".to_string()))?;
        let next_cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| FilesError::Archive("zip entry header bounds overflow".to_string()))?;

        if next_cursor > cd_buf.len() {
            return Err(FilesError::Archive(
                "zip central directory entry exceeds central directory bounds".to_string(),
            ));
        }

        total_entries += 1;
        if entries.len() < max_entries {
            let entry_path = String::from_utf8_lossy(&cd_buf[name_start..name_end]).into_owned();
            let is_dir = entry_path.ends_with('/');
            entries.push(ArchiveEntry {
                path: entry_path,
                size: uncompressed_size,
                is_dir,
            });
        } else {
            truncated = true;
        }
        cursor = next_cursor;
    }

    Ok(ArchiveSummary {
        format: "zip".to_string(),
        entries,
        total_entries,
        truncated,
    })
}

pub fn inspect_archive(path: &Path, max_entries: usize) -> Result<ArchiveSummary, FilesError> {
    let lower_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    if lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz") {
        let file = File::open(path)?;
        let decoder = GzDecoder::new(file);
        inspect_tar_reader(decoder, "tar.gz", max_entries)
    } else if lower_name.ends_with(".tar") {
        let file = File::open(path)?;
        inspect_tar_reader(file, "tar", max_entries)
    } else if lower_name.ends_with(".zip") {
        inspect_zip_file(path, max_entries)
    } else {
        Err(FilesError::Archive(format!(
            "unsupported archive format: {}",
            path.display()
        )))
    }
}

fn unescape_proc_mount_field(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let d0 = bytes[i + 1];
            let d1 = bytes[i + 2];
            let d2 = bytes[i + 3];
            if (b'0'..=b'7').contains(&d0)
                && (b'0'..=b'7').contains(&d1)
                && (b'0'..=b'7').contains(&d2)
            {
                let val = ((d0 - b'0') << 6) | ((d1 - b'0') << 3) | (d2 - b'0');
                out.push(val);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_proc_mounts(content: &str, mount_root: &Path) -> Vec<MountEntry> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(dev_raw), Some(mp_raw), Some(fs_raw)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let device = unescape_proc_mount_field(dev_raw);
        let mount_point = PathBuf::from(unescape_proc_mount_field(mp_raw));
        let fs_type = unescape_proc_mount_field(fs_raw);
        let removable = mount_point.starts_with(mount_root) && mount_point != mount_root;
        let label = mount_point
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "/".to_string());

        entries.push(MountEntry {
            device,
            mount_point,
            fs_type,
            label,
            removable,
        });
    }

    entries.sort_by(|a, b| {
        a.mount_point
            .cmp(&b.mount_point)
            .then_with(|| a.device.cmp(&b.device))
    });
    entries
}

pub fn is_virtual_filesystem(fs_type: &str) -> bool {
    matches!(
        fs_type.to_ascii_lowercase().as_str(),
        "proc"
            | "sysfs"
            | "tmpfs"
            | "devtmpfs"
            | "devpts"
            | "cgroup"
            | "cgroup2"
            | "pstore"
            | "securityfs"
            | "debugfs"
            | "tracefs"
            | "configfs"
            | "fusectl"
            | "mqueue"
            | "hugetlbfs"
            | "autofs"
            | "efivarfs"
            | "bpf"
            | "ramfs"
            | "rpc_pipefs"
            | "nsfs"
            | "overlay"
            | "squashfs"
            | "binfmt_misc"
            | "selinuxfs"
            | "fuse.portal"
            | "fuse.gvfsd-fuse"
            | "nfsd"
    )
}

pub fn prioritize_mounts_for_ui(mounts: Vec<MountEntry>) -> Vec<MountEntry> {
    let mut filtered: Vec<MountEntry> = mounts
        .into_iter()
        .filter(|mount| {
            mount.removable
                || mount.mount_point == Path::new("/")
                || !is_virtual_filesystem(&mount.fs_type)
        })
        .collect();

    filtered.sort_by(|a, b| {
        b.removable
            .cmp(&a.removable)
            .then_with(|| a.mount_point.cmp(&b.mount_point))
            .then_with(|| a.device.cmp(&b.device))
    });

    filtered
}

pub fn discover_mounts(
    proc_mounts_path: &Path,
    mount_root: &Path,
) -> Result<Vec<MountEntry>, FilesError> {
    let content = std::fs::read_to_string(proc_mounts_path)?;
    Ok(parse_proc_mounts(&content, mount_root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn write_synthetic_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut out = Vec::new();
        let mut cd_entries: Vec<(u32, &str, u32)> = Vec::new();

        for (name, data) in files {
            let local_offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let size = data.len() as u32;

            // Local file header (stored, method 0).
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // compression = stored
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unused by metadata inspector)
            out.extend_from_slice(&size.to_le_bytes()); // compressed size
            out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            cd_entries.push((local_offset, name, size));
        }

        let cd_offset = out.len() as u32;
        for (local_offset, name, size) in &cd_entries {
            let name_bytes = name.as_bytes();
            out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version made by
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // compression
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32
            out.extend_from_slice(&size.to_le_bytes()); // compressed size
            out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&0u16.to_le_bytes()); // comment len
            out.extend_from_slice(&0u16.to_le_bytes()); // disk number start
            out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            out.extend_from_slice(&local_offset.to_le_bytes());
            out.extend_from_slice(name_bytes);
        }
        let cd_size = out.len() as u32 - cd_offset;

        // End of central directory record.
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes()); // disk number
        out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
        out.extend_from_slice(&(cd_entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd_entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len

        std::fs::write(path, out).expect("write synthetic zip");
    }

    fn write_synthetic_tar(path: &Path, gzipped: bool) {
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, body) in [
                ("docs/readme.txt", b"hello tycho".as_slice()),
                ("docs/notes.md", b"notes".as_slice()),
                ("src/main.rs", b"fn main() {}".as_slice()),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, name, body)
                    .expect("append tar entry");
            }
            builder.finish().expect("finish tar");
        }

        if gzipped {
            let file = File::create(path).expect("create tar.gz");
            let mut encoder = GzEncoder::new(file, Compression::default());
            encoder.write_all(&tar_bytes).expect("write gzip");
            encoder.finish().expect("finish gzip");
        } else {
            std::fs::write(path, tar_bytes).expect("write tar");
        }
    }

    #[tokio::test]
    async fn tycho_files_copy_move_trash_bulk_rename_and_archives() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        // 1. Recursive copy with AutoRename and self-copy rejection.
        let src_dir = root.join("src_tree");
        let nested = src_dir.join("nested");
        let dest_dir = root.join("dest_tree");
        tokio::fs::create_dir_all(&nested).await.expect("mkdir");
        tokio::fs::create_dir_all(&dest_dir).await.expect("mkdir");
        tokio::fs::write(nested.join("hello.txt"), b"world")
            .await
            .expect("write hello");
        let single_file = root.join("report.txt");
        tokio::fs::write(&single_file, b"v1")
            .await
            .expect("write report");
        tokio::fs::write(dest_dir.join("report.txt"), b"existing")
            .await
            .expect("write existing");

        let copied = copy_entries(
            &[single_file.clone(), src_dir.clone()],
            &dest_dir,
            CopyConflictPolicy::AutoRename,
        )
        .await
        .expect("copy_entries auto-rename");
        assert_eq!(copied[0], dest_dir.join("report (1).txt"));
        assert_eq!(
            tokio::fs::read(&copied[0]).await.expect("read renamed"),
            b"v1"
        );
        assert_eq!(
            tokio::fs::read(copied[1].join("nested/hello.txt"))
                .await
                .expect("read recursive copy"),
            b"world"
        );

        let self_copy = copy_entries(
            std::slice::from_ref(&src_dir),
            &nested,
            CopyConflictPolicy::Error,
        )
        .await;
        assert!(matches!(self_copy, Err(FilesError::InvalidPath(_))));

        // 2. Move entries.
        let move_dest = root.join("moved_here");
        tokio::fs::create_dir_all(&move_dest).await.expect("mkdir");
        let moved = move_entries(
            std::slice::from_ref(&single_file),
            &move_dest,
            CopyConflictPolicy::Error,
        )
        .await
        .expect("move_entries");
        assert_eq!(moved, vec![move_dest.join("report.txt")]);
        assert!(!single_file.exists());
        assert!(moved[0].exists());

        // 3. Permanent delete rejects root path and removes regular files.
        let root_del = delete_entries_permanent(&[PathBuf::from("/")]).await;
        assert!(matches!(root_del, Err(FilesError::InvalidPath(_))));
        let to_del = root.join("ephemeral.txt");
        tokio::fs::write(&to_del, b"bye").await.expect("write");
        let del_count = delete_entries_permanent(std::slice::from_ref(&to_del))
            .await
            .expect("delete");
        assert_eq!(del_count, 1);
        assert!(!to_del.exists());

        // 4. FreeDesktop.org Trash + restore round-trip.
        let trash_root = root.join("Trash");
        let trash_target = root.join("my doc.txt");
        tokio::fs::write(&trash_target, b"important")
            .await
            .expect("write doc");
        let trashed = trash_entries(std::slice::from_ref(&trash_target), &trash_root)
            .await
            .expect("trash_entries");
        assert_eq!(trashed.len(), 1);
        assert!(!trash_target.exists());
        assert!(trashed[0].trash_file_path.exists());
        let info_text = tokio::fs::read_to_string(&trashed[0].trash_info_path)
            .await
            .expect("read trashinfo");
        assert!(info_text.starts_with("[Trash Info]\nPath="));
        assert!(info_text.contains("my%20doc.txt"));
        assert!(info_text.contains("DeletionDate="));

        let restored = restore_trashed_item(&trashed[0])
            .await
            .expect("restore_trashed_item");
        assert_eq!(restored, trash_target);
        assert_eq!(
            tokio::fs::read(&trash_target).await.expect("read restored"),
            b"important"
        );
        assert!(!trashed[0].trash_info_path.exists());

        // 5. Bulk rename cyclic swap (alpha.txt <-> beta.txt) and invalid-name rejection.
        let rename_dir = root.join("rename_dir");
        tokio::fs::create_dir_all(&rename_dir).await.expect("mkdir");
        let alpha = rename_dir.join("alpha.txt");
        let beta = rename_dir.join("beta.txt");
        tokio::fs::write(&alpha, b"ALPHA").await.expect("write");
        tokio::fs::write(&beta, b"BETA").await.expect("write");

        let bad_plan = plan_bulk_rename(std::slice::from_ref(&alpha), &["../escape".to_string()]);
        assert!(matches!(bad_plan, Err(FilesError::InvalidPath(_))));

        let swap_plan = plan_bulk_rename(
            &[alpha.clone(), beta.clone()],
            &["beta.txt".to_string(), "alpha.txt".to_string()],
        )
        .expect("plan cyclic swap");
        assert_eq!(swap_plan.len(), 2);
        execute_bulk_rename(&swap_plan)
            .await
            .expect("execute cyclic swap");
        assert_eq!(tokio::fs::read(&alpha).await.expect("read alpha"), b"BETA");
        assert_eq!(tokio::fs::read(&beta).await.expect("read beta"), b"ALPHA");

        // 6. Archive inspection (.tar, .tar.gz, .zip) including truncation cap.
        let tar_path = root.join("sample.tar");
        let tgz_path = root.join("sample.tar.gz");
        let zip_path = root.join("sample.zip");
        write_synthetic_tar(&tar_path, false);
        write_synthetic_tar(&tgz_path, true);
        write_synthetic_zip(
            &zip_path,
            &[
                ("dir/", b""),
                ("dir/a.txt", b"hello"),
                ("dir/b.txt", b"world!"),
            ],
        );

        let tar_summary = inspect_archive(&tar_path, 2).expect("inspect tar");
        assert_eq!(tar_summary.format, "tar");
        assert_eq!(tar_summary.total_entries, 3);
        assert_eq!(tar_summary.entries.len(), 2);
        assert!(tar_summary.truncated);

        let tgz_summary = inspect_archive(&tgz_path, 10).expect("inspect tar.gz");
        assert_eq!(tgz_summary.format, "tar.gz");
        assert_eq!(tgz_summary.total_entries, 3);
        assert!(!tgz_summary.truncated);

        let zip_summary = inspect_archive(&zip_path, 2).expect("inspect zip");
        assert_eq!(zip_summary.format, "zip");
        assert_eq!(zip_summary.total_entries, 3);
        assert_eq!(zip_summary.entries.len(), 2);
        assert!(zip_summary.truncated);
        assert!(zip_summary.entries[0].is_dir);
        assert_eq!(zip_summary.entries[1].path, "dir/a.txt");
        assert_eq!(zip_summary.entries[1].size, 5);

        // 7. /proc/mounts parsing (including \040 escape) + SystemMountRunner device validation.
        let proc_mounts_sample = "\
/dev/nvme0n1p2 / ext4 rw,relatime 0 0
/dev/sdb1 /run/media/testuser/Backup\\040Drive exfat rw,nosuid,nodev 0 0
";
        let mounts = parse_proc_mounts(proc_mounts_sample, Path::new("/run/media"));
        assert_eq!(mounts.len(), 2);
        let usb = mounts
            .iter()
            .find(|m| m.removable)
            .expect("removable mount present");
        assert_eq!(usb.device, "/dev/sdb1");
        assert_eq!(
            usb.mount_point,
            PathBuf::from("/run/media/testuser/Backup Drive")
        );
        assert_eq!(usb.label, "Backup Drive");
        assert_eq!(usb.fs_type, "exfat");

        let runner = SystemMountRunner::default();
        assert!(SystemMountRunner::validate_device_path("/dev/sdb1").is_ok());
        assert!(matches!(
            runner.mount_device("/tmp/not-a-dev"),
            Err(FilesError::Mount(_))
        ));
        assert!(matches!(
            runner.unmount_device("/dev/../etc/passwd"),
            Err(FilesError::Mount(_))
        ));
        assert!(matches!(
            runner.eject_device("/dev/sdb1;rm -rf /"),
            Err(FilesError::Mount(_))
        ));
    }

    #[test]
    fn tycho_files_tar_early_stop_and_mount_prioritization() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let tgz_path = tmp.path().join("twelve.tar.gz");

        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for idx in 1..=12 {
                let name = format!("dir/file_{idx:02}.txt");
                let body = format!("payload-{idx}");
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, &name, body.as_bytes())
                    .expect("append tar entry");
            }
            builder.finish().expect("finish tar");
        }
        {
            let file = File::create(&tgz_path).expect("create tar.gz");
            let mut encoder = GzEncoder::new(file, Compression::default());
            encoder.write_all(&tar_bytes).expect("write gzip");
            encoder.finish().expect("finish gzip");
        }

        let summary = inspect_archive(&tgz_path, 2).expect("inspect 12-entry tar.gz");
        assert_eq!(summary.format, "tar.gz");
        assert_eq!(summary.entries.len(), 2);
        assert!(summary.truncated);
        assert_eq!(summary.total_entries, 3);

        assert!(is_virtual_filesystem("proc"));
        assert!(is_virtual_filesystem("TMPFS"));
        assert!(is_virtual_filesystem("cgroup2"));
        assert!(!is_virtual_filesystem("ext4"));
        assert!(!is_virtual_filesystem("exfat"));
        assert!(!is_virtual_filesystem("fuse.sshfs"));

        let proc_mounts = "\
proc /proc proc rw,nosuid,nodev,noexec,relatime 0 0
sysfs /sys sysfs rw,nosuid,nodev,noexec,relatime 0 0
tmpfs /run tmpfs rw,nosuid,nodev 0 0
cgroup2 /sys/fs/cgroup cgroup2 rw,nosuid,nodev,noexec 0 0
/dev/nvme0n1p2 / ext4 rw,relatime 0 0
/dev/sdb1 /run/media/testuser/USB exfat rw,nosuid,nodev 0 0
";
        let parsed = parse_proc_mounts(proc_mounts, Path::new("/run/media"));
        assert_eq!(parsed.len(), 6);

        let ui_mounts = prioritize_mounts_for_ui(parsed);
        assert_eq!(ui_mounts.len(), 2);
        assert!(ui_mounts[0].removable);
        assert_eq!(ui_mounts[0].device, "/dev/sdb1");
        assert_eq!(
            ui_mounts[0].mount_point,
            PathBuf::from("/run/media/testuser/USB")
        );
        assert!(!ui_mounts[1].removable);
        assert_eq!(ui_mounts[1].device, "/dev/nvme0n1p2");
        assert_eq!(ui_mounts[1].mount_point, PathBuf::from("/"));
    }

    #[test]
    fn tycho_files_prioritize_mounts_retains_network_zfs_and_overlay_root() {
        let proc_mounts = "\
proc /proc proc rw,nosuid,nodev,noexec,relatime 0 0
tmpfs /run tmpfs rw,nosuid,nodev 0 0
overlay /var/lib/containers/overlay overlay rw,relatime 0 0
overlay / overlay rw,relatime 0 0
/dev/sdb1 /run/media/testuser/USB exfat rw,nosuid,nodev 0 0
//192.0.2.10/share /mnt/nas cifs rw,relatime 0 0
192.0.2.10:/export/media /mnt/nfs nfs4 rw,relatime 0 0
testuser@example.com:/data /mnt/sshfs fuse.sshfs rw,nosuid,nodev 0 0
tank/home /home zfs rw,xattr,noacl 0 0
hostshare /mnt/host virtiofs rw,relatime 0 0
";
        let parsed = parse_proc_mounts(proc_mounts, Path::new("/run/media"));
        assert_eq!(parsed.len(), 10);

        let ui_mounts = prioritize_mounts_for_ui(parsed);
        let mount_points: Vec<&Path> = ui_mounts.iter().map(|m| m.mount_point.as_path()).collect();
        assert!(!mount_points.contains(&Path::new("/proc")));
        assert!(!mount_points.contains(&Path::new("/run")));
        assert!(!mount_points.contains(&Path::new("/var/lib/containers/overlay")));

        assert_eq!(
            mount_points,
            vec![
                Path::new("/run/media/testuser/USB"),
                Path::new("/"),
                Path::new("/home"),
                Path::new("/mnt/host"),
                Path::new("/mnt/nas"),
                Path::new("/mnt/nfs"),
                Path::new("/mnt/sshfs"),
            ]
        );
        assert!(ui_mounts[0].removable);
        assert!(ui_mounts[1..].iter().all(|m| !m.removable));
        assert_eq!(ui_mounts[1].fs_type, "overlay");
    }

    #[test]
    fn tycho_files_virtual_fs_excludes_portal_gvfs_and_nfsd() {
        assert!(is_virtual_filesystem("fuse.portal"));
        assert!(is_virtual_filesystem("FUSE.PORTAL"));
        assert!(is_virtual_filesystem("fuse.gvfsd-fuse"));
        assert!(is_virtual_filesystem("nfsd"));

        assert!(!is_virtual_filesystem("fuse.sshfs"));
        assert!(!is_virtual_filesystem("nfs"));
        assert!(!is_virtual_filesystem("nfs4"));
        assert!(!is_virtual_filesystem("cifs"));
        assert!(!is_virtual_filesystem("zfs"));
        assert!(!is_virtual_filesystem("virtiofs"));

        let proc_mounts = "\
portal /run/user/1000/doc fuse.portal rw,nosuid,nodev,relatime 0 0
gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw,nosuid,nodev,relatime 0 0
nfsd /proc/fs/nfsd nfsd rw,relatime 0 0
/dev/sdb1 /run/media/testuser/USB exfat rw,nosuid,nodev 0 0
overlay / overlay rw,relatime 0 0
//192.0.2.10/share /mnt/nas cifs rw,relatime 0 0
192.0.2.10:/export/media /mnt/nfs nfs4 rw,relatime 0 0
testuser@example.com:/data /mnt/sshfs fuse.sshfs rw,nosuid,nodev 0 0
tank/home /home zfs rw,xattr,noacl 0 0
hostshare /mnt/host virtiofs rw,relatime 0 0
";
        let parsed = parse_proc_mounts(proc_mounts, Path::new("/run/media"));
        assert_eq!(parsed.len(), 10);

        let ui_mounts = prioritize_mounts_for_ui(parsed);
        let mount_points: Vec<&Path> = ui_mounts.iter().map(|m| m.mount_point.as_path()).collect();
        assert!(!mount_points.contains(&Path::new("/run/user/1000/doc")));
        assert!(!mount_points.contains(&Path::new("/run/user/1000/gvfs")));
        assert!(!mount_points.contains(&Path::new("/proc/fs/nfsd")));

        assert_eq!(
            mount_points,
            vec![
                Path::new("/run/media/testuser/USB"),
                Path::new("/"),
                Path::new("/home"),
                Path::new("/mnt/host"),
                Path::new("/mnt/nas"),
                Path::new("/mnt/nfs"),
                Path::new("/mnt/sshfs"),
            ]
        );
        assert!(ui_mounts[0].removable);
        assert!(ui_mounts[1..].iter().all(|m| !m.removable));
        assert_eq!(ui_mounts[1].fs_type, "overlay");
    }
}
