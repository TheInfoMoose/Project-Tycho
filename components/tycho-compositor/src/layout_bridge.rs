use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tycho_tiler::{
    bond_touching, lattice_to_pixels, resize_floating_seam as tiler_resize_floating_seam,
    resolve_startup, snap, AspectProfile, Direction, Edge, FloatingWindow, GroupId, Layout,
    LayoutError, Move, PixelRect, Rect, SnapMode, SnapTargets, StartupRule, Tile, TileId,
    ZonePreset,
};

/// Default logical output width (`32:9` super-ultrawide primary target).
pub const DEFAULT_OUTPUT_WIDTH: u32 = 5120;
/// Default logical output height (`32:9` super-ultrawide primary target).
pub const DEFAULT_OUTPUT_HEIGHT: u32 = 1440;

/// Policy applied when `Layout::place` returns [`LayoutError::NoFit`] (`TILER_SPEC.md` §4.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OverflowPolicy {
    /// Try existing workspaces `1..=N` in order, then create trailing spare workspace `N + 1`.
    #[default]
    NextWorkspace,
    /// Place the window centered as a floating window on the target workspace.
    FloatWindow,
}

/// Non-recursive prior mode saved before entering fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SavedMode {
    Tiled,
    Floating(PixelRect),
}

/// Current presentation mode of a managed window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WindowMode {
    Tiled,
    Floating(PixelRect),
    Fullscreen { restore: SavedMode },
}

/// Errors returned by [`WorkspaceSet`] layout-bridge operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BridgeError {
    #[error("layout error: {0}")]
    Layout(#[from] LayoutError),
    #[error("invalid workspace index {0} (must be >= 1)")]
    InvalidWorkspace(u32),
    #[error("window {0} not found")]
    WindowNotFound(u64),
    #[error("no active window on current workspace")]
    NoActiveWindow,
    #[error("window {0} is not floating")]
    NotFloating(u64),
}

#[derive(Debug, Clone)]
struct WorkspaceState {
    layout: Layout,
    floating: Vec<FloatingWindow>,
    focused: Option<TileId>,
}

impl WorkspaceState {
    fn new(profile: AspectProfile) -> Self {
        Self {
            layout: Layout::new(profile),
            floating: Vec::new(),
            focused: None,
        }
    }

    fn window_count(&self) -> usize {
        self.layout.tiles().len() + self.floating.len()
    }
}

#[derive(Debug, Clone)]
struct WindowRecord {
    app_id: String,
    workspace: u32,
    mode: WindowMode,
}

/// Compositor-side workspace, overflow, startup-profile, and fullscreen orchestrator
/// backed directly by pure-Rust `tycho-tiler`.
#[derive(Debug, Clone)]
pub struct WorkspaceSet {
    workspaces: BTreeMap<u32, WorkspaceState>,
    active_workspace: u32,
    output_width: u32,
    output_height: u32,
    usable_x: i32,
    usable_y: i32,
    usable_width: u32,
    usable_height: u32,
    overflow_policy: OverflowPolicy,
    startup_rules: Vec<StartupRule>,
    nth_window_of_app: HashMap<String, usize>,
    windows: HashMap<TileId, WindowRecord>,
}

impl Default for WorkspaceSet {
    fn default() -> Self {
        Self::new(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            OverflowPolicy::NextWorkspace,
            Vec::new(),
        )
    }
}

impl WorkspaceSet {
    /// Creates a new `WorkspaceSet` starting on workspace `1` with usable area equal
    /// to `(0, 0, output_width, output_height)`.
    pub fn new(
        output_width: u32,
        output_height: u32,
        overflow_policy: OverflowPolicy,
        startup_rules: Vec<StartupRule>,
    ) -> Self {
        let profile = AspectProfile::from_dimensions(output_width, output_height);
        let mut workspaces = BTreeMap::new();
        workspaces.insert(1, WorkspaceState::new(profile));
        Self {
            workspaces,
            active_workspace: 1,
            output_width,
            output_height,
            usable_x: 0,
            usable_y: 0,
            usable_width: output_width,
            usable_height: output_height,
            overflow_policy,
            startup_rules,
            nth_window_of_app: HashMap::new(),
            windows: HashMap::new(),
        }
    }

    /// Returns the active 1-based workspace index.
    pub const fn active_workspace(&self) -> u32 {
        self.active_workspace
    }

    /// Returns the number of allocated workspaces (`1..=N`).
    pub fn workspace_count(&self) -> u32 {
        self.workspaces.keys().next_back().copied().unwrap_or(1)
    }

    /// Returns the configured overflow policy.
    pub const fn overflow_policy(&self) -> OverflowPolicy {
        self.overflow_policy
    }

