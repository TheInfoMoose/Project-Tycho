use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tycho_tiler::{
    bond_touching, lattice_to_pixels, resize_floating_seam as tiler_resize_floating_seam,
    resolve_startup, snap, unbond, AspectProfile, Direction, Edge, FloatingWindow, GroupId, Layout,
    LayoutError, Move, PixelRect, Rect, SnapMode, SnapTargets, StartupRule, Tile, TileId,
    ZonePreset,
};

/// Default logical output width (`32:9` super-ultrawide primary target).
pub const DEFAULT_OUTPUT_WIDTH: u32 = 5120;
/// Default logical output height (`32:9` super-ultrawide primary target).
pub const DEFAULT_OUTPUT_HEIGHT: u32 = 1440;
/// Deterministic pixel step used when resizing floating windows via keyboard/IPC.
pub const FLOATING_RESIZE_STEP_PX: i32 = 64;
/// Minimum floating window dimensions `(width, height)` enforced during seam resize.
pub const FLOATING_MIN_SIZE_PX: (u32, u32) = (128, 96);

/// Maps `(edge, direction)` to a signed pixel delta in top-left Y-down coordinates
/// for keyboard/IPC floating seam resizing.
pub const fn floating_resize_delta(edge: Edge, direction: Direction) -> Option<i32> {
    match (edge, direction) {
        (Edge::Left, Direction::Left) => Some(-FLOATING_RESIZE_STEP_PX),
        (Edge::Left, Direction::Right) => Some(FLOATING_RESIZE_STEP_PX),
        (Edge::Right, Direction::Right) => Some(FLOATING_RESIZE_STEP_PX),
        (Edge::Right, Direction::Left) => Some(-FLOATING_RESIZE_STEP_PX),
        (Edge::Top, Direction::Up) => Some(-FLOATING_RESIZE_STEP_PX),
        (Edge::Top, Direction::Down) => Some(FLOATING_RESIZE_STEP_PX),
        (Edge::Bottom, Direction::Down) => Some(FLOATING_RESIZE_STEP_PX),
        (Edge::Bottom, Direction::Up) => Some(-FLOATING_RESIZE_STEP_PX),
        _ => None,
    }
}

