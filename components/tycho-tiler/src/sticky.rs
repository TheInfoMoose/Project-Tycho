use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::grid::{Edge, GroupId, LayoutError, PixelRect, TileId};

/// Floating window drag snapping mode for Sticky Tiles (`TILER_SPEC.md` §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SnapMode {
    /// Default floating drag: leaves window position untouched.
    Free,
    /// Snaps only to screen inner edges within `threshold_px`.
    ScreenEdgesOnly,
    /// Held Sticky modifier: snaps to screen inner edges, other window outer edges,
    /// and active lattice pixel grid lines within `threshold_px`.
    MagneticAll,
}

/// Pixel-space snap targets for floating Sticky Tiles windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapTargets {
    pub screen_bounds: PixelRect,
    pub window_rects: Vec<PixelRect>,
    pub vertical_grid_lines: Vec<i32>,
    pub horizontal_grid_lines: Vec<i32>,
}

impl SnapTargets {
    /// Builds [`SnapTargets`] with monotonic seam-consistent lattice pixel lines
    /// matching [`crate::grid::lattice_to_pixels`].
    pub fn with_lattice_lines(
        screen_bounds: PixelRect,
        cols: i32,
        rows: i32,
        window_rects: Vec<PixelRect>,
    ) -> Self {
        let vertical_grid_lines = if cols > 0 {
            (0..=cols)
                .map(|c| screen_bounds.x + boundary(c, cols, screen_bounds.width))
                .collect()
        } else {
            Vec::new()
        };
        let horizontal_grid_lines = if rows > 0 {
            (0..=rows)
                .map(|r| screen_bounds.y + boundary(r, rows, screen_bounds.height))
                .collect()
        } else {
            Vec::new()
        };

        Self {
            screen_bounds,
            window_rects,
            vertical_grid_lines,
            horizontal_grid_lines,
        }
    }
}

/// Floating window tracked by Sticky Tiles with optional coupled edge-bond [`GroupId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FloatingWindow {
    pub id: TileId,
    pub rect: PixelRect,
    pub group: Option<GroupId>,
}

#[inline]
fn boundary(u: i32, span: i32, total: u32) -> i32 {
    if span <= 0 {
        return 0;
    }
    let u_val = i64::from(u);
    let span_val = i64::from(span);
    let total_val = i64::from(total);
    ((u_val * total_val + (span_val / 2)) / span_val) as i32
}

#[inline]
fn consider_candidate(
    best: &mut Option<(u64, u8, i64, i64)>,
    target_coord: i64,
    current_edge: i64,
    priority: u8,
    threshold: u64,
) {
    let delta = target_coord - current_edge;
    let abs_delta = delta.unsigned_abs();
    if abs_delta <= threshold {
        let key = (abs_delta, priority, target_coord, delta);
        match *best {
            None => *best = Some(key),
            Some(prev) if key < prev => *best = Some(key),
            Some(_) => {}
        }
    }
}