    /// Updates the overflow policy.
    pub fn set_overflow_policy(&mut self, policy: OverflowPolicy) {
        self.overflow_policy = policy;
    }

    /// Returns the logical output dimensions `(width, height)`.
    pub const fn output_dimensions(&self) -> (u32, u32) {
        (self.output_width, self.output_height)
    }

    /// Returns the current usable area as a [`PixelRect`].
    pub const fn usable_area(&self) -> PixelRect {
        PixelRect {
            x: self.usable_x,
            y: self.usable_y,
            width: self.usable_width,
            height: self.usable_height,
        }
    }

    /// Returns the full output rectangle `(0, 0, output_width, output_height)`.
    pub const fn full_output_rect(&self) -> PixelRect {
        PixelRect {
            x: 0,
            y: 0,
            width: self.output_width,
            height: self.output_height,
        }
    }

    /// Returns the active [`AspectProfile`] derived from output dimensions.
    pub const fn aspect_profile(&self) -> AspectProfile {
        AspectProfile::from_dimensions(self.output_width, self.output_height)
    }

    /// Returns the focused window on the active workspace, if any.
    pub fn focused_window(&self) -> Option<TileId> {
        self.workspaces
            .get(&self.active_workspace)
            .and_then(|ws| ws.focused)
    }

    /// Returns the `app_id` of a tracked window, if present.
    pub fn window_app_id(&self, id: TileId) -> Option<&str> {
        self.windows.get(&id).map(|w| w.app_id.as_str())
    }

    /// Updates the `app_id` of a tracked window, returning `true` when it changed.
    pub fn set_window_app_id(&mut self, id: TileId, app_id: &str) -> bool {
        let Some(record) = self.windows.get_mut(&id) else {
            return false;
        };
        if record.app_id == app_id {
            return false;
        }
        record.app_id = app_id.to_string();
        true
    }

    /// Focuses `id` if it is tracked on the active workspace, returning `true` when focus changed.
    pub fn focus_window(&mut self, id: TileId) -> bool {
        let Some(record) = self.windows.get(&id) else {
            return false;
        };
        if record.workspace != self.active_workspace {
            return false;
        }
        let Some(ws) = self.workspaces.get_mut(&self.active_workspace) else {
            return false;
        };
        if ws.focused == Some(id) {
            return false;
        }
        ws.focused = Some(id);
        true
    }

    /// Returns the current [`WindowMode`] of `id`, if tracked.
    pub fn window_mode(&self, id: TileId) -> Option<WindowMode> {
        self.windows.get(&id).map(|w| w.mode)
    }

    /// Returns the 1-based workspace index owning `id`, if tracked.
    pub fn window_workspace(&self, id: TileId) -> Option<u32> {
        self.windows.get(&id).map(|w| w.workspace)
    }

    /// Returns the current committed pixel rectangle for `id`, if tracked.
    pub fn window_rect(&self, id: TileId) -> Option<PixelRect> {
        let record = self.windows.get(&id)?;
        match record.mode {
            WindowMode::Fullscreen { .. } => Some(self.full_output_rect()),
            WindowMode::Floating(rect) => Some(rect),
            WindowMode::Tiled => {
                let ws = self.workspaces.get(&record.workspace)?;
                let tile = ws.layout.tile(id)?;
                Some(self.rect_to_pixels(&ws.layout, tile.rect))
            }
        }
    }

    /// Returns per-workspace summary tuples `(index, is_active, window_count, focused_window)`.
    pub fn workspace_summaries(&self) -> Vec<(u32, bool, usize, Option<TileId>)> {
        self.workspaces
            .iter()
            .map(|(&idx, ws)| {
                (
                    idx,
                    idx == self.active_workspace,
                    ws.window_count(),
                    ws.focused,
                )
            })
            .collect()
    }

    /// Maps a newly created window, honoring startup rules first, then `Layout::place`,
    /// then the configured [`OverflowPolicy`]. Lone windows are never auto-fullscreen.
    pub fn map_window(
        &mut self,
        id: TileId,
        app_id: &str,
        title: Option<&str>,
    ) -> Vec<(TileId, u32, PixelRect)> {
        if self.windows.contains_key(&id) {
            return self
                .window_rect(id)
                .and_then(|rect| self.window_workspace(id).map(|ws| vec![(id, ws, rect)]))
                .unwrap_or_default();
        }

        let nth = *self.nth_window_of_app.get(app_id).unwrap_or(&0);
        *self
            .nth_window_of_app
            .entry(app_id.to_string())
            .or_insert(0) += 1;

        let startup = resolve_startup(&self.startup_rules, app_id, title, nth);
        let preferred_ws = startup
            .map(|p| p.workspace.max(1))
            .unwrap_or(self.active_workspace);
        self.ensure_workspace(preferred_ws);

        if let Some(placement) = startup {
            if let Some(commits) = self.try_place_explicit(preferred_ws, id, placement.rect, app_id)
            {
                return commits;
            }
        }

        match self.try_place_on_workspace(preferred_ws, id, app_id) {
            Ok(commits) => commits,
            Err(LayoutError::NoFit) => self.handle_overflow(preferred_ws, id, app_id),
            Err(_) => Vec::new(),
        }
    }

