use std::collections::BTreeSet;
use std::io::{self, Stdout, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossterm::cursor::MoveTo;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::{Frame, Terminal};

use crate::fs_core::{
    index_miller_columns, resolve_start_dir, DirListing, FileEntry, FilterQuery, IndexWorker,
    MillerSnapshot,
};
use crate::ops::{
    copy_entries, delete_entries_permanent, discover_mounts, execute_bulk_rename, move_entries,
    plan_bulk_rename, prioritize_mounts_for_ui, trash_entries, CopyConflictPolicy,
    MountActionRunner, MountEntry, RenamePlanEntry, SystemMountRunner,
};
use crate::preview::{
    build_preview, clear_kitty_graphics_sequence, detect_kitty_graphics_support, PreviewContent,
};
use crate::{FilesConfig, FilesError, SortKey};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LayoutRegions {
    pub parent: Option<Rect>,
    pub current: Rect,
    pub preview: Option<Rect>,
    pub mounts: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Filter,
    ConfirmDelete {
        targets: Vec<PathBuf>,
    },
    Rename {
        targets: Vec<PathBuf>,
        input: String,
    },
    Mounts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardOp {
    Copy,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    Copy {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    Move {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    Trash {
        paths: Vec<PathBuf>,
    },
    DeletePermanent {
        paths: Vec<PathBuf>,
    },
    BulkRename {
        plan: Vec<RenamePlanEntry>,
    },
    EjectMount {
        device: String,
    },
}

#[derive(Debug, Clone)]
pub struct FilesApp {
    pub current_dir: PathBuf,
    pub snapshot: MillerSnapshot,
    pub selected_index: usize,
    pub marked: BTreeSet<PathBuf>,
    pub clipboard_op: Option<ClipboardOp>,
    pub clipboard_paths: Vec<PathBuf>,
    pub filter: FilterQuery,
    pub preview: PreviewContent,
    pub mounts: Vec<MountEntry>,
    pub mounts_selected: usize,
    pub mode: InputMode,
    pub status_message: String,
    pub chosen_paths: Vec<PathBuf>,
    pub should_quit: bool,
    pub last_regions: LayoutRegions,
    pub config: FilesConfig,
    pub kitty_enabled: bool,
    pub chooser_mode: bool,
    needs_reindex: bool,
    pending_action: Option<PendingAction>,
    current_scroll: usize,
    parent_scroll: usize,
    mounts_scroll: usize,
    latest_index_gen: u64,
    last_preview_dims: Option<(u16, u16)>,
}

impl FilesApp {
    pub fn new(
        current_dir: PathBuf,
        snapshot: MillerSnapshot,
        config: FilesConfig,
        mounts: Vec<MountEntry>,
        kitty_enabled: bool,
        chooser_mode: bool,
    ) -> Self {
        let current_dir = if current_dir.is_absolute() {
            current_dir
        } else {
            resolve_start_dir(&current_dir).unwrap_or(current_dir)
        };
        let mounts = prioritize_mounts_for_ui(mounts);
        let filter = FilterQuery {
            text: String::new(),
            show_hidden: config.show_hidden,
            sort_by: config.sort_by,
            sort_descending: config.sort_descending,
            dirs_first: config.dirs_first,
        };
        let mut app = Self {
            current_dir,
            snapshot,
            selected_index: 0,
            marked: BTreeSet::new(),
            clipboard_op: None,
            clipboard_paths: Vec::new(),
            filter,
            preview: PreviewContent::Empty,
            mounts,
            mounts_selected: 0,
            mode: InputMode::Normal,
            status_message: "Ready".to_string(),
            chosen_paths: Vec::new(),
            should_quit: false,
            last_regions: LayoutRegions::default(),
            config,
            kitty_enabled,
            chooser_mode,
            needs_reindex: false,
            pending_action: None,
            current_scroll: 0,
            parent_scroll: 0,
            mounts_scroll: 0,
            latest_index_gen: 0,
            last_preview_dims: None,
        };
        app.refresh_preview();
        app
    }

    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.snapshot.current.entries.get(self.selected_index)
    }

    pub fn selected_path(&self) -> Option<PathBuf> {
        self.selected_entry().map(|e| e.path.clone())
    }

    pub fn active_targets(&self) -> Vec<PathBuf> {
        if !self.marked.is_empty() {
            self.marked.iter().cloned().collect()
        } else if let Some(entry) = self.selected_entry() {
            vec![entry.path.clone()]
        } else {
            Vec::new()
        }
    }

    pub fn take_needs_reindex(&mut self) -> bool {
        std::mem::take(&mut self.needs_reindex)
    }

    pub fn take_pending_action(&mut self) -> Option<PendingAction> {
        self.pending_action.take()
    }

    pub fn record_index_request(&mut self, generation: u64) {
        self.latest_index_gen = generation;
    }

    pub fn accept_index_result(
        &mut self,
        generation: u64,
        result: Result<MillerSnapshot, FilesError>,
    ) -> bool {
        if generation < self.latest_index_gen {
            return false;
        }
        match result {
            Ok(snapshot) => self.apply_snapshot(snapshot),
            Err(err) => self.status_message = format!("Index error: {err}"),
        }
        true
    }

    fn current_preview_inner_dims(&self) -> Option<(u16, u16)> {
        self.last_regions
            .preview
            .map(|r| (r.width.saturating_sub(2), r.height.saturating_sub(2)))
    }

    pub fn sync_preview_to_layout(&mut self) -> bool {
        let current_dims = self.current_preview_inner_dims();
        if current_dims == self.last_preview_dims {
            return false;
        }
        if let Some((cols, rows)) = current_dims {
            if cols > 0
                && rows > 0
                && self.kitty_enabled
                && matches!(self.preview, PreviewContent::Image { .. })
            {
                self.refresh_preview();
                return true;
            }
        }
        false
    }

    pub fn apply_snapshot(&mut self, snapshot: MillerSnapshot) {
        let prev_selected = self.selected_path();
        self.current_dir = snapshot.current.dir.clone();
        self.snapshot = snapshot;
        if let Some(prev) = prev_selected {
            if let Some(idx) = self
                .snapshot
                .current
                .entries
                .iter()
                .position(|e| e.path == prev)
            {
                self.selected_index = idx;
            }
        }
        self.clamp_selection();
        self.refresh_preview();
    }

    pub fn refresh_preview(&mut self) {
        let Some(entry) = self.selected_entry().cloned() else {
            self.preview = PreviewContent::Empty;
            return;
        };

        if entry.is_dir {
            if let Some(ref preview_dir) = self.snapshot.preview_dir {
                if preview_dir.dir == entry.path {
                    self.preview = PreviewContent::Directory(preview_dir.entries.clone());
                    return;
                }
            }
            if let Some((ref err_path, ref msg)) = self.snapshot.preview_error {
                if err_path == &entry.path {
                    self.preview = PreviewContent::Error(msg.clone());
                    return;
                }
            }
            self.preview = PreviewContent::Empty;
            self.needs_reindex = true;
            return;
        }

        let dims = self.current_preview_inner_dims();
        self.last_preview_dims = dims;
        let (cols, rows) = dims.unwrap_or((36, 18));

        let mut effective_cfg = self.config.clone();
        effective_cfg.show_hidden = self.filter.show_hidden;
        effective_cfg.dirs_first = self.filter.dirs_first;
        self.preview = build_preview(&entry.path, &effective_cfg, cols, rows, self.kitty_enabled);
    }

    fn clamp_selection(&mut self) {
        let len = self.snapshot.current.entries.len();
        if len == 0 {
            self.selected_index = 0;
            self.current_scroll = 0;
        } else if self.selected_index >= len {
            self.selected_index = len - 1;
        }

        let mlen = self.mounts.len();
        if mlen == 0 {
            self.mounts_selected = 0;
            self.mounts_scroll = 0;
        } else if self.mounts_selected >= mlen {
            self.mounts_selected = mlen - 1;
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.snapshot.current.entries.len();
        if len == 0 {
            return;
        }
        let next = if delta < 0 {
            self.selected_index.saturating_sub(delta.unsigned_abs())
        } else {
            self.selected_index
                .saturating_add(delta as usize)
                .min(len - 1)
        };
        if next != self.selected_index {
            self.selected_index = next;
            self.needs_reindex = true;
            self.refresh_preview();
        }
    }

    fn navigate_to_dir(&mut self, target: PathBuf) {
        self.current_dir = target;
        self.selected_index = 0;
        self.current_scroll = 0;
        self.filter.text.clear();
        self.needs_reindex = true;
        self.status_message = format!("Dir: {}", self.current_dir.display());
    }

    fn enter_selected(&mut self) {
        let Some(entry) = self.selected_entry().cloned() else {
            return;
        };
        if entry.is_dir {
            self.navigate_to_dir(entry.path);
        } else {
            self.chosen_paths = self.active_targets();
            if self.chooser_mode {
                self.should_quit = true;
            } else {
                self.status_message = format!("Selected: {}", entry.name);
            }
        }
    }

    fn cycle_sort_key(&mut self) {
        self.filter.sort_by = match self.filter.sort_by {
            SortKey::Name => SortKey::Size,
            SortKey::Size => SortKey::Modified,
            SortKey::Modified => SortKey::Extension,
            SortKey::Extension => SortKey::Name,
        };
        self.needs_reindex = true;
        self.status_message = format!("Sort: {}", sort_key_label(self.filter.sort_by));
    }

    pub fn handle_key_event(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match &mut self.mode {
            InputMode::Normal => self.handle_normal_key(key),
            InputMode::Filter => self.handle_filter_key(key),
            InputMode::ConfirmDelete { .. } => self.handle_confirm_delete_key(key),
            InputMode::Rename { .. } => self.handle_rename_key(key),
            InputMode::Mounts => self.handle_mounts_key(key),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::Char('g') => {
                if !self.snapshot.current.entries.is_empty() {
                    self.selected_index = 0;
                    self.needs_reindex = true;
                    self.refresh_preview();
                }
            }
            KeyCode::Char('G') => {
                if let Some(last) = self.snapshot.current.entries.len().checked_sub(1) {
                    self.selected_index = last;
                    self.needs_reindex = true;
                    self.refresh_preview();
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(parent) = self.current_dir.parent() {
                    if !parent.as_os_str().is_empty() {
                        self.navigate_to_dir(parent.to_path_buf());
                    }
                }
            }
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter => self.enter_selected(),
            KeyCode::Char('.') => {
                self.filter.show_hidden = !self.filter.show_hidden;
                self.needs_reindex = true;
                self.status_message = if self.filter.show_hidden {
                    "Hidden files: shown".to_string()
                } else {
                    "Hidden files: hidden".to_string()
                };
            }
            KeyCode::Char('/') => {
                self.mode = InputMode::Filter;
                self.status_message = format!("Filter: /{}", self.filter.text);
            }
            KeyCode::Char(' ') => {
                if let Some(entry) = self.selected_entry().cloned() {
                    if !self.marked.remove(&entry.path) {
                        self.marked.insert(entry.path);
                    }
                    self.status_message = format!("Marked: {}", self.marked.len());
                }
            }
            KeyCode::Char('y') => {
                let targets = self.active_targets();
                if !targets.is_empty() {
                    let count = targets.len();
                    self.clipboard_op = Some(ClipboardOp::Copy);
                    self.clipboard_paths = targets;
                    self.status_message = format!("Yanked {count} item(s) for copy");
                }
            }
            KeyCode::Char('x') => {
                let targets = self.active_targets();
                if !targets.is_empty() {
                    let count = targets.len();
                    self.clipboard_op = Some(ClipboardOp::Cut);
                    self.clipboard_paths = targets;
                    self.status_message = format!("Cut {count} item(s) for move");
                }
            }
            KeyCode::Char('p') => {
                if let Some(op) = self.clipboard_op {
                    if !self.clipboard_paths.is_empty() {
                        let sources = self.clipboard_paths.clone();
                        let dest_dir = self.current_dir.clone();
                        self.pending_action = Some(match op {
                            ClipboardOp::Copy => PendingAction::Copy { sources, dest_dir },
                            ClipboardOp::Cut => PendingAction::Move { sources, dest_dir },
                        });
                        self.status_message = "Paste queued...".to_string();
                    }
                } else {
                    self.status_message = "Clipboard is empty".to_string();
                }
            }
            KeyCode::Char('d') => {
                let targets = self.active_targets();
                if !targets.is_empty() {
                    let count = targets.len();
                    self.pending_action = Some(PendingAction::Trash { paths: targets });
                    self.status_message = format!("Moving {count} item(s) to Trash...");
                }
            }
            KeyCode::Char('D') => {
                let targets = self.active_targets();
                if !targets.is_empty() {
                    let count = targets.len();
                    let prompt = if count == 1 {
                        let name = targets[0]
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| targets[0].display().to_string());
                        format!("Permanently delete 1 item ({name})? [y/N]")
                    } else {
                        format!("Permanently delete {count} items? [y/N]")
                    };
                    self.mode = InputMode::ConfirmDelete { targets };
                    self.status_message = prompt;
                }
            }
            KeyCode::Char('r') => {
                let targets = self.active_targets();
                if !targets.is_empty() {
                    let initial = targets
                        .iter()
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.status_message = "Rename (comma-separated, Enter to apply)".to_string();
                    self.mode = InputMode::Rename {
                        targets,
                        input: initial,
                    };
                }
            }
            KeyCode::Char('m') => {
                self.mode = InputMode::Mounts;
                self.clamp_selection();
                self.status_message = "Mounts: Enter=jump, e=eject, m/Esc=close".to_string();
            }
            KeyCode::Char('s') => self.cycle_sort_key(),
            KeyCode::Char('q') => self.should_quit = true,
            _ => {}
        }
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                self.mode = InputMode::Normal;
                self.status_message = if self.filter.text.is_empty() {
                    "Filter cleared".to_string()
                } else {
                    format!("Filter active: {}", self.filter.text)
                };
            }
            KeyCode::Esc => {
                self.filter.text.clear();
                self.needs_reindex = true;
                self.mode = InputMode::Normal;
                self.status_message = "Filter cleared".to_string();
            }
            KeyCode::Backspace => {
                self.filter.text.pop();
                self.needs_reindex = true;
                self.status_message = format!("Filter: /{}", self.filter.text);
            }
            KeyCode::Char(c) => {
                self.filter.text.push(c);
                self.needs_reindex = true;
                self.status_message = format!("Filter: /{}", self.filter.text);
            }
            _ => {}
        }
    }

    fn handle_confirm_delete_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let mode = std::mem::replace(&mut self.mode, InputMode::Normal);
                if let InputMode::ConfirmDelete { targets } = mode {
                    if !targets.is_empty() {
                        self.pending_action =
                            Some(PendingAction::DeletePermanent { paths: targets });
                        self.status_message = "Deleting permanently...".to_string();
                    }
                }
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.mode = InputMode::Normal;
                self.status_message = "Delete cancelled".to_string();
            }
            _ => {}
        }
    }

    fn handle_rename_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.mode = InputMode::Normal;
                self.status_message = "Rename cancelled".to_string();
            }
            KeyCode::Backspace => {
                if let InputMode::Rename { ref mut input, .. } = self.mode {
                    input.pop();
                }
            }
            KeyCode::Char(c) => {
                if let InputMode::Rename { ref mut input, .. } = self.mode {
                    input.push(c);
                }
            }
            KeyCode::Enter => {
                let mode = std::mem::replace(&mut self.mode, InputMode::Normal);
                if let InputMode::Rename { targets, input } = mode {
                    let names: Vec<String> = input
                        .split([',', '\n'])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    match plan_bulk_rename(&targets, &names) {
                        Ok(plan) if plan.is_empty() => {
                            self.status_message = "Rename: no changes".to_string();
                        }
                        Ok(plan) => {
                            self.pending_action = Some(PendingAction::BulkRename { plan });
                            self.status_message = "Rename queued...".to_string();
                        }
                        Err(err) => {
                            self.status_message = format!("Rename error: {err}");
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_mounts_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('m') | KeyCode::Esc => {
                self.mode = InputMode::Normal;
                self.status_message = "Mounts closed".to_string();
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if !self.mounts.is_empty() {
                    self.mounts_selected = (self.mounts_selected + 1).min(self.mounts.len() - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.mounts_selected = self.mounts_selected.saturating_sub(1);
            }
            KeyCode::Enter => {
                if let Some(mount) = self.mounts.get(self.mounts_selected).cloned() {
                    self.mode = InputMode::Normal;
                    self.navigate_to_dir(mount.mount_point);
                }
            }
            KeyCode::Char('e') => {
                if let Some(mount) = self.mounts.get(self.mounts_selected).cloned() {
                    if !mount.removable {
                        self.status_message =
                            format!("Cannot eject fixed mount: {}", mount.mount_point.display());
                    } else {
                        self.pending_action = Some(PendingAction::EjectMount {
                            device: mount.device.clone(),
                        });
                        self.status_message = format!("Ejecting {}...", mount.device);
                    }
                }
            }
            KeyCode::Char('q') => self.should_quit = true,
            _ => {}
        }
    }

    pub fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        if matches!(
            self.mode,
            InputMode::ConfirmDelete { .. } | InputMode::Rename { .. } | InputMode::Filter
        ) {
            return;
        }

        let col = mouse.column;
        let row = mouse.row;

        if self.mode == InputMode::Mounts {
            if let Some(mounts_rect) = self.last_regions.mounts {
                if rect_contains(mounts_rect, col, row) {
                    match mouse.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            if let Some(idx) =
                                clicked_list_index(mounts_rect, row, self.mounts_scroll)
                            {
                                if let Some(mount) = self.mounts.get(idx).cloned() {
                                    self.mounts_selected = idx;
                                    self.mode = InputMode::Normal;
                                    self.navigate_to_dir(mount.mount_point);
                                }
                            }
                        }
                        MouseEventKind::ScrollUp => {
                            self.mounts_selected = self.mounts_selected.saturating_sub(1);
                        }
                        MouseEventKind::ScrollDown if !self.mounts.is_empty() => {
                            self.mounts_selected =
                                (self.mounts_selected + 1).min(self.mounts.len() - 1);
                        }
                        _ => {}
                    }
                }
            }
            return;
        }

        if rect_contains(self.last_regions.current, col, row) {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(idx) =
                        clicked_list_index(self.last_regions.current, row, self.current_scroll)
                    {
                        if let Some(entry) = self.snapshot.current.entries.get(idx).cloned() {
                            if idx == self.selected_index && entry.is_dir {
                                self.navigate_to_dir(entry.path);
                            } else {
                                self.selected_index = idx;
                                self.needs_reindex = true;
                                self.refresh_preview();
                            }
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    if let Some(idx) =
                        clicked_list_index(self.last_regions.current, row, self.current_scroll)
                    {
                        if let Some(entry) = self.snapshot.current.entries.get(idx).cloned() {
                            let changed = idx != self.selected_index;
                            self.selected_index = idx;
                            if !self.marked.remove(&entry.path) {
                                self.marked.insert(entry.path);
                            }
                            self.status_message = format!("Marked: {}", self.marked.len());
                            if changed || entry.is_dir {
                                self.needs_reindex = true;
                            }
                            self.refresh_preview();
                        }
                    }
                }
                MouseEventKind::ScrollUp => self.move_selection(-1),
                MouseEventKind::ScrollDown => self.move_selection(1),
                _ => {}
            }
            return;
        }

        if let Some(parent_rect) = self.last_regions.parent {
            if rect_contains(parent_rect, col, row) {
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        if let Some(idx) = clicked_list_index(parent_rect, row, self.parent_scroll)
                        {
                            if let Some(ref parent) = self.snapshot.parent {
                                if let Some(entry) = parent.entries.get(idx) {
                                    if entry.is_dir {
                                        self.navigate_to_dir(entry.path.clone());
                                    }
                                }
                            }
                        }
                    }
                    MouseEventKind::ScrollUp => {
                        self.parent_scroll = self.parent_scroll.saturating_sub(1);
                    }
                    MouseEventKind::ScrollDown => {
                        if let Some(ref parent) = self.snapshot.parent {
                            if self.parent_scroll + 1 < parent.entries.len() {
                                self.parent_scroll += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

fn clicked_list_index(rect: Rect, row: u16, scroll: usize) -> Option<usize> {
    let inner_top = rect.y.saturating_add(1);
    let inner_bottom = rect.y.saturating_add(rect.height.saturating_sub(1));
    if row < inner_top || row >= inner_bottom {
        return None;
    }
    Some(scroll.saturating_add(usize::from(row - inner_top)))
}

fn sort_key_label(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "name",
        SortKey::Size => "size",
        SortKey::Modified => "mtime",
        SortKey::Extension => "ext",
    }
}

fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

fn format_size_short(size: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * KIB;
    const GIB: u64 = 1024 * MIB;
    if size >= GIB {
        format!("{:.1}G", size as f64 / GIB as f64)
    } else if size >= MIB {
        format!("{:.1}M", size as f64 / MIB as f64)
    } else if size >= KIB {
        format!("{:.1}K", size as f64 / KIB as f64)
    } else {
        format!("{size}B")
    }
}

fn adjust_scroll(scroll: &mut usize, selected: usize, viewport_height: usize) {
    if viewport_height == 0 {
        *scroll = 0;
        return;
    }
    if selected < *scroll {
        *scroll = selected;
    } else if selected >= *scroll + viewport_height {
        *scroll = selected + 1 - viewport_height;
    }
}

pub fn draw_files_app(frame: &mut Frame<'_>, app: &mut FilesApp) {
    let area = frame.area();
    let root_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    let header_area = root_chunks[0];
    let body_area = root_chunks[1];
    let footer_area = root_chunks[2];

    // Header
    let path_display = app.current_dir.display().to_string();
    let sort_badge = format!("[sort:{}]", sort_key_label(app.filter.sort_by));
    let filter_badge = if app.filter.text.is_empty() {
        String::new()
    } else {
        format!(" [/{}]", app.filter.text)
    };
    let mount_badge = format!(" [mounts:{}]", app.mounts.len());
    let right_badges = format!("{sort_badge}{filter_badge}{mount_badge}");
    let avail_path_chars =
        usize::from(header_area.width).saturating_sub(right_badges.chars().count() + 1);
    let header_text = format!(
        "{} {right_badges}",
        truncate_ellipsis(&path_display, avail_path_chars.max(4))
    );
    let header = Paragraph::new(Line::from(Span::styled(
        truncate_ellipsis(&header_text, usize::from(header_area.width)),
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )));
    frame.render_widget(header, header_area);

    // Body horizontal split based on terminal width
    let (parent_rect, current_rect, preview_rect) = if body_area.width >= 90 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(20),
                Constraint::Percentage(40),
                Constraint::Percentage(40),
            ])
            .split(body_area);
        (Some(cols[0]), cols[1], Some(cols[2]))
    } else if body_area.width >= 64 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(body_area);
        (None, cols[0], Some(cols[1]))
    } else if body_area.width >= 48 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(body_area);
        (None, cols[0], Some(cols[1]))
    } else {
        (None, body_area, None)
    };

    app.last_regions = LayoutRegions {
        parent: parent_rect,
        current: current_rect,
        preview: preview_rect,
        mounts: None,
    };

    if let Some(p_rect) = parent_rect {
        render_parent_pane(frame, p_rect, app);
    }
    render_current_pane(frame, current_rect, app);
    if let Some(prev_rect) = preview_rect {
        render_preview_pane(frame, prev_rect, app);
    }

    if app.mode == InputMode::Mounts {
        let overlay = centered_rect(body_area, 80, 75);
        app.last_regions.mounts = Some(overlay);
        render_mounts_overlay(frame, overlay, app);
    }

    // Footer
    let clip_info = match app.clipboard_op {
        Some(ClipboardOp::Copy) => format!("cp:{}", app.clipboard_paths.len()),
        Some(ClipboardOp::Cut) => format!("mv:{}", app.clipboard_paths.len()),
        None => "clip:0".to_string(),
    };
    let footer_text = match &app.mode {
        InputMode::Filter => format!("Filter: /{} (Enter keep, Esc clear)", app.filter.text),
        InputMode::ConfirmDelete { .. } => app.status_message.clone(),
        InputMode::Rename { input, .. } => format!("Rename: {input} (Enter apply, Esc cancel)"),
        InputMode::Mounts => app.status_message.clone(),
        InputMode::Normal => {
            let total = app.snapshot.current.entries.len();
            let pos = if total == 0 {
                0
            } else {
                app.selected_index + 1
            };
            format!(
                "{pos}/{total} mk:{} {clip_info} | {} | j/k h/l / m s q",
                app.marked.len(),
                app.status_message
            )
        }
    };
    let footer = Paragraph::new(Line::from(Span::styled(
        truncate_ellipsis(&footer_text, usize::from(footer_area.width)),
        Style::default().fg(Color::DarkGray),
    )));
    frame.render_widget(footer, footer_area);
}