/// Snaps a floating window `rect` in pixel coordinates according to `mode` and `threshold_px`.
///
/// Preserves `rect.width` and `rect.height`. Per axis independently selects the candidate
/// delta with minimal `|delta| <= threshold_px`, breaking ties deterministically:
/// `screen_bounds` > `window_rects` > `grid_lines`, then smaller target coordinate.
pub fn snap(
    rect: PixelRect,
    targets: &SnapTargets,
    threshold_px: u32,
    mode: SnapMode,
) -> PixelRect {
    if mode == SnapMode::Free {
        return rect;
    }

    let threshold = u64::from(threshold_px);
    let r_left = i64::from(rect.x);
    let r_right = r_left + i64::from(rect.width);
    let r_top = i64::from(rect.y);
    let r_bottom = r_top + i64::from(rect.height);

    let sb_left = i64::from(targets.screen_bounds.x);
    let sb_right = sb_left + i64::from(targets.screen_bounds.width);
    let sb_top = i64::from(targets.screen_bounds.y);
    let sb_bottom = sb_top + i64::from(targets.screen_bounds.height);

    let mut best_x: Option<(u64, u8, i64, i64)> = None;
    let mut best_y: Option<(u64, u8, i64, i64)> = None;

    // Priority 0: screen inner edges.
    consider_candidate(&mut best_x, sb_left, r_left, 0, threshold);
    consider_candidate(&mut best_x, sb_right, r_right, 0, threshold);
    consider_candidate(&mut best_y, sb_top, r_top, 0, threshold);
    consider_candidate(&mut best_y, sb_bottom, r_bottom, 0, threshold);

    if mode == SnapMode::MagneticAll {
        // Priority 1: other tiled/floating window outer edges.
        for w in &targets.window_rects {
            let w_left = i64::from(w.x);
            let w_right = w_left + i64::from(w.width);
            let w_top = i64::from(w.y);
            let w_bottom = w_top + i64::from(w.height);

            consider_candidate(&mut best_x, w_right, r_left, 1, threshold);
            consider_candidate(&mut best_x, w_left, r_right, 1, threshold);
            consider_candidate(&mut best_x, w_left, r_left, 1, threshold);
            consider_candidate(&mut best_x, w_right, r_right, 1, threshold);

            consider_candidate(&mut best_y, w_bottom, r_top, 1, threshold);
            consider_candidate(&mut best_y, w_top, r_bottom, 1, threshold);
            consider_candidate(&mut best_y, w_top, r_top, 1, threshold);
            consider_candidate(&mut best_y, w_bottom, r_bottom, 1, threshold);
        }

        // Priority 2: active grid pixel lines.
        for &gx in &targets.vertical_grid_lines {
            let gx = i64::from(gx);
            consider_candidate(&mut best_x, gx, r_left, 2, threshold);
            consider_candidate(&mut best_x, gx, r_right, 2, threshold);
        }
        for &gy in &targets.horizontal_grid_lines {
            let gy = i64::from(gy);
            consider_candidate(&mut best_y, gy, r_top, 2, threshold);
            consider_candidate(&mut best_y, gy, r_bottom, 2, threshold);
        }
    }

    let dx = best_x.map_or(0, |(_, _, _, d)| d);
    let dy = best_y.map_or(0, |(_, _, _, d)| d);

    PixelRect {
        x: (r_left + dx) as i32,
        y: (r_top + dy) as i32,
        width: rect.width,
        height: rect.height,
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

/// Assigns a shared [`GroupId`] to `a` and `b` (merging any existing group IDs held by `a` or `b`)
/// only when `a` and `b` share an exact collinear seam with positive orthogonal overlap.
pub fn bond_touching(windows: &mut [FloatingWindow], a: TileId, b: TileId, group: GroupId) -> bool {
    if a == b {
        return false;
    }
    let Some(idx_a) = windows.iter().position(|w| w.id == a) else {
        return false;
    };
    let Some(idx_b) = windows.iter().position(|w| w.id == b) else {
        return false;
    };

    if !rects_share_collinear_seam(windows[idx_a].rect, windows[idx_b].rect) {
        return false;
    }

    let old_a = windows[idx_a].group;
    let old_b = windows[idx_b].group;

    for w in windows.iter_mut() {
        let in_old_a = old_a.is_some() && w.group == old_a;
        let in_old_b = old_b.is_some() && w.group == old_b;
        if w.id == a || w.id == b || in_old_a || in_old_b {
            w.group = Some(group);
        }
    }

    true
}

/// Removes `id` from its coupled edge-bond [`GroupId`] (returning `false` if `id` is
/// absent or already unbonded), clearing any orphaned singleton survivors and splitting
/// any remaining disconnected multi-window components into deterministic non-colliding
/// [`GroupId`]s.
pub fn unbond(windows: &mut [FloatingWindow], id: TileId) -> bool {
    let Some(target_idx) = windows.iter().position(|w| w.id == id) else {
        return false;
    };
    let Some(old_group) = windows[target_idx].group else {
        return false;
    };

    windows[target_idx].group = None;

    let members: Vec<usize> = windows
        .iter()
        .enumerate()
        .filter(|(_, w)| w.group == Some(old_group))
        .map(|(idx, _)| idx)
        .collect();

    if members.len() <= 1 {
        if let Some(&singleton_idx) = members.first() {
            windows[singleton_idx].group = None;
        }
        return true;
    }

    let mut visited = vec![false; members.len()];
    let mut components: Vec<Vec<usize>> = Vec::new();

    for start in 0..members.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut queue = VecDeque::from([start]);
        let mut comp = Vec::new();

        while let Some(curr_pos) = queue.pop_front() {
            let curr_idx = members[curr_pos];
            comp.push(curr_idx);

            for next_pos in 0..members.len() {
                if visited[next_pos] {
                    continue;
                }
                let next_idx = members[next_pos];
                if rects_share_collinear_seam(windows[curr_idx].rect, windows[next_idx].rect) {
                    visited[next_pos] = true;
                    queue.push_back(next_pos);
                }
            }
        }

        components.push(comp);
    }

    let mut next_group_id = windows
        .iter()
        .filter_map(|w| w.group.map(|g| g.0))
        .max()
        .unwrap_or(old_group.0)
        .saturating_add(1);
    let mut reused_old_group = false;

    for comp in components {
        if comp.len() <= 1 {
            for idx in comp {
                windows[idx].group = None;
            }
        } else if !reused_old_group {
            reused_old_group = true;
            for idx in comp {
                windows[idx].group = Some(old_group);
            }
        } else {
            let assigned = GroupId(next_group_id);
            next_group_id = next_group_id.saturating_add(1);
            for idx in comp {
                windows[idx].group = Some(assigned);
            }
        }
    }

    true
}

fn apply_edge_delta(
    rect: PixelRect,
    edge: Edge,
    delta_px: i32,
    min_size: (u32, u32),
    screen_bounds: PixelRect,
) -> Result<PixelRect, LayoutError> {
    let mut left = i64::from(rect.x);
    let mut right = left + i64::from(rect.width);
    let mut top = i64::from(rect.y);
    let mut bottom = top + i64::from(rect.height);
    let delta = i64::from(delta_px);

    match edge {
        Edge::Left => left += delta,
        Edge::Right => right += delta,
        Edge::Top => top += delta,
        Edge::Bottom => bottom += delta,
    }

    let new_w = right - left;
    let new_h = bottom - top;
    if new_w < i64::from(min_size.0) || new_h < i64::from(min_size.1) || new_w <= 0 || new_h <= 0 {
        return Err(LayoutError::Blocked);
    }

    let sb_left = i64::from(screen_bounds.x);
    let sb_right = sb_left + i64::from(screen_bounds.width);
    let sb_top = i64::from(screen_bounds.y);
    let sb_bottom = sb_top + i64::from(screen_bounds.height);

    if left < sb_left || right > sb_right || top < sb_top || bottom > sb_bottom {
        return Err(LayoutError::Blocked);
    }

    let x = i32::try_from(left).map_err(|_| LayoutError::Blocked)?;
    let y = i32::try_from(top).map_err(|_| LayoutError::Blocked)?;
    let width = u32::try_from(new_w).map_err(|_| LayoutError::Blocked)?;
    let height = u32::try_from(new_h).map_err(|_| LayoutError::Blocked)?;

    Ok(PixelRect {
        x,
        y,
        width,
        height,
    })
}

fn shares_opposing_seam(target: PixelRect, edge: Edge, other: PixelRect) -> Option<Edge> {
    let t_left = i64::from(target.x);
    let t_right = t_left + i64::from(target.width);
    let t_top = i64::from(target.y);
    let t_bottom = t_top + i64::from(target.height);

    let o_left = i64::from(other.x);
    let o_right = o_left + i64::from(other.width);
    let o_top = i64::from(other.y);
    let o_bottom = o_top + i64::from(other.height);

    match edge {
        Edge::Left if o_right == t_left && o_top < t_bottom && t_top < o_bottom => {
            Some(Edge::Right)
        }
        Edge::Right if o_left == t_right && o_top < t_bottom && t_top < o_bottom => {
            Some(Edge::Left)
        }
        Edge::Top if o_bottom == t_top && o_left < t_right && t_left < o_right => {
            Some(Edge::Bottom)
        }
        Edge::Bottom if o_top == t_bottom && o_left < t_right && t_left < o_right => {
            Some(Edge::Top)
        }
        _ => None,
    }
}

/// Resizes `id`'s `edge` by `delta_px`.
///
/// If `id` belongs to a [`GroupId`], traverses the full transitive connected seam component
/// of windows in that same [`GroupId`] along `id`'s pre-resize `edge` coordinate line and
/// moves each member's seam-facing edge by `delta_px` so zero gap/overlap remains along the
/// seam. Aborts atomically with [`LayoutError::Blocked`] if `id` or any transitive seam
/// member violates `min_size` or leaves `screen_bounds`, leaving unbonded and disconnected
/// windows untouched.
pub fn resize_floating_seam(
    windows: &[FloatingWindow],
    id: TileId,
    edge: Edge,
    delta_px: i32,
    min_size: (u32, u32),
    screen_bounds: PixelRect,
) -> Result<Vec<FloatingWindow>, LayoutError> {
    let Some(target_idx) = windows.iter().position(|w| w.id == id) else {
        return Err(LayoutError::TileNotFound(id));
    };

    let target = windows[target_idx];
    let mut next = windows.to_vec();

    if let Some(group) = target.group {
        let mut visited = vec![false; windows.len()];
        visited[target_idx] = true;
        let mut queue = VecDeque::from([(target_idx, edge)]);
        let mut component = Vec::new();

        while let Some((curr_idx, curr_edge)) = queue.pop_front() {
            component.push((curr_idx, curr_edge));
            for (other_idx, w) in windows.iter().enumerate() {
                if visited[other_idx] || w.group != Some(group) {
                    continue;
                }
                if let Some(opposing_edge) =
                    shares_opposing_seam(windows[curr_idx].rect, curr_edge, w.rect)
                {
                    visited[other_idx] = true;
                    queue.push_back((other_idx, opposing_edge));
                }
            }
        }

        for (member_idx, member_edge) in component {
            next[member_idx].rect = apply_edge_delta(
                windows[member_idx].rect,
                member_edge,
                delta_px,
                min_size,
                screen_bounds,
            )?;
        }
    } else {
        next[target_idx].rect =
            apply_edge_delta(target.rect, edge, delta_px, min_size, screen_bounds)?;
    }

    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(x: i32, y: i32, width: u32, height: u32) -> PixelRect {
        PixelRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn sticky_snap_modes_free_screen_and_magnetic() {
        let screen = px(0, 0, 5120, 1440);
        // Neighbor window sits at x = 2000..2600, y = 200..600 (away from 5120/12 grid lines).
        let neighbor = px(2000, 200, 600, 400);
        let targets = SnapTargets::with_lattice_lines(screen, 12, 6, vec![neighbor]);
        let threshold = 16;

        // 1. Within 12 px of top-left screen edge.
        let near_screen = px(12, 12, 400, 300);
        assert_eq!(
            snap(near_screen, &targets, threshold, SnapMode::Free),
            near_screen
        );
        assert_eq!(
            snap(near_screen, &targets, threshold, SnapMode::ScreenEdgesOnly),
            px(0, 0, 400, 300)
        );
        assert_eq!(
            snap(near_screen, &targets, threshold, SnapMode::MagneticAll),
            px(0, 0, 400, 300)
        );

        // 2. Within 12 px of neighbor window's right outer edge (x = 2600) and top edge (y = 200).
        let near_neighbor = px(2612, 212, 400, 300);
        assert_eq!(
            snap(near_neighbor, &targets, threshold, SnapMode::Free),
            near_neighbor
        );
        assert_eq!(
            snap(
                near_neighbor,
                &targets,
                threshold,
                SnapMode::ScreenEdgesOnly
            ),
            near_neighbor
        );
        let snapped_neighbor = snap(near_neighbor, &targets, threshold, SnapMode::MagneticAll);
        assert_eq!(snapped_neighbor, px(2600, 200, 400, 300));
        // Flush with neighbor right edge: zero overlap.
        assert_eq!(snapped_neighbor.x, neighbor.x + neighbor.width as i32);

        // 3. Within 12 px of 5120x1440 lattice grid line (col 3 = 1280, row 3 = 720).
        let near_grid = px(1292, 732, 400, 300);
        assert_eq!(
            snap(near_grid, &targets, threshold, SnapMode::Free),
            near_grid
        );
        assert_eq!(
            snap(near_grid, &targets, threshold, SnapMode::ScreenEdgesOnly),
            near_grid
        );
        assert_eq!(
            snap(near_grid, &targets, threshold, SnapMode::MagneticAll),
            px(1280, 720, 400, 300)
        );
    }

    #[test]
    fn edge_bond_coupled_seam_resize_and_min_size_block() {
        let screen = px(0, 0, 5120, 1440);
        let mut windows = vec![
            FloatingWindow {
                id: TileId(1),
                rect: px(680, 200, 600, 500), // right = 1280
                group: None,
            },
            FloatingWindow {
                id: TileId(2),
                rect: px(1280, 200, 500, 500), // left = 1280, right = 1780
                group: None,
            },
            FloatingWindow {
                id: TileId(3),
                rect: px(1280, 200, 400, 500), // unbonded third window
                group: None,
            },
        ];

        assert!(bond_touching(
            &mut windows,
            TileId(1),
            TileId(2),
            GroupId(7)
        ));
        assert_eq!(windows[0].group, Some(GroupId(7)));
        assert_eq!(windows[1].group, Some(GroupId(7)));
        assert_eq!(windows[2].group, None);

        // Resize left window's Right edge by +120 -> seam moves from 1280 to 1400.
        let resized =
            resize_floating_seam(&windows, TileId(1), Edge::Right, 120, (300, 200), screen)
                .expect("coupled seam resize should succeed");

        assert_eq!(resized[0].rect, px(680, 200, 720, 500));
        assert_eq!(resized[1].rect, px(1400, 200, 380, 500));
        assert_eq!(resized[0].rect.x + resized[0].rect.width as i32, 1400);
        assert_eq!(resized[1].rect.x, 1400);
        // Unbonded third window remains untouched.
        assert_eq!(resized[2].rect, windows[2].rect);

        // Resizing past neighbor's min_size (380 - 100 = 280 < 300) aborts atomically.
        let before = resized.clone();
        let err = resize_floating_seam(&resized, TileId(1), Edge::Right, 100, (300, 200), screen)
            .unwrap_err();
        assert_eq!(err, LayoutError::Blocked);
        assert_eq!(resized, before);
    }

    #[test]
    fn snap_tie_breaks_screen_over_window_over_grid_then_smaller_coord() {
        let targets = SnapTargets {
            screen_bounds: px(0, 0, 1000, 800),
            window_rects: vec![px(20, 0, 200, 200)], // left = 20
            vertical_grid_lines: vec![20, 420],
            horizontal_grid_lines: vec![],
        };
        // Window at x = 10, width = 400: distance to screen left (0) is 10, distance to window left (20) is 10.
        // Screen wins over window.
        let r = px(10, 100, 400, 200);
        assert_eq!(
            snap(r, &targets, 16, SnapMode::MagneticAll),
            px(0, 100, 400, 200)
        );

        // Equidistant between window edge (x = 220, delta = -10) and grid line (x = 240, delta = +10).
        // Window wins over grid line.
        let targets2 = SnapTargets {
            screen_bounds: px(0, 0, 2000, 800),
            window_rects: vec![px(20, 0, 200, 200)], // right = 220
            vertical_grid_lines: vec![240],
            horizontal_grid_lines: vec![],
        };
        let r2 = px(230, 100, 400, 200);
        assert_eq!(
            snap(r2, &targets2, 16, SnapMode::MagneticAll),
            px(220, 100, 400, 200)
        );
    }

    #[test]
    fn t_junction_transitive_seam_resize_and_atomic_block() {
        let screen = px(0, 0, 5120, 1440);
        let group = Some(GroupId(9));
        let mut windows = vec![
            FloatingWindow {
                id: TileId(1),
                rect: px(0, 0, 500, 500),
                group,
            },
            FloatingWindow {
                id: TileId(2),
                rect: px(500, 0, 500, 250),
                group,
            },
            FloatingWindow {
                id: TileId(3),
                rect: px(500, 250, 500, 250),
                group,
            },
            FloatingWindow {
                id: TileId(4),
                rect: px(500, 700, 500, 200),
                group,
            },
        ];

        // 1. Positive delta moves W1, W2, and transitive sibling W3 to x = 600; W4 stays untouched.
        let resized_pos =
            resize_floating_seam(&windows, TileId(2), Edge::Left, 100, (200, 150), screen)
                .expect("positive transitive seam resize should succeed");
        assert_eq!(resized_pos[0].rect, px(0, 0, 600, 500));
        assert_eq!(resized_pos[1].rect, px(600, 0, 400, 250));
        assert_eq!(resized_pos[2].rect, px(600, 250, 400, 250));
        assert_eq!(resized_pos[3].rect, px(500, 700, 500, 200));

        // 2. Negative delta moves W1, W2, and transitive sibling W3 to x = 400; W4 stays untouched.
        let resized_neg =
            resize_floating_seam(&windows, TileId(2), Edge::Left, -100, (200, 150), screen)
                .expect("negative transitive seam resize should succeed");
        assert_eq!(resized_neg[0].rect, px(0, 0, 400, 500));
        assert_eq!(resized_neg[1].rect, px(400, 0, 600, 250));
        assert_eq!(resized_neg[2].rect, px(400, 250, 600, 250));
        assert_eq!(resized_neg[3].rect, px(500, 700, 500, 200));

        // 3. Shrinking W3 so delta +100 violates min_size (250 - 100 = 150 < 200) aborts atomically.
        windows[2].rect = px(500, 250, 250, 250);
        let err = resize_floating_seam(&windows, TileId(2), Edge::Left, 100, (200, 150), screen)
            .unwrap_err();
        assert_eq!(err, LayoutError::Blocked);
    }

    #[test]
    fn unbond_clears_target_and_singleton_survivors() {
        // 1. Unknown or unbonded window returns false.
        let mut pair = vec![
            FloatingWindow {
                id: TileId(1),
                rect: px(0, 0, 400, 400),
                group: None,
            },
            FloatingWindow {
                id: TileId(2),
                rect: px(400, 0, 400, 400),
                group: None,
            },
        ];
        assert!(!unbond(&mut pair, TileId(99)));
        assert!(!unbond(&mut pair, TileId(1)));

        // 2. Bond 2 windows -> unbond clears both to None (no orphan singleton GroupId).
        assert!(bond_touching(&mut pair, TileId(1), TileId(2), GroupId(5)));
        assert!(unbond(&mut pair, TileId(1)));
        assert_eq!(pair[0].group, None);
        assert_eq!(pair[1].group, None);

        // 3. Bond 3 collinear windows A-B-C:
        //    - unbond middle B clears A, B, and C (no touching multi-window component remains).
        let mut triple = vec![
            FloatingWindow {
                id: TileId(1),
                rect: px(0, 0, 300, 400),
                group: None,
            },
            FloatingWindow {
                id: TileId(2),
                rect: px(300, 0, 300, 400),
                group: None,
            },
            FloatingWindow {
                id: TileId(3),
                rect: px(600, 0, 300, 400),
                group: None,
            },
        ];
        assert!(bond_touching(&mut triple, TileId(1), TileId(2), GroupId(7)));
        assert!(bond_touching(&mut triple, TileId(2), TileId(3), GroupId(7)));

        let mut split_middle = triple.clone();
        assert!(unbond(&mut split_middle, TileId(2)));
        assert_eq!(split_middle[0].group, None);
        assert_eq!(split_middle[1].group, None);
        assert_eq!(split_middle[2].group, None);

        //    - unbond end C keeps A-B bonded under GroupId(7).
        assert!(unbond(&mut triple, TileId(3)));
        assert_eq!(triple[0].group, Some(GroupId(7)));
        assert_eq!(triple[1].group, Some(GroupId(7)));
        assert_eq!(triple[2].group, None);

        // 4. Splitting a 5-window chain A-B-C-D-E on C keeps A-B on GroupId(7) and assigns
        //    a fresh non-colliding GroupId (above unrelated GroupId(10)) to D-E.
        let mut five_chain = vec![
            FloatingWindow {
                id: TileId(1),
                rect: px(0, 0, 200, 400),
                group: Some(GroupId(7)),
            },
            FloatingWindow {
                id: TileId(2),
                rect: px(200, 0, 200, 400),
                group: Some(GroupId(7)),
            },
            FloatingWindow {
                id: TileId(3),
                rect: px(400, 0, 200, 400),
                group: Some(GroupId(7)),
            },
            FloatingWindow {
                id: TileId(4),
                rect: px(600, 0, 200, 400),
                group: Some(GroupId(7)),
            },
            FloatingWindow {
                id: TileId(5),
                rect: px(800, 0, 200, 400),
                group: Some(GroupId(7)),
            },
            FloatingWindow {
                id: TileId(6),
                rect: px(0, 600, 200, 200),
                group: Some(GroupId(10)),
            },
        ];
        assert!(unbond(&mut five_chain, TileId(3)));
        assert_eq!(five_chain[0].group, Some(GroupId(7)));
        assert_eq!(five_chain[1].group, Some(GroupId(7)));
        assert_eq!(five_chain[2].group, None);
        assert_eq!(five_chain[3].group, Some(GroupId(11)));
        assert_eq!(five_chain[4].group, Some(GroupId(11)));
        assert_eq!(five_chain[5].group, Some(GroupId(10)));
    }
}