    /// Unmaps `id` from its workspace without moving remaining tiles.
    pub fn unmap_window(&mut self, id: TileId) -> Vec<(TileId, u32, PixelRect)> {
        let Some(record) = self.windows.remove(&id) else {
            return Vec::new();
        };
        if let Some(ws) = self.workspaces.get_mut(&record.workspace) {
            if let Ok(next_layout) = ws.layout.remove(id) {
                ws.layout = next_layout;
            }
            ws.floating.retain(|w| w.id != id);
            if ws.focused == Some(id) {
                ws.focused = ws
                    .layout
                    .tiles()
                    .last()
                    .map(|t| t.id)
                    .or_else(|| ws.floating.last().map(|w| w.id));
            }
        }
        Vec::new()
    }

    /// Updates the logical output dimensions, adjusts the usable area, migrates compatible
    /// workspace lattices to the new [`AspectProfile`], and returns immediate geometry commits
    /// for all managed windows.
    pub fn set_output_dimensions(
        &mut self,
        width: u32,
        height: u32,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let clamped_w = width.max(1);
        let clamped_h = height.max(1);

        if (
            self.usable_x,
            self.usable_y,
            self.usable_width,
            self.usable_height,
        ) == (0, 0, self.output_width, self.output_height)
        {
            self.usable_x = 0;
            self.usable_y = 0;
            self.usable_width = clamped_w;
            self.usable_height = clamped_h;
        } else {
            let max_origin_x = i32::try_from(clamped_w.saturating_sub(1)).unwrap_or(i32::MAX);
            let max_origin_y = i32::try_from(clamped_h.saturating_sub(1)).unwrap_or(i32::MAX);
            let clamped_x = self.usable_x.clamp(0, max_origin_x);
            let clamped_y = self.usable_y.clamp(0, max_origin_y);
            let max_w = clamped_w.saturating_sub(clamped_x as u32).max(1);
            let max_h = clamped_h.saturating_sub(clamped_y as u32).max(1);
            self.usable_x = clamped_x;
            self.usable_y = clamped_y;
            self.usable_width = self.usable_width.clamp(1, max_w);
            self.usable_height = self.usable_height.clamp(1, max_h);
        }

        self.output_width = clamped_w;
        self.output_height = clamped_h;

        let new_profile = AspectProfile::from_dimensions(clamped_w, clamped_h);
        for ws in self.workspaces.values_mut() {
            if ws.layout.tiles().is_empty() {
                ws.layout = Layout::new(new_profile);
            } else if let Ok(migrated) = Layout::from_tiles(new_profile, ws.layout.tiles().to_vec())
            {
                ws.layout = migrated;
            }
        }

        self.all_window_commits()
    }

    /// Updates the usable pixel area (e.g., when a layer-shell bar reserves exclusive space)
    /// and returns immediate instant-snap geometry commits for all managed windows.
    pub fn set_usable_area(
        &mut self,
        usable_x: i32,
        usable_y: i32,
        usable_w: u32,
        usable_h: u32,
    ) -> Vec<(TileId, u32, PixelRect)> {
        self.usable_x = usable_x;
        self.usable_y = usable_y;
        self.usable_width = usable_w;
        self.usable_height = usable_h;

        self.all_window_commits()
    }

    fn all_window_commits(&self) -> Vec<(TileId, u32, PixelRect)> {
        let mut commits = Vec::new();
        for (&ws_idx, ws) in &self.workspaces {
            for tile in ws.layout.tiles() {
                let rect = match self.windows.get(&tile.id).map(|w| w.mode) {
                    Some(WindowMode::Fullscreen { .. }) => self.full_output_rect(),
                    _ => self.rect_to_pixels(&ws.layout, tile.rect),
                };
                commits.push((tile.id, ws_idx, rect));
            }
            for fw in &ws.floating {
                let rect = match self.windows.get(&fw.id).map(|w| w.mode) {
                    Some(WindowMode::Fullscreen { .. }) => self.full_output_rect(),
                    _ => fw.rect,
                };
                commits.push((fw.id, ws_idx, rect));
            }
        }
        commits
    }