fn render_parent_pane(frame: &mut Frame<'_>, rect: Rect, app: &mut FilesApp) {
    let block = Block::default().borders(Borders::ALL).title("Parent");
    let inner_w = usize::from(rect.width.saturating_sub(2));
    let inner_h = usize::from(rect.height.saturating_sub(2));

    let items: Vec<ListItem<'static>> = if let Some(ref parent) = app.snapshot.parent {
        if let Some(cur_idx) = parent
            .entries
            .iter()
            .position(|e| e.path == app.current_dir)
        {
            adjust_scroll(&mut app.parent_scroll, cur_idx, inner_h);
        }
        parent
            .entries
            .iter()
            .skip(app.parent_scroll)
            .take(inner_h.max(1))
            .map(|entry| {
                let suffix = if entry.is_dir { "/" } else { "" };
                let label = truncate_ellipsis(&format!("{}{suffix}", entry.name), inner_w);
                let style = if entry.path == app.current_dir {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else if entry.is_dir {
                    Style::default().fg(Color::Blue)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(Span::styled(label, style)))
            })
            .collect()
    } else {
        vec![ListItem::new(Line::from(Span::styled(
            truncate_ellipsis("(root)", inner_w),
            Style::default().fg(Color::DarkGray),
        )))]
    };

    let list = List::new(items).block(block);
    frame.render_widget(list, rect);
}

