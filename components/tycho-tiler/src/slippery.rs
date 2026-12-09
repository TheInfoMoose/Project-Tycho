use std::collections::{HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::grid::{
    AspectProfile, Direction, Edge, LayoutError, Move, MoveCause, Rect, Tile, TileId,
};

/// Pure, deterministic Slippery Tiles workspace layout on an adaptive integer lattice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    cols: i32,
    rows: i32,
    default_rect: Rect,
    min_span: (i32, i32),
    resize_step: (i32, i32),
    tiles: Vec<Tile>,
}

impl Layout {
    /// Creates an empty layout configured for the given [`AspectProfile`].
    pub const fn new(profile: AspectProfile) -> Self {
        Self {
            cols: profile.cols(),
            rows: profile.rows(),
            default_rect: profile.default_rect(),
            min_span: profile.min_span(),
            resize_step: profile.resize_step(),
            tiles: Vec::new(),
        }
    }

    /// Creates a validated layout from an explicit initial tile list.
    pub fn from_tiles(profile: AspectProfile, tiles: Vec<Tile>) -> Result<Self, LayoutError> {
        let layout = Self {
            cols: profile.cols(),
            rows: profile.rows(),
            default_rect: profile.default_rect(),
            min_span: profile.min_span(),
            resize_step: profile.resize_step(),
            tiles,
        };
        layout.validate_invariants()?;
        Ok(layout)
    }

    /// Overrides the user-configured default placement rectangle.
    pub fn with_default_rect(mut self, default_rect: Rect) -> Result<Self, LayoutError> {
        if default_rect.x0 >= default_rect.x1
            || default_rect.y0 >= default_rect.y1
            || !self.bounds().contains_rect(default_rect)
            || default_rect.width() < self.min_span.0
            || default_rect.height() < self.min_span.1
        {
            return Err(LayoutError::InvalidRect);
        }
        self.default_rect = default_rect;
        Ok(self)
    }

    /// Number of lattice columns.
    pub const fn cols(&self) -> i32 {
        self.cols
    }

    /// Number of lattice rows.
    pub const fn rows(&self) -> i32 {
        self.rows
    }

    /// Full screen bounding rectangle `(0, 0, cols, rows)`.
    pub const fn bounds(&self) -> Rect {
        Rect {
            x0: 0,
            y0: 0,
            x1: self.cols,
            y1: self.rows,
        }
    }

    /// Configured default placement rectangle.
    pub const fn default_rect(&self) -> Rect {
        self.default_rect
    }

    /// Minimum allowed `(width, height)` span.
    pub const fn min_span(&self) -> (i32, i32) {
        self.min_span
    }

    /// Returns the deterministic ordered slice of tiles.
    pub fn tiles(&self) -> &[Tile] {
        &self.tiles
    }