    /// Switches to 1-based workspace `index` (allocating intermediate workspaces if needed)
    /// and returns immediate geometry commits for all windows on that workspace.
    pub fn switch_workspace(
        &mut self,
        index: u32,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        if index == 0 {
            return Err(BridgeError::InvalidWorkspace(0));
        }
        self.ensure_workspace(index);
        self.active_workspace = index;
        Ok(self.workspace_commits(index))
    }

    /// Explicitly sets fullscreen state for `id`.
    ///
    /// Entering fullscreen covers `(0, 0, output_width, output_height)`.
    /// Exiting fullscreen restores the saved tiled or floating geometry immediately.
    pub fn set_fullscreen(
        &mut self,
        id: TileId,
        fullscreen: bool,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let Some(record) = self.windows.get(&id).cloned() else {
            return Err(BridgeError::WindowNotFound(id.0));
        };

        if fullscreen {
            let saved = match record.mode {
                WindowMode::Fullscreen { restore } => restore,
                WindowMode::Tiled => SavedMode::Tiled,
                WindowMode::Floating(rect) => SavedMode::Floating(rect),
            };
            if let Some(entry) = self.windows.get_mut(&id) {
                entry.mode = WindowMode::Fullscreen { restore: saved };
            }
            Ok(vec![(id, record.workspace, self.full_output_rect())])
        } else {
            let restored_mode = match record.mode {
                WindowMode::Fullscreen { restore } => match restore {
                    SavedMode::Tiled => WindowMode::Tiled,
                    SavedMode::Floating(rect) => WindowMode::Floating(rect),
                },
                other => other,
            };
            if let Some(entry) = self.windows.get_mut(&id) {
                entry.mode = restored_mode;
            }
            let rect = self
                .window_rect(id)
                .ok_or(BridgeError::WindowNotFound(id.0))?;
            Ok(vec![(id, record.workspace, rect)])
        }
    }

    /// Toggles fullscreen for `id`.
    pub fn toggle_fullscreen(
        &mut self,
        id: TileId,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let Some(record) = self.windows.get(&id) else {
            return Err(BridgeError::WindowNotFound(id.0));
        };
        let currently_fullscreen = matches!(record.mode, WindowMode::Fullscreen { .. });
        self.set_fullscreen(id, !currently_fullscreen)
    }

    /// Toggles fullscreen for the focused window on the active workspace.
    pub fn toggle_fullscreen_active(
        &mut self,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        self.toggle_fullscreen(id)
    }