fn render_current_pane(frame: &mut Frame<'_>, rect: Rect, app: &mut FilesApp) {
    let title = format!(
        "Current ({}/{})",
        app.snapshot.current.filtered_count, app.snapshot.current.total_count
    );
    let block = Block::default()
        .borders(Borders::ALL)
        .title(truncate_ellipsis(
            &title,
            usize::from(rect.width.saturating_sub(2)),
        ));
    let inner_w = usize::from(rect.width.saturating_sub(2));
    let inner_h = usize::from(rect.height.saturating_sub(2));

    adjust_scroll(&mut app.current_scroll, app.selected_index, inner_h);

    let items: Vec<ListItem<'static>> = if app.snapshot.current.entries.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            truncate_ellipsis("(empty)", inner_w),
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        app.snapshot
            .current
            .entries
            .iter()
            .enumerate()
            .skip(app.current_scroll)
            .take(inner_h.max(1))
            .map(|(idx, entry)| {
                let mark = if app.marked.contains(&entry.path) {
                    "*"
                } else {
                    " "
                };
                let cursor = if idx == app.selected_index { ">" } else { " " };
                let suffix = if entry.is_dir { "/" } else { "" };
                let size_str = if entry.is_dir {
                    String::new()
                } else {
                    format!(" {}", format_size_short(entry.size))
                };
                let prefix = format!("{cursor}{mark}");
                let max_name = inner_w.saturating_sub(prefix.len() + size_str.len()).max(1);
                let name_trunc = truncate_ellipsis(&format!("{}{suffix}", entry.name), max_name);
                let row_text =
                    truncate_ellipsis(&format!("{prefix}{name_trunc}{size_str}"), inner_w);

                let style = if idx == app.selected_index {
                    Style::default()
                        .bg(Color::Blue)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else if app.marked.contains(&entry.path) {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else if entry.is_dir {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(Span::styled(row_text, style)))
            })
            .collect()
    };

    let list = List::new(items).block(block);
    frame.render_widget(list, rect);
}

fn render_preview_pane(frame: &mut Frame<'_>, rect: Rect, app: &FilesApp) {
    let block = Block::default().borders(Borders::ALL).title("Preview");
    let inner_w = usize::from(rect.width.saturating_sub(2));
    let inner_h = usize::from(rect.height.saturating_sub(2));

    let lines: Vec<Line<'static>> = match &app.preview {
        PreviewContent::Directory(entries) => {
            if entries.is_empty() {
                vec![Line::from("(empty directory)")]
            } else {
                entries
                    .iter()
                    .take(inner_h.max(1))
                    .map(|e| {
                        let suffix = if e.is_dir { "/" } else { "" };
                        Line::from(truncate_ellipsis(&format!("{}{suffix}", e.name), inner_w))
                    })
                    .collect()
            }
        }
        PreviewContent::Text {
            lines,
            truncated,
            total_bytes,
        } => {
            let mut out: Vec<Line<'static>> = lines
                .iter()
                .take(inner_h.saturating_sub(usize::from(*truncated)).max(1))
                .map(|l| Line::from(truncate_ellipsis(l, inner_w)))
                .collect();
            if *truncated {
                out.push(Line::from(Span::styled(
                    truncate_ellipsis(
                        &format!("... truncated ({total_bytes} bytes total)"),
                        inner_w,
                    ),
                    Style::default().fg(Color::DarkGray),
                )));
            }
            out
        }
        PreviewContent::Archive(summary) => {
            let count_label = if summary.truncated {
                format!("{}+ entries", summary.entries.len())
            } else {
                format!("{} entries", summary.total_entries)
            };
            let mut out = vec![Line::from(Span::styled(
                truncate_ellipsis(
                    &format!("Archive ({}, {count_label})", summary.format),
                    inner_w,
                ),
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD),
            ))];
            for entry in summary.entries.iter().take(inner_h.saturating_sub(1)) {
                let suffix = if entry.is_dir { "/" } else { "" };
                out.push(Line::from(truncate_ellipsis(
                    &format!("{}{suffix} ({})", entry.path, format_size_short(entry.size)),
                    inner_w,
                )));
            }
            out
        }
        PreviewContent::Image {
            kitty_sequence,
            fallback_lines,
            ..
        } => {
            if kitty_sequence.is_some() {
                vec![Line::from(Span::styled(
                    truncate_ellipsis("[Kitty Graphics Preview]", inner_w),
                    Style::default().fg(Color::DarkGray),
                ))]
            } else {
                fallback_lines
                    .iter()
                    .take(inner_h.max(1))
                    .map(|l| Line::from(truncate_ellipsis(l, inner_w)))
                    .collect()
            }
        }
        PreviewContent::Binary { size, summary } => vec![
            Line::from(truncate_ellipsis(summary, inner_w)),
            Line::from(truncate_ellipsis(
                &format!("Size: {} ({size} bytes)", format_size_short(*size)),
                inner_w,
            )),
        ],
        PreviewContent::Empty => vec![Line::from(Span::styled(
            "(empty)",
            Style::default().fg(Color::DarkGray),
        ))],
        PreviewContent::Error(msg) => vec![Line::from(Span::styled(
            truncate_ellipsis(msg, inner_w),
            Style::default().fg(Color::Red),
        ))],
    };

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(para, rect);
}