fn rects_share_collinear_seam(a: PixelRect, b: PixelRect) -> bool {
    let a_left = i64::from(a.x);
    let a_right = a_left + i64::from(a.width);
    let a_top = i64::from(a.y);
    let a_bottom = a_top + i64::from(a.height);

    let b_left = i64::from(b.x);
    let b_right = b_left + i64::from(b.width);
    let b_top = i64::from(b.y);
    let b_bottom = b_top + i64::from(b.height);

    let vertical_seam =
        (a_right == b_left || a_left == b_right) && a_top < b_bottom && b_top < a_bottom;
    let horizontal_seam =
        (a_bottom == b_top || a_top == b_bottom) && a_left < b_right && b_left < a_right;

    vertical_seam || horizontal_seam
}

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
    #[error("window {0} is fullscreen")]
    WindowFullscreen(u64),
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
    output_x: i32,
    output_y: i32,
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
    next_group_id: u64,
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
            output_x: 0,
            output_y: 0,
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
            next_group_id: 1,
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

    /// Returns the logical output origin `(x, y)`.
    pub const fn output_origin(&self) -> (i32, i32) {
        (self.output_x, self.output_y)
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

    /// Returns the full output rectangle `(output_x, output_y, output_width, output_height)`.
    pub const fn full_output_rect(&self) -> PixelRect {
        PixelRect {
            x: self.output_x,
            y: self.output_y,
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
            let _ = unbond(&mut ws.floating, id);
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

    /// Updates the logical output origin and dimensions, adjusts the usable area,
    /// migrates compatible workspace lattices to the new [`AspectProfile`], translates
    /// and clamps floating windows into the new usable area, and returns immediate
    /// geometry commits for all managed windows.
    pub fn set_output_rect(
        &mut self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let clamped_w = width.max(1);
        let clamped_h = height.max(1);
        let old_usable_x = self.usable_x;
        let old_usable_y = self.usable_y;

        if (
            self.usable_x,
            self.usable_y,
            self.usable_width,
            self.usable_height,
        ) == (
            self.output_x,
            self.output_y,
            self.output_width,
            self.output_height,
        ) {
            self.usable_x = x;
            self.usable_y = y;
            self.usable_width = clamped_w;
            self.usable_height = clamped_h;
        } else {
            let max_rel_x = i32::try_from(clamped_w.saturating_sub(1)).unwrap_or(i32::MAX);
            let max_rel_y = i32::try_from(clamped_h.saturating_sub(1)).unwrap_or(i32::MAX);
            let rel_x = self.usable_x.saturating_sub(self.output_x);
            let rel_y = self.usable_y.saturating_sub(self.output_y);
            let clamped_rel_x = rel_x.clamp(0, max_rel_x);
            let clamped_rel_y = rel_y.clamp(0, max_rel_y);
            let max_w = clamped_w.saturating_sub(clamped_rel_x as u32).max(1);
            let max_h = clamped_h.saturating_sub(clamped_rel_y as u32).max(1);
            self.usable_x = x.saturating_add(clamped_rel_x);
            self.usable_y = y.saturating_add(clamped_rel_y);
            self.usable_width = self.usable_width.clamp(1, max_w);
            self.usable_height = self.usable_height.clamp(1, max_h);
        }

        self.output_x = x;
        self.output_y = y;
        self.output_width = clamped_w;
        self.output_height = clamped_h;

        let new_profile = AspectProfile::from_dimensions(clamped_w, clamped_h);
        let dx = self.usable_x.saturating_sub(old_usable_x);
        let dy = self.usable_y.saturating_sub(old_usable_y);
        let usable_x = self.usable_x;
        let usable_y = self.usable_y;
        let usable_w = self.usable_width.max(1);
        let usable_h = self.usable_height.max(1);
        let clamp_floating = |rect: PixelRect| -> PixelRect {
            let w = rect.width.max(1).min(usable_w);
            let h = rect.height.max(1).min(usable_h);
            let max_x = usable_x
                .saturating_add(i32::try_from(usable_w.saturating_sub(w)).unwrap_or(i32::MAX));
            let max_y = usable_y
                .saturating_add(i32::try_from(usable_h.saturating_sub(h)).unwrap_or(i32::MAX));
            PixelRect {
                x: rect.x.clamp(usable_x, max_x),
                y: rect.y.clamp(usable_y, max_y),
                width: w,
                height: h,
            }
        };

        let mut updated_floating = Vec::new();
        for ws in self.workspaces.values_mut() {
            if ws.layout.tiles().is_empty() {
                ws.layout = Layout::new(new_profile);
            } else if let Ok(migrated) = Layout::from_tiles(new_profile, ws.layout.tiles().to_vec())
            {
                ws.layout = migrated;
            }
            for fw in &mut ws.floating {
                let translated = PixelRect {
                    x: fw.rect.x.saturating_add(dx),
                    y: fw.rect.y.saturating_add(dy),
                    width: fw.rect.width,
                    height: fw.rect.height,
                };
                fw.rect = clamp_floating(translated);
                updated_floating.push((fw.id, fw.rect));
            }
        }
        for (id, rect) in updated_floating {
            if let Some(entry) = self.windows.get_mut(&id) {
                entry.mode = match entry.mode {
                    WindowMode::Floating(_) => WindowMode::Floating(rect),
                    WindowMode::Fullscreen {
                        restore: SavedMode::Floating(_),
                    } => WindowMode::Fullscreen {
                        restore: SavedMode::Floating(rect),
                    },
                    other => other,
                };
            }
        }

        self.all_window_commits()
    }

    /// Updates the logical output dimensions while preserving the current output origin,
    /// adjusts the usable area, migrates compatible workspace lattices to the new
    /// [`AspectProfile`], and returns immediate geometry commits for all managed windows.
    pub fn set_output_dimensions(
        &mut self,
        width: u32,
        height: u32,
    ) -> Vec<(TileId, u32, PixelRect)> {
        self.set_output_rect(self.output_x, self.output_y, width, height)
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
                let _ = unbond(&mut ws.floating, id);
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

    /// Resizes the active window's `edge` in `direction` (Slippery Tiles for tiled
    /// windows; `64 px` Sticky Tiles seam resize for floating windows).
    pub fn resize_active(
        &mut self,
        edge: Edge,
        direction: Direction,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        match self.window_mode(id) {
            Some(WindowMode::Fullscreen { .. }) => return Err(BridgeError::WindowFullscreen(id.0)),
            Some(WindowMode::Floating(_)) => {
                let delta_px = floating_resize_delta(edge, direction)
                    .ok_or(BridgeError::Layout(LayoutError::Blocked))?;
                return self.resize_floating_seam(id, edge, delta_px, FLOATING_MIN_SIZE_PX);
            }
            _ => {}
        }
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
        if matches!(self.window_mode(id), Some(WindowMode::Fullscreen { .. })) {
            return Err(BridgeError::WindowFullscreen(id.0));
        }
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
        if matches!(self.window_mode(id), Some(WindowMode::Fullscreen { .. })) {
            return Err(BridgeError::WindowFullscreen(id.0));
        }
        let ws_idx = self.active_workspace;
        let ws = self
            .workspaces
            .get_mut(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let (next_layout, moves) = ws.layout.edge_jump(id, direction)?;
        ws.layout = next_layout;
        Ok(self.commits_from_moves(ws_idx, &moves))
    }

    /// Cycles focus across the active workspace's windows (tiled windows in reading
    /// order followed by floating windows in deterministic order).
    pub fn focus_next(&mut self, reverse: bool) -> Option<TileId> {
        let ws = self.workspaces.get_mut(&self.active_workspace)?;
        if ws.floating.is_empty() {
            let next = ws.layout.focus_next(ws.focused, reverse);
            ws.focused = next;
            return next;
        }

        let mut tiled: Vec<&Tile> = ws.layout.tiles().iter().collect();
        tiled.sort_by_key(|t| (std::cmp::Reverse(t.rect.y1), t.rect.x0, t.id));

        let mut ordered: Vec<TileId> = tiled.into_iter().map(|t| t.id).collect();
        ordered.extend(ws.floating.iter().map(|fw| fw.id));

        if ordered.is_empty() {
            ws.focused = None;
            return None;
        }

        let pos = ws
            .focused
            .and_then(|id| ordered.iter().position(|&tid| tid == id));
        let next_idx = match pos {
            None => {
                if reverse {
                    ordered.len() - 1
                } else {
                    0
                }
            }
            Some(idx) => {
                if reverse {
                    if idx == 0 {
                        ordered.len() - 1
                    } else {
                        idx - 1
                    }
                } else {
                    (idx + 1) % ordered.len()
                }
            }
        };

        let next = ordered[next_idx];
        ws.focused = Some(next);
        Some(next)
    }

    /// Resolves directional focus from the active focused window (`Layout::focus_direction`
    /// for tiled windows; pixel-center directional nearest-neighbor across active-workspace
    /// windows when floating).
    pub fn focus_direction(&mut self, direction: Direction) -> Result<Option<TileId>, BridgeError> {
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        let ws_idx = self.active_workspace;

        let is_in_layout = self
            .workspaces
            .get(&ws_idx)
            .is_some_and(|ws| ws.layout.tile(id).is_some());

        if is_in_layout {
            let ws = self
                .workspaces
                .get_mut(&ws_idx)
                .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
            let next = ws.layout.focus_direction(id, direction)?;
            if let Some(next_id) = next {
                ws.focused = Some(next_id);
            }
            return Ok(next);
        }

        let ws = self
            .workspaces
            .get(&ws_idx)
            .ok_or(BridgeError::InvalidWorkspace(ws_idx))?;
        let mut rects: Vec<(TileId, PixelRect)> = ws
            .layout
            .tiles()
            .iter()
            .map(|t| (t.id, self.rect_to_pixels(&ws.layout, t.rect)))
            .collect();
        rects.extend(ws.floating.iter().map(|fw| (fw.id, fw.rect)));

        let Some(&(_, from_rect)) = rects.iter().find(|&&(tid, _)| tid == id) else {
            return Err(BridgeError::WindowNotFound(id.0));
        };

        let a_cx = i64::from(from_rect.x) * 2 + i64::from(from_rect.width);
        let a_cy = i64::from(from_rect.y) * 2 + i64::from(from_rect.height);

        let best = rects
            .iter()
            .filter(|&&(tid, _)| tid != id)
            .filter_map(|&(tid, rect)| {
                let c_cx = i64::from(rect.x) * 2 + i64::from(rect.width);
                let c_cy = i64::from(rect.y) * 2 + i64::from(rect.height);
                let (primary, orth) = match direction {
                    Direction::Right if c_cx > a_cx => (c_cx - a_cx, (c_cy - a_cy).abs()),
                    Direction::Left if c_cx < a_cx => (a_cx - c_cx, (c_cy - a_cy).abs()),
                    Direction::Up if c_cy < a_cy => (a_cy - c_cy, (c_cx - a_cx).abs()),
                    Direction::Down if c_cy > a_cy => (c_cy - a_cy, (c_cx - a_cx).abs()),
                    _ => return None,
                };
                let dist_sq = primary
                    .saturating_mul(primary)
                    .saturating_add(orth.saturating_mul(orth));
                Some(((dist_sq, primary, orth, tid), tid))
            })
            .min_by_key(|&(rank, _)| rank)
            .map(|(_, tid)| tid);

        if let Some(next_id) = best {
            if let Some(ws_mut) = self.workspaces.get_mut(&ws_idx) {
                ws_mut.focused = Some(next_id);
            }
        }
        Ok(best)
    }

    /// Moves `id` to 1-based workspace `target_ws` without switching `active_workspace`,
    /// preserving its presentation mode (falling back to centered floating if tiled
    /// placement returns `NoFit` on the target workspace).
    pub fn move_window_to_workspace(
        &mut self,
        id: TileId,
        target_ws: u32,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        if target_ws == 0 {
            return Err(BridgeError::InvalidWorkspace(0));
        }
        let record = self
            .windows
            .get(&id)
            .cloned()
            .ok_or(BridgeError::WindowNotFound(id.0))?;
        if record.workspace == target_ws {
            return Ok(Vec::new());
        }

        if let Some(src_ws) = self.workspaces.get_mut(&record.workspace) {
            if let Ok(next_layout) = src_ws.layout.remove(id) {
                src_ws.layout = next_layout;
            }
            let _ = unbond(&mut src_ws.floating, id);
            src_ws.floating.retain(|w| w.id != id);
            if src_ws.focused == Some(id) {
                src_ws.focused = src_ws
                    .layout
                    .tiles()
                    .last()
                    .map(|t| t.id)
                    .or_else(|| src_ws.floating.last().map(|w| w.id));
            }
        }

        self.ensure_workspace(target_ws);

        match record.mode {
            WindowMode::Tiled => {
                let place_result = {
                    let dst_ws = self
                        .workspaces
                        .get_mut(&target_ws)
                        .ok_or(BridgeError::InvalidWorkspace(target_ws))?;
                    dst_ws.layout.place(id)
                };
                match place_result {
                    Ok((next_layout, moves)) => {
                        if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                            dst_ws.layout = next_layout;
                            dst_ws.focused = Some(id);
                        }
                        if let Some(entry) = self.windows.get_mut(&id) {
                            entry.workspace = target_ws;
                            entry.mode = WindowMode::Tiled;
                        }
                        Ok(self.commits_from_moves(target_ws, &moves))
                    }
                    Err(LayoutError::NoFit) => {
                        let centered = self.centered_floating_rect();
                        if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                            dst_ws.floating.push(FloatingWindow {
                                id,
                                rect: centered,
                                group: None,
                            });
                            dst_ws.focused = Some(id);
                        }
                        if let Some(entry) = self.windows.get_mut(&id) {
                            entry.workspace = target_ws;
                            entry.mode = WindowMode::Floating(centered);
                        }
                        Ok(vec![(id, target_ws, centered)])
                    }
                    Err(other) => Err(BridgeError::Layout(other)),
                }
            }
            WindowMode::Floating(rect) => {
                let clamped = self.clamp_rect_to_usable(rect);
                if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                    dst_ws.floating.push(FloatingWindow {
                        id,
                        rect: clamped,
                        group: None,
                    });
                    dst_ws.focused = Some(id);
                }
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.workspace = target_ws;
                    entry.mode = WindowMode::Floating(clamped);
                }
                Ok(vec![(id, target_ws, clamped)])
            }
            WindowMode::Fullscreen { restore } => match restore {
                SavedMode::Tiled => {
                    let place_result = {
                        let dst_ws = self
                            .workspaces
                            .get_mut(&target_ws)
                            .ok_or(BridgeError::InvalidWorkspace(target_ws))?;
                        dst_ws.layout.place(id)
                    };
                    match place_result {
                        Ok((next_layout, moves)) => {
                            if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                                dst_ws.layout = next_layout;
                                dst_ws.focused = Some(id);
                            }
                            if let Some(entry) = self.windows.get_mut(&id) {
                                entry.workspace = target_ws;
                                entry.mode = WindowMode::Fullscreen {
                                    restore: SavedMode::Tiled,
                                };
                            }
                            Ok(self.commits_from_moves(target_ws, &moves))
                        }
                        Err(LayoutError::NoFit) => {
                            let centered = self.centered_floating_rect();
                            if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                                dst_ws.floating.push(FloatingWindow {
                                    id,
                                    rect: centered,
                                    group: None,
                                });
                                dst_ws.focused = Some(id);
                            }
                            if let Some(entry) = self.windows.get_mut(&id) {
                                entry.workspace = target_ws;
                                entry.mode = WindowMode::Fullscreen {
                                    restore: SavedMode::Floating(centered),
                                };
                            }
                            Ok(vec![(id, target_ws, self.full_output_rect())])
                        }
                        Err(other) => Err(BridgeError::Layout(other)),
                    }
                }
                SavedMode::Floating(rect) => {
                    let clamped = self.clamp_rect_to_usable(rect);
                    if let Some(dst_ws) = self.workspaces.get_mut(&target_ws) {
                        dst_ws.floating.push(FloatingWindow {
                            id,
                            rect: clamped,
                            group: None,
                        });
                        dst_ws.focused = Some(id);
                    }
                    if let Some(entry) = self.windows.get_mut(&id) {
                        entry.workspace = target_ws;
                        entry.mode = WindowMode::Fullscreen {
                            restore: SavedMode::Floating(clamped),
                        };
                    }
                    Ok(vec![(id, target_ws, self.full_output_rect())])
                }
            },
        }
    }

    /// Moves the focused window on the active workspace to `target_ws` without
    /// switching `active_workspace`.
    pub fn move_active_to_workspace(
        &mut self,
        target_ws: u32,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        if target_ws == 0 {
            return Err(BridgeError::InvalidWorkspace(0));
        }
        let id = self.focused_window().ok_or(BridgeError::NoActiveWindow)?;
        self.move_window_to_workspace(id, target_ws)
    }

    /// Applies a full-height [`ZonePreset`] to the tiled windows on the active workspace.
    pub fn apply_zone_preset(
        &mut self,
        preset: ZonePreset,
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let ws_idx = self.active_workspace;
        let profile = self.aspect_profile();
        let zone_rects = preset.rects_for_profile(profile);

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
                entry.mode = match entry.mode {
                    WindowMode::Fullscreen {
                        restore: SavedMode::Tiled,
                    } => WindowMode::Fullscreen {
                        restore: SavedMode::Floating(centered),
                    },
                    WindowMode::Fullscreen { restore } => WindowMode::Fullscreen { restore },
                    _ => WindowMode::Floating(centered),
                };
            }
        }

        Ok(self.workspace_commits(ws_idx))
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
        let bonded = self
            .workspaces
            .get_mut(&ws_a)
            .is_some_and(|ws| bond_touching(&mut ws.floating, a, b, group));
        if bonded && self.next_group_id <= group.0 {
            self.next_group_id = group.0.saturating_add(1);
        }
        bonded
    }

    /// Removes `id` from its coupled floating `EdgeBond` group via `tycho_tiler::unbond`.
    pub fn unbond_floating(&mut self, id: TileId) -> bool {
        let Some(ws_idx) = self.window_workspace(id) else {
            return false;
        };
        self.workspaces
            .get_mut(&ws_idx)
            .is_some_and(|ws| unbond(&mut ws.floating, id))
    }

    /// Returns the floating windows currently on the active workspace.
    pub fn active_floating_windows(&self) -> &[FloatingWindow] {
        self.workspaces
            .get(&self.active_workspace)
            .map(|ws| ws.floating.as_slice())
            .unwrap_or(&[])
    }

    /// Automatically bonds floating window `id` with any touching floating neighbor(s)
    /// on its workspace using a monotonic [`GroupId`], clearing any stale non-touching
    /// bond on `id` first.
    pub fn auto_bond_floating(&mut self, id: TileId) -> bool {
        let Some(ws_idx) = self.window_workspace(id) else {
            return false;
        };
        if !matches!(self.window_mode(id), Some(WindowMode::Floating(_))) {
            return false;
        }

        let (touching_neighbors, max_existing_group, had_stale_group) = {
            let Some(ws) = self.workspaces.get(&ws_idx) else {
                return false;
            };
            let Some(target) = ws.floating.iter().find(|w| w.id == id) else {
                return false;
            };
            let target_rect = target.rect;
            let target_group = target.group;

            let still_touching_own_group = target_group.is_some_and(|grp| {
                ws.floating.iter().any(|other| {
                    other.id != id
                        && other.group == Some(grp)
                        && rects_share_collinear_seam(target_rect, other.rect)
                })
            });
            let had_stale_group = target_group.is_some() && !still_touching_own_group;

            let neighbors: Vec<TileId> = ws
                .floating
                .iter()
                .filter(|other| {
                    other.id != id && rects_share_collinear_seam(target_rect, other.rect)
                })
                .map(|other| other.id)
                .collect();

            let max_existing = ws
                .floating
                .iter()
                .filter_map(|w| w.group.map(|g| g.0))
                .max()
                .unwrap_or(0);

            (neighbors, max_existing, had_stale_group)
        };

        if had_stale_group {
            let _ = self.unbond_floating(id);
        }

        if touching_neighbors.is_empty() {
            return false;
        }

        let group_num = self.next_group_id.max(max_existing_group.saturating_add(1));
        self.next_group_id = group_num.saturating_add(1);
        let group = GroupId(group_num);

        let mut any_bonded = false;
        for neighbor in touching_neighbors {
            if self.bond_floating(id, neighbor, group) {
                any_bonded = true;
            }
        }
        any_bonded
    }

    /// Breaks `id`'s floating `EdgeBond` if it no longer shares a collinear seam with
    /// any other window in its group.
    pub fn unbond_floating_if_detached(&mut self, id: TileId) -> bool {
        let Some(ws_idx) = self.window_workspace(id) else {
            return false;
        };
        let should_unbond = {
            let Some(ws) = self.workspaces.get(&ws_idx) else {
                return false;
            };
            let Some(target) = ws.floating.iter().find(|w| w.id == id) else {
                return false;
            };
            let Some(group) = target.group else {
                return false;
            };
            !ws.floating.iter().any(|other| {
                other.id != id
                    && other.group == Some(group)
                    && rects_share_collinear_seam(target.rect, other.rect)
            })
        };

        if should_unbond {
            self.unbond_floating(id)
        } else {
            false
        }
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

    fn clamp_rect_to_usable(&self, rect: PixelRect) -> PixelRect {
        let usable_w = self.usable_width.max(1);
        let usable_h = self.usable_height.max(1);
        let width = rect.width.max(1).min(usable_w);
        let height = rect.height.max(1).min(usable_h);
        let max_x = self.usable_x + (usable_w.saturating_sub(width)) as i32;
        let max_y = self.usable_y + (usable_h.saturating_sub(height)) as i32;
        PixelRect {
            x: rect.x.clamp(self.usable_x, max_x),
            y: rect.y.clamp(self.usable_y, max_y),
            width,
            height,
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

    #[test]
    fn fullscreen_window_blocks_tiled_mutations_and_16x9_zone_preset_succeeds() {
        let mut set = WorkspaceSet::new(1920, 1080, OverflowPolicy::NextWorkspace, Vec::new());
        assert_eq!(set.aspect_profile(), AspectProfile::Standard16x9);

        set.map_window(TileId(1), "org.example.One", None);
        set.map_window(TileId(2), "org.example.Two", None);
        set.map_window(TileId(3), "org.example.Three", None);

        // Cockpit on 16:9 (6x6) assigns 3 zones without InvalidRect.
        let cockpit_commits = set
            .apply_zone_preset(ZonePreset::Cockpit)
            .expect("16:9 Cockpit preset must succeed");
        assert_eq!(cockpit_commits.len(), 3);

        // Set window 3 fullscreen, then apply Dual16x9 (2 zones) so window 3 overflows:
        // it must stay fullscreen with restore updated to SavedMode::Floating(_).
        assert_eq!(set.focused_window(), Some(TileId(3)));
        set.toggle_fullscreen_active()
            .expect("toggle_fullscreen_active failed");
        let dual_commits = set
            .apply_zone_preset(ZonePreset::Dual16x9)
            .expect("16:9 Dual16x9 preset must succeed");
        assert_eq!(dual_commits.len(), 3);
        assert!(matches!(
            set.window_mode(TileId(3)),
            Some(WindowMode::Fullscreen {
                restore: SavedMode::Floating(_)
            })
        ));
        assert_eq!(set.window_rect(TileId(3)), Some(set.full_output_rect()));

        // Focus a tiled window, enter fullscreen, and verify tiled mutations are blocked
        // without mutating background tiles.
        assert!(set.focus_window(TileId(1)));
        let rect1_before = set.window_rect(TileId(1)).expect("rect1 missing");
        let rect2_before = set.window_rect(TileId(2)).expect("rect2 missing");
        set.toggle_fullscreen_active()
            .expect("toggle_fullscreen_active on TileId(1) failed");

        assert_eq!(
            set.resize_active(Edge::Right, Direction::Right),
            Err(BridgeError::WindowFullscreen(1))
        );
        assert_eq!(
            set.move_active(Direction::Right),
            Err(BridgeError::WindowFullscreen(1))
        );
        assert_eq!(
            set.edge_jump_active(Direction::Right),
            Err(BridgeError::WindowFullscreen(1))
        );

        // Exit fullscreen and verify both tiled windows kept their original geometry.
        set.toggle_fullscreen_active()
            .expect("exit fullscreen failed");
        assert_eq!(set.window_rect(TileId(1)), Some(rect1_before));
        assert_eq!(set.window_rect(TileId(2)), Some(rect2_before));
    }

    #[test]
    fn workspace_set_non_zero_output_origin_fullscreen_floating_and_resize() {
        let mut set = WorkspaceSet::new(2560, 1440, OverflowPolicy::NextWorkspace, Vec::new());
        assert_eq!(set.output_origin(), (0, 0));

        set.map_window(TileId(1), "org.example.Tiled", None);
        set.map_window(TileId(2), "org.example.Float", None);
        set.map_window(TileId(3), "org.example.Full", None);

        set.toggle_floating(TileId(2))
            .expect("toggle_floating(2) failed");
        set.set_floating_rect(
            TileId(2),
            PixelRect {
                x: 100,
                y: 80,
                width: 600,
                height: 400,
            },
        )
        .expect("set_floating_rect(2) failed");
        set.set_fullscreen(TileId(3), true)
            .expect("set_fullscreen(3, true) failed");

        let commits = set.set_output_rect(2560, 100, 1920, 1080);
        assert_eq!(set.output_origin(), (2560, 100));
        assert_eq!(
            set.full_output_rect(),
            PixelRect {
                x: 2560,
                y: 100,
                width: 1920,
                height: 1080,
            }
        );

        let full_commit = commits
            .iter()
            .find(|&&(id, _, _)| id == TileId(3))
            .map(|&(_, _, rect)| rect)
            .expect("fullscreen commit missing");
        assert_eq!(
            full_commit,
            PixelRect {
                x: 2560,
                y: 100,
                width: 1920,
                height: 1080,
            }
        );

        let float_rect = set
            .window_rect(TileId(2))
            .expect("floating window rect missing");
        assert!(
            float_rect.x >= 2560
                && float_rect.x + float_rect.width as i32 <= 4480
                && float_rect.y >= 100
                && float_rect.y + float_rect.height as i32 <= 1180,
            "floating window must translate inside [2560..4480, 100..1180], got {float_rect:?}"
        );
        assert_eq!(
            float_rect,
            PixelRect {
                x: 2660,
                y: 180,
                width: 600,
                height: 400,
            }
        );

        let tiled_rect = set
            .window_rect(TileId(1))
            .expect("tiled window rect missing");
        assert!(
            tiled_rect.x >= 2560 && tiled_rect.y >= 100,
            "tiled window must live inside non-zero output rect, got {tiled_rect:?}"
        );

        set.set_usable_area(2560, 140, 1920, 1040);
        set.set_output_dimensions(1600, 900);
        assert_eq!(set.output_origin(), (2560, 100));
        assert_eq!(
            set.usable_area(),
            PixelRect {
                x: 2560,
                y: 140,
                width: 1600,
                height: 860,
            }
        );
    }
}