    /// Toggles `id` between tiled and floating modes with immediate geometry commit.
    pub fn toggle_floating(
        &mut self,
        id: TileId,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let Some(record) = self.windows.get(&id).cloned() else {
            return Err(BridgeError::WindowNotFound(id.0));
        };

        let effective_mode = match record.mode {
            WindowMode::Fullscreen { restore } => match restore {
                SavedMode::Tiled => WindowMode::Tiled,
                SavedMode::Floating(rect) => WindowMode::Floating(rect),
            },
            other => other,
        };

        match effective_mode {
            WindowMode::Tiled => {
                let ws_idx = record.workspace;
                let ws = self
                    .workspaces
                    .get_mut(&ws_idx)
                    .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
                let tile_rect = ws
                    .layout
                    .tile(id)
                    .ok_or(BridgeError::Layout(LayoutError::TileNotFound(id)))?
                    .rect;
                let pixel_rect = lattice_to_pixels(
                    tile_rect,
                    ws.layout.cols(),
                    ws.layout.rows(),
                    self.usable_x,
                    self.usable_y,
                    self.usable_width,
                    self.usable_height,
                );
                ws.layout = ws.layout.remove(id)?;
                ws.floating.push(FloatingWindow {
                    id,
                    rect: pixel_rect,
                    group: None,
                });
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.mode = WindowMode::Floating(pixel_rect);
                }
                Ok(vec![(id, ws_idx, pixel_rect)])
            }
            WindowMode::Floating(_) => {
                let ws_idx = record.workspace;
                let ws = self
                    .workspaces
                    .get_mut(&ws_idx)
                    .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
                let (next_layout, moves) = ws.layout.place(id)?;
                ws.layout = next_layout;
                ws.floating.retain(|w| w.id != id);
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.mode = WindowMode::Tiled;
                }
                Ok(self.commits_from_moves(ws_idx, &moves))
            }
            WindowMode::Fullscreen { .. } => unreachable!(),
        }
    }

    /// Toggles floating mode for the focused window on the active workspace.
    pub fn toggle_floating_active(&mut self) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        self.toggle_floating(id)
    }

    /// Resizes the active tiled window's `edge` in `direction` via Slippery Tiles.
    pub fn resize_active(
        &mut self,
        edge: Edge,
        direction: Direction,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        let ws_idx = self.active_workspace;
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let (next_layout, moves) = ws.layout.resize(id, edge, direction)?;
        ws.layout = next_layout;
        Ok(self.commits_from_moves(ws_idx, &moves))
    }

    /// Moves the active tiled window in `direction` via Slippery Tiles slot-jump.
    pub fn move_active(
        &mut self,
        direction: Direction,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        let ws_idx = self.active_workspace;
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let (next_layout, moves) = ws.layout.move_tile(id, direction)?;
        ws.layout = next_layout;
        Ok(self.commits_from_moves(ws_idx, &moves))
    }

    /// Edge-jumps the active tiled window in `direction` until blocked.
    pub fn edge_jump_active(
        &mut self,
        direction: Direction,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        let ws_idx = self.active_workspace;
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let (next_layout, moves) = ws.layout.edge_jump(id, direction)?;
        ws.layout = next_layout;
        Ok(self.commits_from_moves(ws_idx, &moves))
    }

    /// Applies a full-height [`ZonePreset`] to the tiled windows on the active workspace.
    pub fn apply_zone_preset(
        &mut self,
        preset: ZonePreset,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let ws_idx = self.active_workspace;
        let profile = self.aspect_profile();
        let zone_rects = preset.rects();

        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let existing_ids: Vec<TileId> = ws.layout.tiles().iter().map(|t| t.id).collect();
        if existing_ids.is_empty() {
            return Ok(Vec::new());
        }

        let assigned: Vec<Tile> = existing_ids
            .iter()
            .zip(zone_rects.iter())
            .map(|(&id, &rect)| Tile {
                id,
                rect,
                group: None,
            })
            .collect();
        let next_layout = Layout::from_tiles(profile, assigned)?;
        ws.layout = next_layout;

        let overflow_ids: Vec<TileId> = existing_ids.into_iter().skip(zone_rects.len()).collect();
        let mut commits = self.workspace_commits(ws_idx);
        for overflow_id in overflow_ids {
            let centered = self.centered_floating_rect();
            if let Some(ws) = self.workspaces.get_mut(&ws_idx) {
                ws.floating.push(FloatingWindow {
                    id: overflow_id,
                    rect: centered,
                    group: None,
                });
            }
            if let Some(entry) = self.windows.get_mut(&overflow_id) {
                entry.mode = WindowMode::Floating(centered);
            }
            commits.push((overflow_id, ws_idx, centered));
        }

        Ok(commits)
    }

    /// Updates a floating window's pixel geometry directly, clamping width and height to `>= 1`.
    pub fn set_floating_rect(
        &mut self,
        id: TileId,
        rect: PixelRect,
    ) -> Result<PixelRect, BridgeError> {
        let record = self
            .windows
            .get(&id)
            .ok_or(BridgeError::WindowNotFound(id.0))?;
        if !matches!(record.mode, WindowMode::Floating(_)) {
            return Err(BridgeError::NotFloating(id.0));
        }
        let ws_idx = record.workspace;
        let clamped = PixelRect {
            x: rect.x,
            y: rect.y,
            width: rect.width.max(1),
            height: rect.height.max(1),
        };
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        if let Some(fw) = ws.floating.iter_mut().find(|w| w.id == id) {
            fw.rect = clamped;
        }
        if let Some(entry) = self.windows.get_mut(&id) {
            entry.mode = WindowMode::Floating(clamped);
        }
        Ok(clamped)
    }

    /// Snaps a dragged floating window using Sticky Tiles magnetic targets and updates its geometry.
    pub fn snap_floating_drag(
        &mut self,
        id: TileId,
        proposed: PixelRect,
        threshold_px: u32,
        mode: SnapMode,
    ) -> Result<PixelRect, BridgeError> {
        let record = self
            .windows
            .get(&id)
            .ok_or(BridgeError::WindowNotFound(id.0))?;
        if !matches!(record.mode, WindowMode::Floating(_)) {
            return Err(BridgeError::NotFloating(id.0));
        }
        let ws_idx = record.workspace;
        let usable = self.usable_area();

        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;

        let mut other_rects: Vec<PixelRect> = ws
            .layout
            .tiles()
            .iter()
            .map(|t| {
                lattice_to_pixels(
                    t.rect,
                    ws.layout.cols(),
                    ws.layout.rows(),
                    usable.x,
                    usable.y,
                    usable.width,
                    usable.height,
                )
            })
            .collect();
        other_rects.extend(ws.floating.iter().filter(|w| w.id != id).map(|w| w.rect));

        let targets = SnapTargets::with_lattice_lines(
            usable,
            ws.layout.cols(),
            ws.layout.rows(),
            other_rects,
        );
        let snapped = snap(proposed, &targets, threshold_px, mode);

        if let Some(fw) = ws.floating.iter_mut().find(|w| w.id == id) {
            fw.rect = snapped;
        }
        if let Some(entry) = self.windows.get_mut(&id) {
            entry.mode = WindowMode::Floating(snapped);
        }
        Ok(snapped)
    }

    /// Bonds two touching floating windows on the same workspace into a shared Sticky Tiles group.
    pub fn bond_floating(&mut self, a: TileId, b: TileId, group: GroupId) -> bool {
        let Some(ws_a) = self.window_workspace(a) else {
            return false;
        };
        let Some(ws_b) = self.window_workspace(b) else {
            return false;
        };
        if ws_a != ws_b {
            return false;
        }
        self.workspaces
            .get_mut(&ws_a)
            .is_some_and(|ws| bond_touching(&mut ws.floating, a, b, group))
    }

    /// Resizes a floating window's `edge` by `delta_px`, moving any coupled `EdgeBond` neighbors
    /// atomically and returning immediate pixel commits.
    pub fn resize_floating_seam(
        &mut self,
        id: TileId,
        edge: Edge,
        delta_px: i32,
        min_size: (u32, u32),
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let record = self
            .windows
            .get(&id)
            .ok_or(BridgeError::WindowNotFound(id.0))?;
        if !matches!(record.mode, WindowMode::Floating(_)) {
            return Err(BridgeError::NotFloating(id.0));
        }
        let ws_idx = record.workspace;
        let usable = self.usable_area();

        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let updated =
            tiler_resize_floating_seam(&ws.floating, id, edge, delta_px, min_size, usable)?;
        let mut commits = Vec::new();
        for (before, after) in ws.floating.iter().zip(updated.iter()) {
            if before.rect != after.rect {
                commits.push((after.id, ws_idx, after.rect));
            }
        }
        ws.floating = updated;
        for &(win_id, _, rect) in &commits {
            if let Some(entry) = self.windows.get_mut(&win_id) {
                entry.mode = WindowMode::Floating(rect);
            }
        }
        Ok(commits)
    }

    fn ensure_workspace(&mut self, index: u32) {
        let profile = self.aspect_profile();
        let target = index.max(1);
        for idx in 1..=target {
            self.workspaces
                .entry(idx)
                .or_insert_with(|| WorkspaceState::new(profile));
        }
    }

    fn rect_to_pixels(&self, layout: &Layout, rect: Rect) -> PixelRect {
        lattice_to_pixels(
            rect,
            layout.cols(),
            layout.rows(),
            self.usable_x,
            self.usable_y,
            self.usable_width,
            self.usable_height,
        )
    }

    fn try_place_explicit(
        &mut self,
        ws_idx: u32,
        id: TileId,
        rect: Rect,
        app_id: &str,
    ) -> Option<Vec<(TileId, u32, PixelRect)>> {
        let profile = self.aspect_profile();
        let ws = self.workspaces.get_mut(&ws_idx)?;
        let mut tiles = ws.layout.tiles().to_vec();
        tiles.push(Tile {
            id,
            rect,
            group: None,
        });
        let next_layout = Layout::from_tiles(profile, tiles).ok()?;
        let pixel_rect = lattice_to_pixels(
            rect,
            next_layout.cols(),
            next_layout.rows(),
            self.usable_x,
            self.usable_y,
            self.usable_width,
            self.usable_height,
        );
        ws.layout = next_layout;
        ws.focused = Some(id);
        self.windows.insert(
            id,
            WindowRecord {
                app_id: app_id.to_string(),
                workspace: ws_idx,
                mode: WindowMode::Tiled,
            },
        );
        Some(vec![(id, ws_idx, pixel_rect)])
    }

    fn try_place_on_workspace(
        &mut self,
        ws_idx: u32,
        id: TileId,
        app_id: &str,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, LayoutError> {
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(LayoutError::Blocked)?;
        let (next_layout, moves) = ws.layout.place(id)?;
        ws.layout = next_layout;
        ws.focused = Some(id);
        self.windows.insert(
            id,
            WindowRecord {
                app_id: app_id.to_string(),
                workspace: ws_idx,
                mode: WindowMode::Tiled,
            },
        );
        Ok(self.commits_from_moves(ws_idx, &moves))
    }

    fn handle_overflow(
        &mut self,
        preferred_ws: u32,
        id: TileId,
        app_id: &str,
    ) -> Vec<(TileId, u32, PixelRect)> {
        match self.overflow_policy {
            OverflowPolicy::NextWorkspace => {
                let existing: Vec<u32> = self.workspaces.keys().copied().collect();
                for ws_idx in existing {
                    if ws_idx == preferred_ws {
                        continue;
                    }
                    if let Ok(commits) = self.try_place_on_workspace(ws_idx, id, app_id) {
                        return commits;
                    }
                }
                let spare_ws = self.workspace_count() + 1;
                self.ensure_workspace(spare_ws);
                self.try_place_on_workspace(spare_ws, id, app_id)
                    .unwrap_or_default()
            }
            OverflowPolicy::FloatWindow => {
                let centered = self.centered_floating_rect();
                if let Some(ws) = self.workspaces.get_mut(&preferred_ws) {
                    ws.floating.push(FloatingWindow {
                        id,
                        rect: centered,
                        group: None,
                    });
                    ws.focused = Some(id);
                }
                self.windows.insert(
                    id,
                    WindowRecord {
                        app_id: app_id.to_string(),
                        workspace: preferred_ws,
                        mode: WindowMode::Floating(centered),
                    },
                );
                vec![(id, preferred_ws, centered)]
            }
        }
    }

    fn centered_floating_rect(&self) -> PixelRect {
        let profile = self.aspect_profile();
        let default_px = lattice_to_pixels(
            profile.default_rect(),
            profile.cols(),
            profile.rows(),
            self.usable_x,
            self.usable_y,
            self.usable_width,
            self.usable_height,
        );
        let width = default_px.width.min(self.usable_width);
        let height = default_px.height.min(self.usable_height);
        let x = self.usable_x + ((self.usable_width.saturating_sub(width)) / 2) as i32;
        let y = self.usable_y + ((self.usable_height.saturating_sub(height)) / 2) as i32;
        PixelRect {
            x,
            y,
            width,
            height,
        }
    }

    fn commits_from_moves(&self, ws_idx: u32, moves: &[Move]) -> Vec<(TileId, u32, PixelRect)> {
        let Some(ws) = self.workspaces.get(&ws_idx) else {
            return Vec::new();
        };
        let mut final_rects: BTreeMap<TileId, Rect> = BTreeMap::new();
        for mv in moves {
            final_rects.insert(mv.tile, mv.to);
        }
        final_rects
            .into_iter()
            .map(|(tile_id, rect)| {
                let px = match self.windows.get(&tile_id).map(|w| w.mode) {
                    Some(WindowMode::Fullscreen { .. }) => self.full_output_rect(),
                    _ => self.rect_to_pixels(&ws.layout, rect),
                };
                (tile_id, ws_idx, px)
            })
            .collect()
    }

    fn workspace_commits(&self, ws_idx: u32) -> Vec<(TileId, u32, PixelRect)> {
        let Some(ws) = self.workspaces.get(&ws_idx) else {
            return Vec::new();
        };
        let mut commits = Vec::new();
        for tile in ws.layout.tiles() {
            let px = match self.windows.get(&tile.id).map(|w| w.mode) {
                Some(WindowMode::Fullscreen { .. }) => self.full_output_rect(),
                _ => self.rect_to_pixels(&ws.layout, tile.rect),
            };
            commits.push((tile.id, ws_idx, px));
        }
        for fw in &ws.floating {
            let px = match self.windows.get(&fw.id).map(|w| w.mode) {
                Some(WindowMode::Fullscreen { .. }) => self.full_output_rect(),
                _ => fw.rect,
            };
            commits.push((fw.id, ws_idx, px));
        }
        commits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lone_window_not_fullscreen_and_overflow_creates_spare_workspace() {
        let mut set = WorkspaceSet::default();

        // Lone window on 5120x1440 must land at top-left 3x3 (1280x720), never fullscreen.
        let commits = set.map_window(TileId(1), "org.example.Terminal", Some("shell"));
        assert_eq!(
            commits,
            vec![(
                TileId(1),
                1,
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 1280,
                    height: 720,
                }
            )]
        );
        assert_eq!(set.window_mode(TileId(1)), Some(WindowMode::Tiled));

        // Explicit fullscreen covers full 5120x1440 output; exiting restores (0, 0, 1280, 720).
        let fs_on = set
            .toggle_fullscreen(TileId(1))
            .expect("toggle_fullscreen on failed");
        assert_eq!(
            fs_on,
            vec![(
                TileId(1),
                1,
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 5120,
                    height: 1440,
                }
            )]
        );
        let fs_off = set
            .toggle_fullscreen(TileId(1))
            .expect("toggle_fullscreen off failed");
        assert_eq!(
            fs_off,
            vec![(
                TileId(1),
                1,
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 1280,
                    height: 720,
                }
            )]
        );

        // Fill workspace 1 to capacity and verify the next mapped window overflows to workspace 2.
        let mut overflowed_ws = None;
        for next_id in 2u64..34 {
            let mapped = set.map_window(TileId(next_id), "org.example.App", None);
            assert_eq!(mapped.len(), 1);
            let (_, ws, _) = mapped[0];
            if ws == 2 {
                overflowed_ws = Some((TileId(next_id), ws));
                break;
            }
        }
        assert!(
            overflowed_ws.is_some(),
            "expected workspace 1 to reach capacity and overflow to workspace 2"
        );
        assert_eq!(set.workspace_count(), 2);
    }

    #[test]
    fn overflow_float_policy_centers_window() {
        let mut set = WorkspaceSet::new(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            OverflowPolicy::FloatWindow,
            Vec::new(),
        );
        let mut floated = None;
        for id in 1u64..=32 {
            let mapped = set.map_window(TileId(id), "org.example.App", None);
            assert_eq!(mapped.len(), 1);
            if matches!(set.window_mode(TileId(id)), Some(WindowMode::Floating(_))) {
                floated = Some(mapped[0]);
                break;
            }
        }
        let (_, ws, rect) = floated.expect("expected overflow window to float");
        assert_eq!(ws, 1);
        assert_eq!(
            rect,
            PixelRect {
                x: 1920,
                y: 360,
                width: 1280,
                height: 720,
            }
        );
    }

    #[test]
    fn set_output_dimensions_app_id_and_focus_helpers() {
        let mut set = WorkspaceSet::default();
        assert_eq!(set.output_dimensions(), (5120, 1440));

        set.map_window(TileId(1), "org.example.One", None);
        set.map_window(TileId(2), "org.example.Two", None);
        set.toggle_fullscreen(TileId(1))
            .expect("toggle_fullscreen failed");

        // Allocate empty workspace 2, then return to workspace 1.
        set.switch_workspace(2).expect("switch_workspace(2) failed");
        set.switch_workspace(1).expect("switch_workspace(1) failed");
        assert_eq!(set.focused_window(), Some(TileId(2)));

        let commits = set.set_output_dimensions(1920, 1080);
        assert_eq!(set.output_dimensions(), (1920, 1080));
        assert_eq!(
            set.usable_area(),
            PixelRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }
        );
        assert_eq!(set.aspect_profile(), AspectProfile::Standard16x9);

        let fs_commit = commits
            .iter()
            .find(|(id, _, _)| *id == TileId(1))
            .copied()
            .expect("missing fullscreen commit for TileId(1)");
        assert_eq!(
            fs_commit,
            (
                TileId(1),
                1,
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                }
            )
        );

        let ws2 = set.workspaces.get(&2).expect("workspace 2 missing");
        assert_eq!(ws2.layout.cols(), 6);
        assert_eq!(ws2.layout.rows(), 6);

        assert!(set.set_window_app_id(TileId(1), "org.example.Renamed"));
        assert_eq!(set.window_app_id(TileId(1)), Some("org.example.Renamed"));
        assert!(!set.set_window_app_id(TileId(1), "org.example.Renamed"));
        assert!(!set.set_window_app_id(TileId(999), "org.example.Missing"));

        assert!(set.focus_window(TileId(1)));
        assert_eq!(set.focused_window(), Some(TileId(1)));
        assert!(!set.focus_window(TileId(1)));
        assert!(!set.focus_window(TileId(999)));
    }

    #[test]
    fn set_floating_rect_clamps_dimensions_and_rejects_non_floating() {
        let mut set = WorkspaceSet::default();
        let id = TileId(1);
        set.map_window(id, "org.example.Float", None);

        assert_eq!(
            set.set_floating_rect(
                id,
                PixelRect {
                    x: 10,
                    y: 20,
                    width: 300,
                    height: 200,
                },
            ),
            Err(BridgeError::NotFloating(id.0))
        );
        assert_eq!(
            set.set_floating_rect(
                TileId(999),
                PixelRect {
                    x: 10,
                    y: 20,
                    width: 300,
                    height: 200,
                },
            ),
            Err(BridgeError::WindowNotFound(999))
        );

        set.toggle_floating(id).expect("toggle_floating failed");
        let committed = set
            .set_floating_rect(
                id,
                PixelRect {
                    x: 120,
                    y: 140,
                    width: 0,
                    height: 0,
                },
            )
            .expect("set_floating_rect failed");
        let expected = PixelRect {
            x: 120,
            y: 140,
            width: 1,
            height: 1,
        };
        assert_eq!(committed, expected);
        assert_eq!(set.window_rect(id), Some(expected));

        set.switch_workspace(2).expect("switch_workspace(2) failed");
        set.switch_workspace(1).expect("switch_workspace(1) failed");
        assert_eq!(set.window_rect(id), Some(expected));
    }
}