fn render_mounts_overlay(frame: &mut Frame<'_>, rect: Rect, app: &mut FilesApp) {
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .title("Mounts (Enter: jump, e: eject, Esc: close)");
    let inner_w = usize::from(rect.width.saturating_sub(2));
    let inner_h = usize::from(rect.height.saturating_sub(2));

    adjust_scroll(&mut app.mounts_scroll, app.mounts_selected, inner_h);

    let items: Vec<ListItem<'static>> = if app.mounts.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            truncate_ellipsis("No mounts discovered", inner_w),
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        app.mounts
            .iter()
            .enumerate()
            .skip(app.mounts_scroll)
            .take(inner_h.max(1))
            .map(|(idx, m)| {
                let badge = if m.removable {
                    "[removable]"
                } else {
                    "[fixed]"
                };
                let text = format!(
                    "{badge} {} -> {} ({})",
                    m.label,
                    m.mount_point.display(),
                    m.device
                );
                let style = if idx == app.mounts_selected {
                    Style::default()
                        .bg(Color::Blue)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else if m.removable {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(Span::styled(
                    truncate_ellipsis(&text, inner_w),
                    style,
                )))
            })
            .collect()
    };

    let list = List::new(items).block(block);
    frame.render_widget(list, rect);
}

fn centered_rect(area: Rect, percent_x: u16, percent_y: u16) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}