    /// Finds a tile by [`TileId`].
    pub fn tile(&self, id: TileId) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.id == id)
    }

    /// Cycles focus deterministically in reading order (top row first: `rect.y1` descending,
    /// then left-to-right: `rect.x0` ascending, then `id` ascending).
    pub fn focus_next(&self, current: Option<TileId>, reverse: bool) -> Option<TileId> {
        if self.tiles.is_empty() {
            return None;
        }

        let mut ordered: Vec<&Tile> = self.tiles.iter().collect();
        ordered.sort_by_key(|t| (std::cmp::Reverse(t.rect.y1), t.rect.x0, t.id));

        let pos = current.and_then(|id| ordered.iter().position(|t| t.id == id));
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

        Some(ordered[next_idx].id)
    }

    /// Selects the nearest neighboring tile strictly in `direction` from `from`
    /// in bottom-left Y-up coordinates, preferring boundary-facing neighbors and
    /// orthogonal-projection overlap.
    pub fn focus_direction(
        &self,
        from: TileId,
        direction: Direction,
    ) -> Result<Option<TileId>, LayoutError> {
        let Some(active) = self.tile(from) else {
            return Err(LayoutError::TileNotFound(from));
        };
        let a = active.rect;
        let a_mid_x = i64::from(a.x0) + i64::from(a.x1);
        let a_mid_y = i64::from(a.y0) + i64::from(a.y1);

        let is_boundary_facing = |c: Rect| match direction {
            Direction::Right => c.x0 >= a.x1,
            Direction::Left => c.x1 <= a.x0,
            Direction::Up => c.y0 >= a.y1,
            Direction::Down => c.y1 <= a.y0,
        };

        let is_directional_fallback = |c: Rect| {
            let c_mid_x = i64::from(c.x0) + i64::from(c.x1);
            let c_mid_y = i64::from(c.y0) + i64::from(c.y1);
            match direction {
                Direction::Right => c_mid_x > a_mid_x && c.x0 > a.x0,
                Direction::Left => c_mid_x < a_mid_x && c.x1 < a.x1,
                Direction::Up => c_mid_y > a_mid_y && c.y0 > a.y0,
                Direction::Down => c_mid_y < a_mid_y && c.y1 < a.y1,
            }
        };

        let mut candidates: Vec<&Tile> = self
            .tiles
            .iter()
            .filter(|t| t.id != from && is_boundary_facing(t.rect))
            .collect();

        if candidates.is_empty() {
            candidates = self
                .tiles
                .iter()
                .filter(|t| t.id != from && is_directional_fallback(t.rect))
                .collect();
        }

        if candidates.is_empty() {
            return Ok(None);
        }

        let rank = |t: &Tile| {
            let c = t.rect;
            let (overlap_len, primary_gap, orth_center_dist) = match direction {
                Direction::Right => (
                    (c.y1.min(a.y1) - c.y0.max(a.y0)).max(0),
                    i64::from(c.x0) - i64::from(a.x1),
                    ((i64::from(c.y0) + i64::from(c.y1)) - a_mid_y).abs(),
                ),
                Direction::Left => (
                    (c.y1.min(a.y1) - c.y0.max(a.y0)).max(0),
                    i64::from(a.x0) - i64::from(c.x1),
                    ((i64::from(c.y0) + i64::from(c.y1)) - a_mid_y).abs(),
                ),
                Direction::Up => (
                    (c.x1.min(a.x1) - c.x0.max(a.x0)).max(0),
                    i64::from(c.y0) - i64::from(a.y1),
                    ((i64::from(c.x0) + i64::from(c.x1)) - a_mid_x).abs(),
                ),
                Direction::Down => (
                    (c.x1.min(a.x1) - c.x0.max(a.x0)).max(0),
                    i64::from(a.y0) - i64::from(c.y1),
                    ((i64::from(c.x0) + i64::from(c.x1)) - a_mid_x).abs(),
                ),
            };
            let no_overlap: u8 = if overlap_len > 0 { 0 } else { 1 };
            (
                no_overlap,
                primary_gap,
                orth_center_dist,
                std::cmp::Reverse(c.y1),
                c.x0,
                t.id,
            )
        };

        candidates.sort_by_key(|t| rank(t));
        Ok(Some(candidates[0].id))
    }

    /// Removes `id` from the layout without moving other tiles.
    pub fn remove(&self, id: TileId) -> Result<Layout, LayoutError> {
        let Some(pos) = self.tiles.iter().position(|t| t.id == id) else {
            return Err(LayoutError::TileNotFound(id));
        };
        let mut next = self.clone();
        next.tiles.remove(pos);
        Ok(next)
    }

    /// Places a new tile into the layout following `TILER_SPEC.md` §4.1:
    /// tries `default_rect`, then scans top-row-first left-to-right at default span,
    /// stepping down the size ladder to `min_span` before returning [`LayoutError::NoFit`].
    pub fn place(&self, id: TileId) -> Result<(Layout, Vec<Move>), LayoutError> {
        if self.tiles.iter().any(|t| t.id == id) {
            return Err(LayoutError::Blocked);
        }

        let candidate = if self.is_free(self.default_rect) {
            Some(self.default_rect)
        } else {
            self.scan_for_placement()
        };

        let Some(rect) = candidate else {
            return Err(LayoutError::NoFit);
        };

        let mut next = self.clone();
        next.tiles.push(Tile {
            id,
            rect,
            group: None,
        });
        next.validate_invariants()?;

        let moves = vec![Move {
            tile: id,
            from: rect,
            to: rect,
            cause: MoveCause::Placed,
        }];
        Ok((next, moves))
    }

    /// Resizes `id` by snapping `edge` to the next resize-grid line in `direction`,
    /// applying Push -> Slide -> Settle displacement on growth (`TILER_SPEC.md` §4.2).
    pub fn resize(
        &self,
        id: TileId,
        edge: Edge,
        direction: Direction,
    ) -> Result<(Layout, Vec<Move>), LayoutError> {
        let Some(active_idx) = self.tiles.iter().position(|t| t.id == id) else {
            return Err(LayoutError::TileNotFound(id));
        };

        let old_rect = self.tiles[active_idx].rect;
        let Some((new_rect, is_growing)) = self.snapped_resize_rect(old_rect, edge, direction)
        else {
            return Err(LayoutError::Blocked);
        };

        if !self.bounds().contains_rect(new_rect)
            || new_rect.width() < self.min_span.0
            || new_rect.height() < self.min_span.1
        {
            return Err(LayoutError::Blocked);
        }

        let mut next = self.clone();
        next.tiles[active_idx].rect = new_rect;
        let mut moves = vec![Move {
            tile: id,
            from: old_rect,
            to: new_rect,
            cause: MoveCause::Resized,
        }];

        if !is_growing {
            next.validate_invariants()?;
            return Ok((next, moves));
        }

        let mut locked = vec![false; next.tiles.len()];
        locked[active_idx] = true;
        let mut slid_indices: HashSet<usize> = HashSet::new();

        if !next.displace_overlaps(
            active_idx,
            new_rect,
            direction,
            &mut locked,
            &mut moves,
            &mut slid_indices,
        ) {
            return Err(LayoutError::Blocked);
        }

        next.settle_moved(&slid_indices, &mut moves);
        next.validate_invariants()?;
        Ok((next, moves))
    }

    /// Slot-jumps `id` by its own span in `direction`, cascading displaced tiles
    /// by `-delta` without gravity/settle (`TILER_SPEC.md` §4.3).
    pub fn move_tile(
        &self,
        id: TileId,
        direction: Direction,
    ) -> Result<(Layout, Vec<Move>), LayoutError> {
        let Some(active) = self.tile(id) else {
            return Err(LayoutError::TileNotFound(id));
        };
        let (dx, dy) = match direction {
            Direction::Right => (active.rect.width(), 0),
            Direction::Left => (-active.rect.width(), 0),
            Direction::Up => (0, active.rect.height()),
            Direction::Down => (0, -active.rect.height()),
        };
        self.move_tile_by(id, dx, dy)
    }

    /// Repeats `move_tile` until blocked, clamping the final step to the screen edge
    /// when the remaining distance is shorter than the tile (`TILER_SPEC.md` §4.4).
    pub fn edge_jump(
        &self,
        id: TileId,
        direction: Direction,
    ) -> Result<(Layout, Vec<Move>), LayoutError> {
        if self.tile(id).is_none() {
            return Err(LayoutError::TileNotFound(id));
        }

        let mut current = self.clone();
        let mut all_moves = Vec::new();
        let mut moved_any = false;

        loop {
            let Some(active) = current.tile(id) else {
                return Err(LayoutError::TileNotFound(id));
            };
            let (remaining, span) = match direction {
                Direction::Right => (current.cols - active.rect.x1, active.rect.width()),
                Direction::Left => (active.rect.x0, active.rect.width()),
                Direction::Up => (current.rows - active.rect.y1, active.rect.height()),
                Direction::Down => (active.rect.y0, active.rect.height()),
            };
            if remaining <= 0 {
                break;
            }
            let step = span.min(remaining);
            let (dx, dy) = match direction {
                Direction::Right => (step, 0),
                Direction::Left => (-step, 0),
                Direction::Up => (0, step),
                Direction::Down => (0, -step),
            };
            match current.move_tile_by(id, dx, dy) {
                Ok((next, step_moves)) => {
                    current = next;
                    all_moves.extend(step_moves);
                    moved_any = true;
                }
                Err(LayoutError::Blocked) => break,
                Err(other) => return Err(other),
            }
        }

        if !moved_any {
            return Err(LayoutError::Blocked);
        }
        Ok((current, all_moves))
    }

    fn move_tile_by(
        &self,
        id: TileId,
        dx: i32,
        dy: i32,
    ) -> Result<(Layout, Vec<Move>), LayoutError> {
        let Some(active_idx) = self.tiles.iter().position(|t| t.id == id) else {
            return Err(LayoutError::TileNotFound(id));
        };
        if dx == 0 && dy == 0 {
            return Err(LayoutError::Blocked);
        }

        let old_active = self.tiles[active_idx].rect;
        let new_active = old_active.shifted(dx, dy);
        if !self.bounds().contains_rect(new_active) {
            return Err(LayoutError::Blocked);
        }

        let mut next = self.clone();
        next.tiles[active_idx].rect = new_active;
        let mut moves = vec![Move {
            tile: id,
            from: old_active,
            to: new_active,
            cause: MoveCause::Moved,
        }];

        let opp_dx = -dx;
        let opp_dy = -dy;
        let mut queue = VecDeque::new();
        queue.push_back(active_idx);

        let max_cascades = next
            .tiles
            .len()
            .saturating_mul(usize::try_from(self.cols.max(self.rows).max(1)).unwrap_or(1) + 1);
        let mut cascades = 0usize;

        while let Some(mover_idx) = queue.pop_front() {
            let mover_rect = next.tiles[mover_idx].rect;
            for other_idx in 0..next.tiles.len() {
                if other_idx == active_idx || other_idx == mover_idx {
                    continue;
                }
                let other_rect = next.tiles[other_idx].rect;
                if mover_rect.overlaps(other_rect) {
                    cascades += 1;
                    if cascades > max_cascades {
                        return Err(LayoutError::Blocked);
                    }
                    let shifted_rect = other_rect.shifted(opp_dx, opp_dy);
                    if !next.bounds().contains_rect(shifted_rect)
                        || shifted_rect.overlaps(new_active)
                    {
                        return Err(LayoutError::Blocked);
                    }
                    let tile_id = next.tiles[other_idx].id;
                    next.tiles[other_idx].rect = shifted_rect;
                    moves.push(Move {
                        tile: tile_id,
                        from: other_rect,
                        to: shifted_rect,
                        cause: MoveCause::Pushed,
                    });
                    queue.push_back(other_idx);
                }
            }
        }

        next.validate_invariants()?;
        Ok((next, moves))
    }

    fn is_free(&self, candidate: Rect) -> bool {
        self.bounds().contains_rect(candidate)
            && self.tiles.iter().all(|t| !t.rect.overlaps(candidate))
    }

    fn scan_for_placement(&self) -> Option<Rect> {
        let max_w = self.default_rect.width();
        let max_h = self.default_rect.height();
        let (min_w, min_h) = self.min_span;

        let mut spans = Vec::new();
        for w in min_w..=max_w {
            for h in min_h..=max_h {
                spans.push((w, h));
            }
        }
        // Step down by area descending, preferring wider-then-taller spans deterministically.
        spans.sort_by(|a, b| {
            let area_a = a.0 * a.1;
            let area_b = b.0 * b.1;
            area_b
                .cmp(&area_a)
                .then_with(|| b.0.cmp(&a.0))
                .then_with(|| b.1.cmp(&a.1))
        });

        for (w, h) in spans {
            for y0 in (0..=(self.rows - h)).rev() {
                for x0 in 0..=(self.cols - w) {
                    let candidate = Rect {
                        x0,
                        y0,
                        x1: x0 + w,
                        y1: y0 + h,
                    };
                    if self.is_free(candidate) {
                        return Some(candidate);
                    }
                }
            }
        }
        None
    }

    fn snapped_resize_rect(
        &self,
        rect: Rect,
        edge: Edge,
        direction: Direction,
    ) -> Option<(Rect, bool)> {
        let (step_x, step_y) = self.resize_step;
        let next_pos = |coord: i32, step: i32| (coord.div_euclid(step) + 1) * step;
        let next_neg = |coord: i32, step: i32| (coord - 1).div_euclid(step) * step;

        let (new_rect, is_growing) = match (edge, direction) {
            (Edge::Top, Direction::Up) => (
                Rect {
                    y1: next_pos(rect.y1, step_y),
                    ..rect
                },
                true,
            ),
            (Edge::Top, Direction::Down) => (
                Rect {
                    y1: next_neg(rect.y1, step_y),
                    ..rect
                },
                false,
            ),
            (Edge::Bottom, Direction::Down) => (
                Rect {
                    y0: next_neg(rect.y0, step_y),
                    ..rect
                },
                true,
            ),
            (Edge::Bottom, Direction::Up) => (
                Rect {
                    y0: next_pos(rect.y0, step_y),
                    ..rect
                },
                false,
            ),
            (Edge::Right, Direction::Right) => (
                Rect {
                    x1: next_pos(rect.x1, step_x),
                    ..rect
                },
                true,
            ),
            (Edge::Right, Direction::Left) => (
                Rect {
                    x1: next_neg(rect.x1, step_x),
                    ..rect
                },
                false,
            ),
            (Edge::Left, Direction::Left) => (
                Rect {
                    x0: next_neg(rect.x0, step_x),
                    ..rect
                },
                true,
            ),
            (Edge::Left, Direction::Right) => (
                Rect {
                    x0: next_pos(rect.x0, step_x),
                    ..rect
                },
                false,
            ),
            _ => return None,
        };

        if new_rect.x0 < new_rect.x1 && new_rect.y0 < new_rect.y1 {
            Some((new_rect, is_growing))
        } else {
            None
        }
    }

    fn displace_overlaps(
        &mut self,
        source_idx: usize,
        active_rect: Rect,
        push_dir: Direction,
        locked: &mut Vec<bool>,
        moves: &mut Vec<Move>,
        slid_indices: &mut HashSet<usize>,
    ) -> bool {
        let source_rect = self.tiles[source_idx].rect;

        let mut victims: Vec<usize> = (0..self.tiles.len())
            .filter(|&i| !locked[i] && self.tiles[i].rect.overlaps(source_rect))
            .collect();
        if victims.is_empty() {
            return true;
        }
        victims.sort_by_key(|&i| {
            let t = self.tiles[i];
            (t.rect.y0, t.rect.x0, t.id)
        });
        let victim_idx = victims[0];
        let victim_rect = self.tiles[victim_idx].rect;
        let victim_id = self.tiles[victim_idx].id;

        let candidates =
            self.displacement_candidates(victim_rect, source_rect, active_rect, push_dir);
        let bounds = self.bounds();

        for (candidate_rect, cause) in candidates {
            if !bounds.contains_rect(candidate_rect) {
                continue;
            }
            let overlaps_locked = (0..self.tiles.len())
                .any(|i| locked[i] && self.tiles[i].rect.overlaps(candidate_rect));
            if overlaps_locked {
                continue;
            }

            let saved_tiles = self.tiles.clone();
            let saved_locked = locked.clone();
            let saved_moves_len = moves.len();
            let saved_slid = slid_indices.clone();

            self.tiles[victim_idx].rect = candidate_rect;
            locked[victim_idx] = true;
            if cause == MoveCause::Slid {
                slid_indices.insert(victim_idx);
            }
            moves.push(Move {
                tile: victim_id,
                from: victim_rect,
                to: candidate_rect,
                cause,
            });

            let ok_victim = self.displace_overlaps(
                victim_idx,
                active_rect,
                push_dir,
                locked,
                moves,
                slid_indices,
            );
            let ok_source = ok_victim
                && self.displace_overlaps(
                    source_idx,
                    active_rect,
                    push_dir,
                    locked,
                    moves,
                    slid_indices,
                );

            if ok_source {
                return true;
            }

            self.tiles = saved_tiles;
            *locked = saved_locked;
            moves.truncate(saved_moves_len);
            *slid_indices = saved_slid;
        }

        false
    }

    fn displacement_candidates(
        &self,
        victim: Rect,
        source: Rect,
        active: Rect,
        push_dir: Direction,
    ) -> Vec<(Rect, MoveCause)> {
        let mut out = Vec::with_capacity(3);

        // 1. Push in push_dir by minimum shift that clears source.
        let push_rect = match push_dir {
            Direction::Up => victim.shifted(0, source.y1 - victim.y0),
            Direction::Down => victim.shifted(0, source.y0 - victim.y1),
            Direction::Right => victim.shifted(source.x1 - victim.x0, 0),
            Direction::Left => victim.shifted(source.x0 - victim.x1, 0),
        };
        out.push((push_rect, MoveCause::Pushed));

        // 2. Slide sideways (perpendicular to push_dir), away from active tile;
        // fallback when ambiguous: toward nearest screen side.
        match push_dir {
            Direction::Up | Direction::Down => {
                let left_rect = victim.shifted(source.x0 - victim.x1, 0);
                let right_rect = victim.shifted(source.x1 - victim.x0, 0);

                let v_mid = victim.x0 + victim.x1;
                let a_mid = active.x0 + active.x1;
                let prefer_right = if v_mid != a_mid {
                    v_mid > a_mid
                } else {
                    let dist_left = victim.x0;
                    let dist_right = self.cols - victim.x1;
                    dist_right <= dist_left
                };

                if prefer_right {
                    out.push((right_rect, MoveCause::Slid));
                    out.push((left_rect, MoveCause::Slid));
                } else {
                    out.push((left_rect, MoveCause::Slid));
                    out.push((right_rect, MoveCause::Slid));
                }
            }
            Direction::Left | Direction::Right => {
                let down_rect = victim.shifted(0, source.y0 - victim.y1);
                let up_rect = victim.shifted(0, source.y1 - victim.y0);

                let v_mid = victim.y0 + victim.y1;
                let a_mid = active.y0 + active.y1;
                let prefer_up = if v_mid != a_mid {
                    v_mid > a_mid
                } else {
                    let dist_bottom = victim.y0;
                    let dist_top = self.rows - victim.y1;
                    dist_top <= dist_bottom
                };

                if prefer_up {
                    out.push((up_rect, MoveCause::Slid));
                    out.push((down_rect, MoveCause::Slid));
                } else {
                    out.push((down_rect, MoveCause::Slid));
                    out.push((up_rect, MoveCause::Slid));
                }
            }
        }

        out
    }

    fn settle_moved(&mut self, slid_indices: &HashSet<usize>, moves: &mut Vec<Move>) {
        let mut order: Vec<usize> = slid_indices.iter().copied().collect();
        loop {
            order.sort_by_key(|&i| {
                (
                    self.tiles[i].rect.y0,
                    self.tiles[i].rect.x0,
                    self.tiles[i].id,
                )
            });
            let mut any_fell = false;

            for &idx in &order {
                let rect = self.tiles[idx].rect;
                let support_y = self
                    .tiles
                    .iter()
                    .enumerate()
                    .filter(|&(other_idx, other)| {
                        other_idx != idx
                            && other.rect.x0 < rect.x1
                            && rect.x0 < other.rect.x1
                            && other.rect.y1 <= rect.y0
                    })
                    .map(|(_, other)| other.rect.y1)
                    .max()
                    .unwrap_or(0);

                if support_y < rect.y0 {
                    let dy = support_y - rect.y0;
                    let settled = rect.shifted(0, dy);
                    let tile_id = self.tiles[idx].id;
                    self.tiles[idx].rect = settled;
                    moves.push(Move {
                        tile: tile_id,
                        from: rect,
                        to: settled,
                        cause: MoveCause::Settled,
                    });
                    any_fell = true;
                }
            }

            if !any_fell {
                break;
            }
        }
    }

    fn validate_invariants(&self) -> Result<(), LayoutError> {
        let bounds = self.bounds();
        let mut seen = HashSet::with_capacity(self.tiles.len());

        for (i, tile) in self.tiles.iter().enumerate() {
            if !seen.insert(tile.id) {
                return Err(LayoutError::Blocked);
            }
            let r = tile.rect;
            if r.x0 >= r.x1
                || r.y0 >= r.y1
                || !bounds.contains_rect(r)
                || r.width() < self.min_span.0
                || r.height() < self.min_span.1
            {
                return Err(LayoutError::InvalidRect);
            }
            for other in &self.tiles[(i + 1)..] {
                if r.overlaps(other.rect) {
                    return Err(LayoutError::Blocked);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(id: u64, x0: i32, y0: i32, x1: i32, y1: i32) -> Tile {
        Tile {
            id: TileId(id),
            rect: Rect::new(x0, y0, x1, y1).unwrap(),
            group: None,
        }
    }

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
        Rect::new(x0, y0, x1, y1).unwrap()
    }

    #[test]
    fn t1_resize_slide_and_settle() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(1, 0, 0, 4, 2),
                tile(2, 0, 2, 4, 6),
                tile(3, 4, 0, 8, 4),
            ],
        )
        .unwrap();

        let (next, moves) = layout
            .resize(TileId(1), Edge::Top, Direction::Up)
            .expect("T1 resize should succeed");

        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(0, 0, 4, 4));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(4, 0, 8, 4));
        assert_eq!(next.tile(TileId(3)).unwrap().rect, rect(8, 0, 12, 4));
        assert!(moves
            .iter()
            .any(|m| m.tile == TileId(2) && m.cause == MoveCause::Settled));
    }

    #[test]
    fn t2_resize_slide_rests_on_neighbor() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(1, 0, 0, 4, 2),
                tile(2, 0, 2, 4, 6),
                tile(3, 4, 0, 8, 2),
            ],
        )
        .unwrap();

        let (next, moves) = layout
            .resize(TileId(1), Edge::Top, Direction::Up)
            .expect("T2 resize should succeed");

        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(0, 0, 4, 4));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(4, 2, 8, 6));
        assert_eq!(next.tile(TileId(3)).unwrap().rect, rect(4, 0, 8, 2));
        assert!(moves.iter().all(|m| m.tile != TileId(3)));
    }

    #[test]
    fn t3_resize_blocked() {
        // Fill the full 12x6 screen so displaced tile has no room in any direction.
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(1, 0, 0, 4, 2),
                tile(2, 0, 2, 4, 6),
                tile(3, 4, 0, 8, 6),
                tile(4, 8, 0, 12, 6),
            ],
        )
        .unwrap();

        let err = layout
            .resize(TileId(1), Edge::Top, Direction::Up)
            .unwrap_err();
        assert_eq!(err, LayoutError::Blocked);
    }

    #[test]
    fn t4_resize_snapping() {
        let layout =
            Layout::from_tiles(AspectProfile::SuperUltrawide32x9, vec![tile(1, 0, 0, 3, 3)])
                .unwrap();

        let (step1, _) = layout
            .resize(TileId(1), Edge::Right, Direction::Right)
            .unwrap();
        assert_eq!(step1.tile(TileId(1)).unwrap().rect, rect(0, 0, 4, 3));

        let (step2, _) = step1
            .resize(TileId(1), Edge::Right, Direction::Right)
            .unwrap();
        assert_eq!(step2.tile(TileId(1)).unwrap().rect, rect(0, 0, 6, 3));
    }

    #[test]
    fn t5_minimum_size() {
        let layout =
            Layout::from_tiles(AspectProfile::SuperUltrawide32x9, vec![tile(1, 0, 0, 2, 2)])
                .unwrap();

        assert_eq!(
            layout.resize(TileId(1), Edge::Right, Direction::Left),
            Err(LayoutError::Blocked)
        );
        assert_eq!(
            layout.resize(TileId(1), Edge::Top, Direction::Down),
            Err(LayoutError::Blocked)
        );
        assert_eq!(
            layout.resize(TileId(1), Edge::Left, Direction::Right),
            Err(LayoutError::Blocked)
        );
        assert_eq!(
            layout.resize(TileId(1), Edge::Bottom, Direction::Up),
            Err(LayoutError::Blocked)
        );
    }

    #[test]
    fn t6_place_order() {
        let mut layout = Layout::new(AspectProfile::SuperUltrawide32x9);
        let expected = [
            rect(0, 3, 3, 6),
            rect(3, 3, 6, 6),
            rect(6, 3, 9, 6),
            rect(9, 3, 12, 6),
            rect(0, 0, 3, 3),
        ];

        for (i, exp) in expected.iter().enumerate() {
            let id = TileId((i + 1) as u64);
            let (next, moves) = layout.place(id).unwrap();
            assert_eq!(next.tile(id).unwrap().rect, *exp);
            assert_eq!(moves.len(), 1);
            assert_eq!(moves[0].cause, MoveCause::Placed);
            layout = next;
        }
    }

    #[test]
    fn t7_place_downscale() {
        // Leave only a 2x2 hole at (10, 0, 12, 2).
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 0, 0, 10, 6), tile(2, 10, 2, 12, 6)],
        )
        .unwrap();

        let (next, _) = layout.place(TileId(3)).unwrap();
        assert_eq!(next.tile(TileId(3)).unwrap().rect, rect(10, 0, 12, 2));

        // Now no hole remains -> NoFit.
        assert_eq!(next.place(TileId(4)), Err(LayoutError::NoFit));
    }

    #[test]
    fn t8_equal_swap() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 0, 3, 3, 6), tile(2, 3, 3, 6, 6)],
        )
        .unwrap();

        let (next, _) = layout.move_tile(TileId(1), Direction::Right).unwrap();
        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(3, 3, 6, 6));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(0, 3, 3, 6));
    }

    #[test]
    fn t9_unequal_swap_gap() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 0, 3, 3, 6), tile(2, 3, 3, 5, 6)],
        )
        .unwrap();

        let (next, _) = layout.move_tile(TileId(1), Direction::Right).unwrap();
        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(3, 3, 6, 6));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(0, 3, 2, 6));
    }

    #[test]
    fn t10_edge_jump() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(1, 0, 3, 3, 6),
                tile(2, 3, 3, 6, 6),
                tile(3, 6, 3, 9, 6),
            ],
        )
        .unwrap();

        let (next, _) = layout.edge_jump(TileId(1), Direction::Right).unwrap();
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(0, 3, 3, 6));
        assert_eq!(next.tile(TileId(3)).unwrap().rect, rect(3, 3, 6, 6));
        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(9, 3, 12, 6));
    }

    #[test]
    fn t11_move_blocked() {
        // Active tile A has width 2; displaced tile B has width 4 -> shifting B by -2 overlaps A.
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 0, 3, 2, 6), tile(2, 2, 3, 6, 6)],
        )
        .unwrap();

        assert_eq!(
            layout.move_tile(TileId(1), Direction::Right),
            Err(LayoutError::Blocked)
        );
    }

    #[test]
    fn t12_move_blocked_at_screen_edge() {
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 9, 3, 12, 6)],
        )
        .unwrap();

        assert_eq!(
            layout.move_tile(TileId(1), Direction::Right),
            Err(LayoutError::Blocked)
        );
        assert_eq!(
            layout.edge_jump(TileId(1), Direction::Right),
            Err(LayoutError::Blocked)
        );
    }

    #[test]
    fn edge_jump_clamps_final_step() {
        // Width-4 tile starting at x=1..5: step 1 -> 5..9 (dx=4), step 2 clamped -> 8..12 (dx=3).
        // Tile 2 at x=9..11 shifts by -3 to x=6..8, clearing the clamped active tile.
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 1, 3, 5, 6), tile(2, 9, 3, 11, 6)],
        )
        .unwrap();

        let (next, _) = layout.edge_jump(TileId(1), Direction::Right).unwrap();
        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(8, 3, 12, 6));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(6, 3, 8, 6));
    }

    #[test]
    fn duplicate_place_and_remove() {
        let layout = Layout::new(AspectProfile::SuperUltrawide32x9);
        let (layout, _) = layout.place(TileId(1)).unwrap();
        assert_eq!(layout.place(TileId(1)), Err(LayoutError::Blocked));

        let empty = layout.remove(TileId(1)).unwrap();
        assert!(empty.tiles().is_empty());
        assert_eq!(
            empty.remove(TileId(1)),
            Err(LayoutError::TileNotFound(TileId(1)))
        );
    }

    #[test]
    fn focus_next_and_focus_direction_reading_order_and_ties() {
        // Empty layout returns None for focus_next and TileNotFound for focus_direction.
        let empty = Layout::new(AspectProfile::Standard16x9);
        assert_eq!(empty.focus_next(None, false), None);
        assert_eq!(empty.focus_next(Some(TileId(1)), true), None);
        assert_eq!(
            empty.focus_direction(TileId(1), Direction::Right),
            Err(LayoutError::TileNotFound(TileId(1)))
        );

        // Single-tile layout wraps to itself.
        let single =
            Layout::from_tiles(AspectProfile::Standard16x9, vec![tile(10, 0, 3, 3, 6)]).unwrap();
        assert_eq!(single.focus_next(Some(TileId(10)), false), Some(TileId(10)));
        assert_eq!(single.focus_next(Some(TileId(10)), true), Some(TileId(10)));

        // 12x6 layout with 5 tiles inserted out of reading order.
        // Reading order (y1 desc, x0 asc, id asc):
        //   top row (y1=6): id=1 (0..3,3..6), id=2 (3..6,3..6), id=3 (9..12,3..6)
        //   bottom row (y1=3): id=4 (0..3,0..3), id=5 (6..9,0..3)
        let layout_12x6 = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(5, 6, 0, 9, 3),
                tile(2, 3, 3, 6, 6),
                tile(4, 0, 0, 3, 3),
                tile(3, 9, 3, 12, 6),
                tile(1, 0, 3, 3, 6),
            ],
        )
        .unwrap();

        // focus_next forward & reverse wrap-around + None/unknown current handling.
        assert_eq!(layout_12x6.focus_next(None, false), Some(TileId(1)));
        assert_eq!(layout_12x6.focus_next(None, true), Some(TileId(5)));
        assert_eq!(
            layout_12x6.focus_next(Some(TileId(999)), false),
            Some(TileId(1))
        );
        assert_eq!(
            layout_12x6.focus_next(Some(TileId(999)), true),
            Some(TileId(5))
        );

        let forward_expected = [TileId(2), TileId(3), TileId(4), TileId(5), TileId(1)];
        let mut cur = Some(TileId(1));
        for exp in forward_expected {
            cur = layout_12x6.focus_next(cur, false);
            assert_eq!(cur, Some(exp));
        }

        let reverse_expected = [TileId(5), TileId(4), TileId(3), TileId(2), TileId(1)];
        for exp in reverse_expected {
            cur = layout_12x6.focus_next(cur, true);
            assert_eq!(cur, Some(exp));
        }

        // Directional navigation on 12x6: orthogonal overlap beats closer non-overlapping candidate.
        // From id=2 (3..6, 3..6) moving Right: id=5 (6..9, 0..3) has gap 0 but 0 Y-overlap,
        // while id=3 (9..12, 3..6) has gap 3 and full Y-overlap -> id=3 wins.
        assert_eq!(
            layout_12x6.focus_direction(TileId(2), Direction::Right),
            Ok(Some(TileId(3)))
        );
        assert_eq!(
            layout_12x6.focus_direction(TileId(2), Direction::Left),
            Ok(Some(TileId(1)))
        );
        // Screen edges return Ok(None).
        assert_eq!(
            layout_12x6.focus_direction(TileId(1), Direction::Left),
            Ok(None)
        );
        assert_eq!(
            layout_12x6.focus_direction(TileId(1), Direction::Up),
            Ok(None)
        );
        assert_eq!(
            layout_12x6.focus_direction(TileId(3), Direction::Right),
            Ok(None)
        );
        assert_eq!(
            layout_12x6.focus_direction(TileId(4), Direction::Down),
            Ok(None)
        );
        // Unknown tile ID returns TileNotFound.
        assert_eq!(
            layout_12x6.focus_direction(TileId(42), Direction::Down),
            Err(LayoutError::TileNotFound(TileId(42)))
        );

        // 6x6 layout with 4 tiles in a 2x2 grid verifying all 4 cardinal directions.
        let layout_6x6 = Layout::from_tiles(
            AspectProfile::Standard16x9,
            vec![
                tile(1, 0, 3, 3, 6), // top-left
                tile(2, 3, 3, 6, 6), // top-right
                tile(3, 0, 0, 3, 3), // bottom-left
                tile(4, 3, 0, 6, 3), // bottom-right
            ],
        )
        .unwrap();
        assert_eq!(
            layout_6x6.focus_direction(TileId(1), Direction::Right),
            Ok(Some(TileId(2)))
        );
        assert_eq!(
            layout_6x6.focus_direction(TileId(1), Direction::Down),
            Ok(Some(TileId(3)))
        );
        assert_eq!(
            layout_6x6.focus_direction(TileId(4), Direction::Left),
            Ok(Some(TileId(3)))
        );
        assert_eq!(
            layout_6x6.focus_direction(TileId(4), Direction::Up),
            Ok(Some(TileId(2)))
        );
        assert_eq!(
            layout_6x6.focus_next(Some(TileId(2)), false),
            Some(TileId(3))
        );
        assert_eq!(
            layout_6x6.focus_next(Some(TileId(3)), true),
            Some(TileId(2))
        );
    }

    #[test]
    fn pushed_victim_does_not_settle_while_slid_victim_settles() {
        // Active tile (0,3,3,6) grows Right to (0,3,4,6), pushing top-row neighbor (3,3,6,6)
        // to (4,3,7,6) with empty floor (4,0,7,3) underneath. Neighbor is Pushed, not Slid,
        // so it must preserve its vertical elevation y=3..6 with zero Settled moves.
        let layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![tile(1, 0, 3, 3, 6), tile(2, 3, 3, 6, 6)],
        )
        .unwrap();

        let (next, moves) = layout
            .resize(TileId(1), Edge::Right, Direction::Right)
            .expect("horizontal push resize should succeed");

        assert_eq!(next.tile(TileId(1)).unwrap().rect, rect(0, 3, 4, 6));
        assert_eq!(next.tile(TileId(2)).unwrap().rect, rect(4, 3, 7, 6));
        assert!(moves
            .iter()
            .any(|m| m.tile == TileId(2) && m.cause == MoveCause::Pushed));
        assert!(moves.iter().all(|m| m.cause != MoveCause::Settled));

        // Meanwhile, a Slid victim (T1 scenario) still settles downward to y=0..4.
        let slid_layout = Layout::from_tiles(
            AspectProfile::SuperUltrawide32x9,
            vec![
                tile(1, 0, 0, 4, 2),
                tile(2, 0, 2, 4, 6),
                tile(3, 4, 0, 8, 4),
            ],
        )
        .unwrap();
        let (slid_next, slid_moves) = slid_layout
            .resize(TileId(1), Edge::Top, Direction::Up)
            .expect("T1 slide+settle resize should succeed");
        assert_eq!(slid_next.tile(TileId(2)).unwrap().rect, rect(4, 0, 8, 4));
        assert!(slid_moves
            .iter()
            .any(|m| m.tile == TileId(2) && m.cause == MoveCause::Slid));
        assert!(slid_moves
            .iter()
            .any(|m| m.tile == TileId(2) && m.cause == MoveCause::Settled));
    }
}