fn resolve_trash_root(config: &FilesConfig) -> PathBuf {
    if let Some(ref dir) = config.trash_dir {
        return dir.clone();
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("Trash");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".local/share/Trash");
        }
    }
    std::env::temp_dir().join("tycho-files-trash")
}

struct TerminalGuard {
    kitty_enabled: bool,
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        if self.kitty_enabled {
            let _ = stdout.write_all(clear_kitty_graphics_sequence().as_bytes());
            let _ = stdout.flush();
        }
        let _ = disable_raw_mode();
        let _ = execute!(stdout, DisableMouseCapture, LeaveAlternateScreen);
    }
}

pub fn run_tui(
    start_dir: PathBuf,
    config: FilesConfig,
    chooser_mode: bool,
    proc_mounts_path: &Path,
) -> Result<Vec<PathBuf>, FilesError> {
    let start_dir = resolve_start_dir(&start_dir)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let kitty_enabled =
        config.kitty_graphics && detect_kitty_graphics_support(|k| std::env::var(k).ok());
    let (mounts, mount_error) = match discover_mounts(proc_mounts_path, &config.mount_root) {
        Ok(mounts) => (mounts, None),
        Err(err) => (Vec::new(), Some(format!("Mount discovery failed: {err}"))),
    };
    let initial_query = FilterQuery {
        text: String::new(),
        show_hidden: config.show_hidden,
        sort_by: config.sort_by,
        sort_descending: config.sort_descending,
        dirs_first: config.dirs_first,
    };
    let initial_snapshot = rt
        .block_on(index_miller_columns(&start_dir, None, &initial_query))
        .unwrap_or_else(|_| MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: start_dir.clone(),
                entries: Vec::new(),
                total_count: 0,
                filtered_count: 0,
            },
            preview_dir: None,
            preview_error: None,
        });

    let mut app = FilesApp::new(
        start_dir,
        initial_snapshot,
        config,
        mounts,
        kitty_enabled,
        chooser_mode,
    );
    if let Some(err_msg) = mount_error {
        app.status_message = err_msg;
    }
    let mut worker = rt.block_on(async { IndexWorker::spawn() });
    let mount_runner = SystemMountRunner::default();

    enable_raw_mode()?;
    let mut stdout: Stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let _guard = TerminalGuard { kitty_enabled };
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut last_kitty_drawn: Option<(PathBuf, Rect)> = None;

    while !app.should_quit {
        while let Some((generation, result)) = worker.try_recv() {
            app.accept_index_result(generation, result);
        }

        terminal.draw(|frame| draw_files_app(frame, &mut app))?;
        app.sync_preview_to_layout();

        if kitty_enabled {
            sync_kitty_preview(&app, &mut last_kitty_drawn)?;
        }

        if event::poll(Duration::from_millis(50))? {
            match event::read()? {
                Event::Key(key) => app.handle_key_event(key),
                Event::Mouse(mouse) => app.handle_mouse_event(mouse),
                Event::Resize(_, _) => {
                    last_kitty_drawn = None;
                }
                _ => {}
            }
        }

        if let Some(action) = app.take_pending_action() {
            execute_pending_action(&rt, &mut app, action, &mount_runner, proc_mounts_path);
            app.needs_reindex = true;
        }

        if app.take_needs_reindex() {
            let generation = worker.request(
                app.current_dir.clone(),
                app.selected_path(),
                app.filter.clone(),
            );
            app.record_index_request(generation);
        }
    }

    Ok(app.chosen_paths)
}

fn sync_kitty_preview(
    app: &FilesApp,
    last_drawn: &mut Option<(PathBuf, Rect)>,
) -> Result<(), FilesError> {
    let mut stdout = io::stdout();
    if app.mode == InputMode::Mounts {
        if last_drawn.take().is_some() {
            stdout.write_all(clear_kitty_graphics_sequence().as_bytes())?;
            stdout.flush()?;
        }
        return Ok(());
    }

    if let (
        Some(preview_rect),
        Some(sel_path),
        PreviewContent::Image {
            kitty_sequence: Some(seq),
            ..
        },
    ) = (app.last_regions.preview, app.selected_path(), &app.preview)
    {
        let key = (sel_path, preview_rect);
        if last_drawn.as_ref() != Some(&key) {
            stdout.write_all(clear_kitty_graphics_sequence().as_bytes())?;
            execute!(
                stdout,
                MoveTo(
                    preview_rect.x.saturating_add(1),
                    preview_rect.y.saturating_add(1)
                )
            )?;
            stdout.write_all(seq.as_bytes())?;
            stdout.flush()?;
            *last_drawn = Some(key);
        }
    } else if last_drawn.take().is_some() {
        stdout.write_all(clear_kitty_graphics_sequence().as_bytes())?;
        stdout.flush()?;
    }

    Ok(())
}

fn execute_pending_action(
    rt: &tokio::runtime::Runtime,
    app: &mut FilesApp,
    action: PendingAction,
    mount_runner: &dyn MountActionRunner,
    proc_mounts_path: &Path,
) {
    match action {
        PendingAction::Copy { sources, dest_dir } => {
            match rt.block_on(copy_entries(
                &sources,
                &dest_dir,
                CopyConflictPolicy::AutoRename,
            )) {
                Ok(created) => {
                    app.status_message = format!("Copied {} item(s)", created.len());
                    app.marked.clear();
                }
                Err(err) => app.status_message = format!("Copy failed: {err}"),
            }
        }
        PendingAction::Move { sources, dest_dir } => {
            match rt.block_on(move_entries(
                &sources,
                &dest_dir,
                CopyConflictPolicy::AutoRename,
            )) {
                Ok(moved) => {
                    app.status_message = format!("Moved {} item(s)", moved.len());
                    app.clipboard_op = None;
                    app.clipboard_paths.clear();
                    app.marked.clear();
                }
                Err(err) => app.status_message = format!("Move failed: {err}"),
            }
        }
        PendingAction::Trash { paths } => {
            let trash_root = resolve_trash_root(&app.config);
            match rt.block_on(trash_entries(&paths, &trash_root)) {
                Ok(trashed) => {
                    app.status_message = format!("Trashed {} item(s)", trashed.len());
                    app.marked.clear();
                }
                Err(err) => app.status_message = format!("Trash failed: {err}"),
            }
        }
        PendingAction::DeletePermanent { paths } => {
            match rt.block_on(delete_entries_permanent(&paths)) {
                Ok(count) => {
                    app.status_message = format!("Deleted {count} item(s) permanently");
                    app.marked.clear();
                }
                Err(err) => app.status_message = format!("Delete failed: {err}"),
            }
        }
        PendingAction::BulkRename { plan } => match rt.block_on(execute_bulk_rename(&plan)) {
            Ok(renamed) => {
                app.status_message = format!("Renamed {} item(s)", renamed.len());
                app.marked.clear();
            }
            Err(err) => app.status_message = format!("Rename failed: {err}"),
        },
        PendingAction::EjectMount { device } => match mount_runner.eject_device(&device) {
            Ok(msg) => {
                let base_status = if msg.is_empty() {
                    format!("Ejected {device}")
                } else {
                    msg
                };
                match discover_mounts(proc_mounts_path, &app.config.mount_root) {
                    Ok(mounts) => {
                        app.mounts = prioritize_mounts_for_ui(mounts);
                        app.clamp_selection();
                        app.status_message = base_status;
                    }
                    Err(err) => {
                        app.status_message = format!("{base_status} (mount refresh failed: {err})");
                    }
                }
            }
            Err(err) => app.status_message = format!("Eject failed: {err}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn make_entry(dir: &Path, name: &str, is_dir: bool, size: u64) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: dir.join(name),
            is_dir,
            is_symlink: false,
            symlink_target: None,
            size,
            modified_epoch_secs: 1_700_000_000,
            is_hidden: name.starts_with('.'),
            extension: if is_dir {
                None
            } else {
                Path::new(name)
                    .extension()
                    .map(|e| e.to_string_lossy().into_owned())
            },
            permissions_mode: if is_dir { 0o755 } else { 0o644 },
        }
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let area = buf.area;
        let mut out = String::new();
        for y in 0..area.height {
            for x in 0..area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn tycho_files_tui_miller_narrow_keyboard_and_mouse_parity() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let work = root.join("workspace");
        let sub = work.join("subdir");
        std::fs::create_dir_all(&sub).expect("create sub");

        let long_name = format!("{}.txt", "a".repeat(86));
        assert_eq!(long_name.len(), 90);
        std::fs::write(work.join(&long_name), "hello from long file\n").expect("write long");
        std::fs::write(work.join("beta.rs"), "fn main() {}\n").expect("write beta");
        std::fs::write(sub.join("inside.txt"), "inside").expect("write inside");

        let parent_listing = DirListing {
            dir: root.to_path_buf(),
            entries: vec![make_entry(root, "workspace", true, 0)],
            total_count: 1,
            filtered_count: 1,
        };
        let current_listing = DirListing {
            dir: work.clone(),
            entries: vec![
                make_entry(&work, "subdir", true, 0),
                make_entry(&work, &long_name, false, 21),
                make_entry(&work, "beta.rs", false, 13),
            ],
            total_count: 3,
            filtered_count: 3,
        };
        let preview_dir = DirListing {
            dir: sub.clone(),
            entries: vec![make_entry(&sub, "inside.txt", false, 6)],
            total_count: 1,
            filtered_count: 1,
        };

        let snapshot = MillerSnapshot {
            parent: Some(parent_listing),
            current: current_listing,
            preview_dir: Some(preview_dir),
            preview_error: None,
        };
        let mounts = vec![MountEntry {
            device: "/dev/sdb1".to_string(),
            mount_point: PathBuf::from("/run/media/testuser/USB_DRIVE"),
            fs_type: "vfat".to_string(),
            label: "USB_DRIVE".to_string(),
            removable: true,
        }];

        let mut app = FilesApp::new(
            work.clone(),
            snapshot,
            FilesConfig::default(),
            mounts,
            false,
            false,
        );

        // 1. Wide 120x36 render: all 3 Miller columns populated
        let mut wide_term = Terminal::new(TestBackend::new(120, 36)).expect("wide terminal");
        wide_term
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw wide");
        assert!(app.last_regions.parent.is_some());
        assert!(app.last_regions.preview.is_some());
        let wide_rendered = buffer_text(&wide_term);
        assert!(wide_rendered.contains("Parent"));
        assert!(wide_rendered.contains("Current"));
        assert!(wide_rendered.contains("Preview"));
        assert!(wide_rendered.contains("subdir"));

        // 2. Narrow 60x18 render with 90-char filename: zero panic, path + truncated filename visible
        let mut narrow_term = Terminal::new(TestBackend::new(60, 18)).expect("narrow terminal");
        narrow_term
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw narrow");
        assert!(app.last_regions.parent.is_none());
        assert!(app.last_regions.current.width > 0);
        let narrow_rendered = buffer_text(&narrow_term);
        assert!(narrow_rendered.contains("workspace"));
        assert!(narrow_rendered.contains("aaaaaaaaaa"));
        assert!(narrow_rendered.contains("..."));

        // 3. Keyboard parity: j / k / Space / '/' filter / m mounts / s sort / q quit
        app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.selected_index, 1);

        app.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
        assert!(app.marked.contains(&work.join(&long_name)));

        app.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.selected_index, 0);

        app.handle_key_event(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Filter);
        app.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(app.filter.text, "b");
        app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Normal);
        assert!(app.filter.text.is_empty());

        app.handle_key_event(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Mounts);
        narrow_term
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw mounts overlay");
        assert!(app.last_regions.mounts.is_some());
        app.handle_key_event(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Normal);

        assert_eq!(app.filter.sort_by, SortKey::Name);
        app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.filter.sort_by, SortKey::Size);

        // 4. Mouse parity inside last_regions.current: left-click select, right-click mark toggle, scroll up/down
        let cur_rect = app.last_regions.current;
        let click_col = cur_rect.x + 2;
        let row2 = cur_rect.y + 1 + 2; // 3rd entry ("beta.rs")
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: click_col,
            row: row2,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 2);

        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Right),
            column: click_col,
            row: row2,
            modifiers: KeyModifiers::NONE,
        });
        assert!(app.marked.contains(&work.join("beta.rs")));

        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: click_col,
            row: row2,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 1);

        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: click_col,
            row: row2,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 2);

        // Quit
        app.handle_key_event(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(app.should_quit);
    }

    #[test]
    fn tycho_files_tui_modal_safety_stale_gen_kitty_resize_and_mounts_guard() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let work = root.join("work");
        let sub_dir = work.join("unloaded_dir");
        std::fs::create_dir_all(&sub_dir).expect("create sub_dir");
        std::fs::write(
            sub_dir.join("secret.txt"),
            "should not be read synchronously",
        )
        .expect("write secret");
        let alpha_path = work.join("alpha.txt");
        let beta_path = work.join("beta.txt");
        let png_path = work.join("sample.png");
        std::fs::write(&alpha_path, "alpha\n").expect("write alpha");
        std::fs::write(&beta_path, "beta\n").expect("write beta");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 128, 255]))
            .save(&png_path)
            .expect("save synthetic png");

        // 1. Relative "." init resolves absolute current_dir and 'h' navigates to parent
        let rel_snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: PathBuf::from("."),
                entries: Vec::new(),
                total_count: 0,
                filtered_count: 0,
            },
            preview_dir: None,
            preview_error: None,
        };
        let mut rel_app = FilesApp::new(
            PathBuf::from("."),
            rel_snapshot,
            FilesConfig::default(),
            Vec::new(),
            false,
            false,
        );
        assert!(rel_app.current_dir.is_absolute());
        let expected_parent = rel_app.current_dir.parent().map(Path::to_path_buf);
        rel_app.handle_key_event(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        if let Some(parent) = expected_parent {
            if !parent.as_os_str().is_empty() {
                assert_eq!(rel_app.current_dir, parent);
            }
        }

        // 6. Mixed mounts filtered & prioritized; fixed mount eject blocked, removable allowed
        let mixed_mounts = vec![
            MountEntry {
                device: "proc".to_string(),
                mount_point: PathBuf::from("/proc"),
                fs_type: "proc".to_string(),
                label: "proc".to_string(),
                removable: false,
            },
            MountEntry {
                device: "tmpfs".to_string(),
                mount_point: PathBuf::from("/tmp"),
                fs_type: "tmpfs".to_string(),
                label: "tmp".to_string(),
                removable: false,
            },
            MountEntry {
                device: "/dev/nvme0n1p2".to_string(),
                mount_point: PathBuf::from("/"),
                fs_type: "ext4".to_string(),
                label: "/".to_string(),
                removable: false,
            },
            MountEntry {
                device: "/dev/sdb1".to_string(),
                mount_point: PathBuf::from("/run/media/testuser/USB"),
                fs_type: "vfat".to_string(),
                label: "USB".to_string(),
                removable: true,
            },
        ];

        let snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: work.clone(),
                entries: vec![
                    make_entry(&work, "alpha.txt", false, 6),
                    make_entry(&work, "beta.txt", false, 5),
                    make_entry(&work, "unloaded_dir", true, 0),
                    make_entry(&work, "sample.png", false, 128),
                ],
                total_count: 4,
                filtered_count: 4,
            },
            preview_dir: None,
            preview_error: None,
        };

        let mut app = FilesApp::new(
            work.clone(),
            snapshot,
            FilesConfig::default(),
            mixed_mounts,
            true,
            false,
        );

        assert_eq!(app.mounts.len(), 2);
        assert!(app.mounts[0].removable);
        assert_eq!(
            app.mounts[0].mount_point,
            PathBuf::from("/run/media/testuser/USB")
        );
        assert!(!app.mounts[1].removable);
        assert_eq!(app.mounts[1].mount_point, PathBuf::from("/"));

        let mut term_120 = Terminal::new(TestBackend::new(120, 36)).expect("term 120x36");
        term_120
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw 120x36");

        // Verify fixed mount eject refused and removable mount eject queued
        app.handle_key_event(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Mounts);
        term_120
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw mounts overlay");

        // Mouse click/scroll outside mounts overlay does not mutate selected_index
        let outside_col = app.last_regions.current.x + 1;
        let outside_row = app.last_regions.current.y + 1;
        assert!(app.last_regions.mounts.is_some_and(|m| !rect_contains(
            m,
            outside_col,
            outside_row
        )));
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: outside_col,
            row: outside_row + 1,
            modifiers: KeyModifiers::NONE,
        });
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: outside_col,
            row: outside_row,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 0);

        // Move to fixed mount (index 1) and press 'e'
        app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.mounts_selected, 1);
        app.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert!(app.status_message.contains("Cannot eject fixed mount"));
        assert!(app.take_pending_action().is_none());

        // Move to removable mount (index 0) and press 'e'
        app.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.mounts_selected, 0);
        app.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(
            app.take_pending_action(),
            Some(PendingAction::EjectMount {
                device: "/dev/sdb1".to_string()
            })
        );
        app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Normal);

        // 2. Modal delete snapshot & mouse isolation across ConfirmDelete, Rename, Filter
        let cur_rect = app.last_regions.current;
        let click_col = cur_rect.x + 2;
        let row1 = cur_rect.y + 2; // entry 1 ("beta.txt")

        // Filter mode blocks mouse events
        app.handle_key_event(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Filter);
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: click_col,
            row: row1,
            modifiers: KeyModifiers::NONE,
        });
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: click_col,
            row: row1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 0);
        app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        // Rename mode blocks mouse events
        app.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(matches!(app.mode, InputMode::Rename { .. }));
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: click_col,
            row: row1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 0);
        app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        // ConfirmDelete snapshots entry 0, blocks mouse, and deletes snapshotted target even if selection changes
        app.handle_key_event(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::NONE));
        assert_eq!(
            app.mode,
            InputMode::ConfirmDelete {
                targets: vec![alpha_path.clone()]
            }
        );
        assert!(app.status_message.contains("alpha.txt"));
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: click_col,
            row: row1,
            modifiers: KeyModifiers::NONE,
        });
        app.handle_mouse_event(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: click_col,
            row: row1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.selected_index, 0);

        // Mutate selection before confirming with 'y'
        app.selected_index = 1;
        app.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert_eq!(app.mode, InputMode::Normal);
        assert_eq!(
            app.take_pending_action(),
            Some(PendingAction::DeletePermanent {
                paths: vec![alpha_path.clone()]
            })
        );

        // 4. Moving selection onto a directory absent from preview_dir does not read synchronously
        let _ = app.take_needs_reindex();
        app.selected_index = 1;
        app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.selected_index, 2); // unloaded_dir
        assert_eq!(app.preview, PreviewContent::Empty);
        assert!(app.take_needs_reindex());

        // 5. Kitty Graphics preview dimensions sync after layout and after resize
        app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.selected_index, 3); // sample.png
        term_120
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw png 120x36");
        let _ = app.sync_preview_to_layout();
        let rect_120 = app.last_regions.preview.expect("preview rect 120x36");
        let expected_120 = format!(
            "c={},r={}",
            rect_120.width.saturating_sub(2),
            rect_120.height.saturating_sub(2)
        );
        match &app.preview {
            PreviewContent::Image {
                kitty_sequence: Some(seq),
                ..
            } => assert!(
                seq.contains(&expected_120),
                "expected {expected_120} in {seq}"
            ),
            other => panic!("expected kitty image preview at 120x36, got {other:?}"),
        }

        let mut term_160 = Terminal::new(TestBackend::new(160, 48)).expect("term 160x48");
        term_160
            .draw(|f| draw_files_app(f, &mut app))
            .expect("draw png 160x48");
        assert!(app.sync_preview_to_layout());
        let rect_160 = app.last_regions.preview.expect("preview rect 160x48");
        let expected_160 = format!(
            "c={},r={}",
            rect_160.width.saturating_sub(2),
            rect_160.height.saturating_sub(2)
        );
        assert_ne!(expected_120, expected_160);
        match &app.preview {
            PreviewContent::Image {
                kitty_sequence: Some(seq),
                ..
            } => assert!(
                seq.contains(&expected_160),
                "expected {expected_160} in {seq}"
            ),
            other => panic!("expected kitty image preview at 160x48, got {other:?}"),
        }

        // 3. Stale IndexWorker generation rejected, fresh generation accepted
        let stale_dir = root.join("stale_dir");
        let fresh_dir = root.join("fresh_dir");
        let stale_snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: stale_dir.clone(),
                entries: Vec::new(),
                total_count: 0,
                filtered_count: 0,
            },
            preview_dir: None,
            preview_error: None,
        };
        let fresh_snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: fresh_dir.clone(),
                entries: Vec::new(),
                total_count: 0,
                filtered_count: 0,
            },
            preview_dir: None,
            preview_error: None,
        };
        app.record_index_request(2);
        assert!(!app.accept_index_result(1, Ok(stale_snapshot)));
        assert_eq!(app.current_dir, work);
        assert!(app.accept_index_result(2, Ok(fresh_snapshot)));
        assert_eq!(app.current_dir, fresh_dir);
    }

    #[tokio::test]
    async fn tycho_files_unreadable_dir_preview_error_no_reindex_loop() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let work = tmp.path().join("work");
        std::fs::create_dir_all(&work).expect("create work");
        let locked_dir = work.join("locked_dir");

        let initial_snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: work.clone(),
                entries: vec![make_entry(&work, "locked_dir", true, 0)],
                total_count: 1,
                filtered_count: 1,
            },
            preview_dir: None,
            preview_error: None,
        };

        let mut app = FilesApp::new(
            work.clone(),
            initial_snapshot,
            FilesConfig::default(),
            Vec::new(),
            false,
            false,
        );
        assert!(app.take_needs_reindex());

        let error_snapshot = MillerSnapshot {
            parent: None,
            current: DirListing {
                dir: work.clone(),
                entries: vec![make_entry(&work, "locked_dir", true, 0)],
                total_count: 1,
                filtered_count: 1,
            },
            preview_dir: None,
            preview_error: Some((
                locked_dir.clone(),
                "cannot read directory: permission denied".to_string(),
            )),
        };

        app.record_index_request(1);
        assert!(app.accept_index_result(1, Ok(error_snapshot)));
        assert!(matches!(
            app.preview,
            PreviewContent::Error(ref m) if m.contains("cannot read directory")
        ));
        assert!(!app.take_needs_reindex());

        let mut term = Terminal::new(TestBackend::new(120, 36)).expect("term 120x36");
        term.draw(|f| draw_files_app(f, &mut app))
            .expect("draw preview error");
        let rendered = buffer_text(&term);
        assert!(rendered.contains("cannot read directory"));

        // Real index_miller_columns with a vanished selected_path
        let vanished_dir = work.join("vanished_dir");
        let mut vanished_snap =
            index_miller_columns(&work, Some(&vanished_dir), &FilterQuery::default())
                .await
                .expect("index_miller_columns vanished");
        assert!(vanished_snap.preview_dir.is_none());
        assert!(matches!(
            vanished_snap.preview_error,
            Some((ref p, ref m)) if p == &vanished_dir && m.contains("cannot read directory")
        ));

        // Apply vanished snapshot to FilesApp selecting vanished_dir
        vanished_snap
            .current
            .entries
            .push(make_entry(&work, "vanished_dir", true, 0));
        vanished_snap.current.total_count = vanished_snap.current.entries.len();
        vanished_snap.current.filtered_count = vanished_snap.current.entries.len();

        let mut vanished_app = FilesApp::new(
            work.clone(),
            MillerSnapshot {
                parent: None,
                current: DirListing {
                    dir: work.clone(),
                    entries: vec![make_entry(&work, "vanished_dir", true, 0)],
                    total_count: 1,
                    filtered_count: 1,
                },
                preview_dir: None,
                preview_error: None,
            },
            FilesConfig::default(),
            Vec::new(),
            false,
            false,
        );
        let _ = vanished_app.take_needs_reindex();
        vanished_app.record_index_request(1);
        assert!(vanished_app.accept_index_result(1, Ok(vanished_snap)));
        assert!(matches!(
            vanished_app.preview,
            PreviewContent::Error(ref m) if m.contains("cannot read directory")
        ));
        assert!(!vanished_app.take_needs_reindex());

        // On Unix non-root where chmod 0o000 denies read_dir, verify real unreadable directory
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let unreadable_dir = work.join("unreadable_dir");
            std::fs::create_dir_all(&unreadable_dir).expect("create unreadable_dir");
            std::fs::set_permissions(&unreadable_dir, std::fs::Permissions::from_mode(0o000))
                .expect("chmod 0o000");

            let read_denied = std::fs::read_dir(&unreadable_dir).is_err();
            if read_denied {
                let real_snap =
                    index_miller_columns(&work, Some(&unreadable_dir), &FilterQuery::default())
                        .await
                        .expect("index_miller_columns unreadable");
                assert!(real_snap.preview_dir.is_none());
                assert!(matches!(
                    real_snap.preview_error,
                    Some((ref p, ref m))
                        if p == &unreadable_dir && m.contains("cannot read directory")
                ));

                let mut unreadable_app = FilesApp::new(
                    work.clone(),
                    MillerSnapshot {
                        parent: None,
                        current: DirListing {
                            dir: work.clone(),
                            entries: vec![make_entry(&work, "unreadable_dir", true, 0)],
                            total_count: 1,
                            filtered_count: 1,
                        },
                        preview_dir: None,
                        preview_error: None,
                    },
                    FilesConfig::default(),
                    Vec::new(),
                    false,
                    false,
                );
                let _ = unreadable_app.take_needs_reindex();
                unreadable_app.record_index_request(1);
                assert!(unreadable_app.accept_index_result(1, Ok(real_snap)));
                assert!(matches!(
                    unreadable_app.preview,
                    PreviewContent::Error(ref m) if m.contains("cannot read directory")
                ));
                assert!(!unreadable_app.take_needs_reindex());
            }

            let _ =
                std::fs::set_permissions(&unreadable_dir, std::fs::Permissions::from_mode(0o755));
        }
    }
}
