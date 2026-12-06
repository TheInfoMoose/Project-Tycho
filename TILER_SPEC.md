# Adaptive Grid Tiler (`tycho-tiler`): Behavior Spec (draft 2)

Status: draft 3, aligned with `docs/DE_ARCHITECTURE.md` (custom `smithay` compositor `tycho-compositor`, instant snaps with zero animations, multi-aspect adaptive lattices, distinct Slippery vs. Sticky modes). Open items are listed at the end.
Scope: a standalone layout engine (pure Rust crate) plus the integration duties it leaves to `tycho-compositor`.

## 1. Goals, Modes, and Friction Points Addressed

`tycho-tiler` models two separate toggled workspace/window behaviors (originating from COSMIC DE's tiled-workspace vs. floating-window toggle, generalized to be compositor-agnostic):

- **Slippery Tiles (Tiled Workspace Mode):** Replaces rigid binary-tree tiling with explicit adaptive grid rules, push-slide-settle edge resizing, and slot-jump movement.
- **Sticky Tiles (Floating Window Mode):** Normal floating windows outside the tiled layout with screen-edge snapping, **plus holding a modifier to magnetically stick a window to the edge of another window (tiled or floating) or a grid line rather than only screen edges**, with optional coupled edge-bonded seam resizing (`EdgeBond` / `group`).

Friction points addressed:
- Tile scale rotation logic is replaced by explicit grid rules.
- A single window is never automatically fullscreen.
- Tiles are sized sensibly across full-spectrum displays (`32:9` `5120×1440`, `21:9`, and `16:9` / `16:10` HiDPI).
- Tiles can be stacked from the left, right or bottom at will.
- Floating windows can snap to more than corners and screen bounds.
- Startup layout is configurable, so apps open where the user wants them.

## 2. Coordinate System & Adaptive Monitor Profiles

- All layout coordinates are integers with origin at **bottom-left**, **y pointing up**.
- A rectangle is `(x0, y0, x1, y1)`, half-open: it covers `x0 <= x < x1` and `y0 <= y < y1`.
- Output monitors select an **Adaptive Lattice Profile** by aspect ratio (with HiDPI scaling applied by the display/compositor adapter):
  - **Super-Ultrawide (`32:9`, `aspect >= 2.6`, e.g., `5120×1440` — reference profile):**
    - Internal lattice: **12 columns × 6 rows**.
    - Default grid: `4×2` cells, so one cell is **3×3 units** (`1280×720`, 16:9).
    - Resize grid: `6×3` cells, so one cell is **2×2 units** (`853×480`, 16:9).
    - On `5120×1440`, one unit is about `426.67 × 240 px`. Pixel rounding is the adapter's job.
    - **Optional Virtual-Zone Presets** (all divide `12` columns evenly): Cockpit `[3 | 6 | 3]` (`25% | 50% | 25%`), Triple Equal `[4 | 4 | 4]` (`33% | 33% | 33%`), and Dual 16:9 `[6 | 6]` (`50% | 50%`).
  - **Wide (`21:9`, `1.9 <= aspect < 2.6`, e.g., `3440×1440`):** **12 columns × 6 rows** integer lattice, default cell **4×3 units** (`3×2` default grid; also supports `[6 | 6]` and `[4 | 4 | 4]`), resize/minimum cell **2×2 units** (`6×3` resize grid).
  - **Standard (`16:9` / `16:10`, `aspect < 1.9`, e.g., 1080p / 4K / Retina HiDPI):** **6 columns × 6 rows** integer lattice, default cell **3×3 units** (`2×2` default grid = 50% width × 50% height without narrow slivers), resize/minimum cell **2×2 units** (`3×3` resize grid).

## 3. Data model

- `Tile { id, rect, group: Option<GroupId> }`. `group` is reserved for optional Sticky Tiles coupled edge-bond grouping (`EdgeBond`, §4.5) and unused in Slippery tiled operations.
- `Layout { tiles }`, one per workspace.
- Every operation is a pure function: layout and request in, new layout and an ordered `Vec<Move>` out, or `Blocked`.
- `Move { tile, from, to, cause }` records the exact layout delta for deterministic testing, debugging, and compositor state updates (applied as **instant snaps**, never animated).
- Operations are **atomic**: compute the whole result first, commit only if valid, otherwise change nothing.
- Postconditions for every committed result: no overlaps, all tiles in bounds.

## 4. Operations

### 4.1 `place` (new window)

- The first window goes to the user-configured default rect. Out of the box that is top-left 3x3: `(0, 3, 3, 6)`.
- If that rect is occupied, scan every integer position in reading order (top row first, left to right) for the first free spot of the same size.
- If none fits, step down the size ladder to the minimum 2x2 and scan again.
- If still none, return `NoFit`.
- Default size and location are user-configurable.

### 4.2 `resize(layout, id, edge, direction)`

- Only the active tile's rect changes directly. Neighbors are pushed, never rescaled.
- Each press snaps the selected `edge` (`Top`, `Left`, `Bottom`, `Right`) to the **next 6x3 line** in `direction` (a step can be 1 or 2 units).
- Minimum size is one 6x3 cell (2x2 units). Maximum is the full grid.
- Keybind / edge-selection mapping:
  - `Meta + W/A/S/D` selects the edge (`W` = Top, `A` = Left, `S` = Bottom, `D` = Right).
  - Arrow keys move the selected edge in that direction (e.g., `Meta + W + Up` moves the top edge up to grow; `Meta + W + Down` moves the top edge down to shrink).
- Displacement of any tile the new rect overlaps, applied in order:
  1. **Push** it in the direction of the key if there is room, cascading through further tiles.
  2. Else **slide** it sideways into free space, away from the active tile, by the minimum shift that clears it. Fallback when ambiguous: toward the nearest screen side (open item 2). Tiles it then overlaps are displaced by the same rule.
  3. Then **settle**: the slid tile falls downward until it rests on a tile or the floor. Settle applies only to tiles moved by this operation.
- If any displaced tile has no valid move, the whole operation is `Blocked`.
- Shrinking never drags neighbors along and never auto-restores earlier moves.

### 4.3 `move(layout, id, direction)`

- Slot jump: the active tile moves by **its own size** along that axis.
- Every tile it overlaps afterwards shifts by the active tile's displacement in the opposite direction.
- A tile that then overlaps a third tile shifts the third by the same vector (cascade, repeat until stable).
- If a shifted tile overlaps the **active** tile, or anything leaves the screen, the move is `Blocked`.
- No gravity and no settle: relative positions are preserved. Unequal sizes leave gaps; that is accepted.
- Free space moves the same way (the active tile just jumps its own size).

### 4.4 `edge_jump(layout, id, direction)`

- Repeat `move` until blocked.
- The last step clamps to the screen edge when the remaining distance is shorter than the tile. Displaced tiles in a clamped step shift by the active tile's actual displacement.

### 4.5 `snap` & Edge-Bonding (Sticky Tiles — Floating Window Mode)

- Sticky Tiles operates on **floating windows** (outside the tiled Slippery `Layout`) and acts as the counterpart to Slippery Tiles' tiled workspace mode:
  - **Magnetic Snap (`snap(rect, targets, threshold) -> Rect`):** Functions like standard screen-edge snapping with the added ability to hold a modifier to stick/snap a floating window to the edges of other tiles (tiled or floating) and active grid lines rather than only screen edges. Default floating drag without the modifier remains free.
  - **Optional Coupled Edge-Bond Resize (`EdgeBond` / `group`):** Floating windows bonded along a shared seam (`Left<->Right` or `Top<->Bottom`) may optionally couple edge resizes so growing/shrinking the bonded seam proportionally resizes the bonded neighbor(s) to preserve zero gap/overlap along that seam, leaving unbonded floating and Slippery windows untouched.
- Popups and dialogs remain floating.

### 4.6 Startup profile

- Entry: `{ match: app_id (+ optional title pattern), rect, workspace, command? }`.
- Engine: `resolve(profile, app_id, nth_window_of_that_app) -> Option<Rect>`.
- Launching commands belongs to the session layer, not the crate.
- Same-`app_id` windows are told apart by map order (this is a guess, verify against the compositor).

### 4.7 Fullscreen policy

- Never automatic, including a lone window.
- Honor an app's own fullscreen request (movies, games) and a user toggle keybind.
- Per-app override can come later.

### 4.8 Overflow

- On `NoFit`, the adapter tries existing workspaces in order, then the trailing spare workspace.
- Config toggle: float the window instead.

## 5. Compositor Duties (outside the crate)

- Keybinds for resize, move and edge jump, all user-configurable.
- Applying the resulting `Layout` immediately as **instant snaps** (zero animations).
- Creating or finding workspaces and notifying the user of overflow.
- Pixel rounding, fullscreen handling, launching startup profile apps.
- Consumer: `tycho-compositor` (custom Rust `smithay` compositor per `docs/DE_ARCHITECTURE.md`), keeping `tycho-tiler` strictly decoupled from Wayland/Smithay dependencies.

## 6. Crate rules

- No Wayland, Smithay or Cosmic dependencies in the crate. CI check that it builds without them.
- Deterministic: same input gives the same output.
- Property tests: no overlaps, in bounds, atomic, deterministic.

## 7. Test cases (12x6 coordinates, y up)

**T1: resize with slide and settle.** `a (0,0,4,2)`, `b (0,2,4,6)`, `c (4,0,8,4)`; press up on `a`.
- `a` becomes `(0,0,4,4)`. `b` cannot push up (screen top), so it slides right to `(4,2,8,6)`.
- That overlaps `c`, so `c` slides right to `(8,0,12,4)`. `b` then settles to `(4,0,8,4)`.
- Expected: `a (0,0,4,4)`, `b (4,0,8,4)`, `c (8,0,12,4)`.

**T2: same, with `c` one row tall.** `c (4,0,8,2)`.
- `b` slides to `(4,2,8,6)`, which does not overlap `c`, and rests on `c`. `c` does not move.
- Expected: `a (0,0,4,4)`, `b (4,2,8,6)`, `c (4,0,8,2)`.

**T3: resize blocked.** A resize whose displaced tile has no room in any direction leaves the layout unchanged.

**T4: resize snapping.** Tile `(0,0,3,3)`, press right: becomes `(0,0,4,3)`, then `(0,0,6,3)`.

**T5: minimum size.** Shrinking below 2x2 is `Blocked`.

**T6: place order.** First window `(0,3,3,6)`, second `(3,3,6,6)`, then `(6,3,9,6)`, `(9,3,12,6)`, then the bottom row `(0,0,3,3)`.

**T7: place downscale.** Only a 2x2 hole remains: the new window takes it. No hole: `NoFit`.

**T8: equal swap.** `A (0,3,3,6)`, `B (3,3,6,6)`; move A right: `A (3,3,6,6)`, `B (0,3,3,6)`.

**T9: unequal swap, gap.** `A (0,3,3,6)`, `B (3,3,5,6)`; move A right: `A (3,3,6,6)`, `B (0,3,2,6)`. Gap at x 2..3.

**T10: edge jump.** Row of A `(0,3,3,6)`, B `(3,3,6,6)`, C `(6,3,9,6)`; edge-jump A right.
- Expected: `B (0,3,3,6)`, `C (3,3,6,6)`, `A (9,3,12,6)`. Free space remains at x 6..9.

**T11: move blocked.** A displaced tile wider than the active tile's step would overlap the active tile: `Blocked`.

**T12: move blocked at screen edge.** Moving right from the rightmost slot is `Blocked`.

## 8. Open items

1. **Resize fixed corner (Resolved):** Replaced fixed-corner assumption with explicit edge selection (`Meta + W/A/S/D` for Top/Left/Bottom/Right) + Arrow keys to move the selected edge (`resize(layout, id, edge, direction)`).
2. **Slide fallback (Resolved):** When both sides are free and the active tile does not decide it, slide toward the nearest screen side.
3. **Sticky modifier (Resolved):** Holding the modifier enables snapping (default floating drag is free).
4. **Wide displaced tile on move (Resolved for v1):** Keep `Blocked` when a displaced tile wider than the active tile's step would overlap the active tile.
5. **Profile matching (Resolved):** Same-`app_id` windows are matched deterministically using a 0-based map-order counter (`nth_window_of_that_app`) tracked by `tycho-compositor`.
6. **Unit rounding (Resolved):** Monotonic boundary rounding (`px(u) = usable_origin + ((u * usable_px + span / 2) / span)` with exact endpoints `0` and `usable_px`, flipping bottom-left lattice Y-up to top-left compositor Y-down) ensures adjacent tiles share identical pixel edges on non-divisible widths such as `5120 / 12`.
7. **Compositor integration (Resolved):** Pivoted from `river-adapter` / `cosmic-adapter` (Spike S1 retired) to the custom `smithay` compositor (`tycho-compositor`) per `docs/DE_ARCHITECTURE.md`. `tycho-compositor` links `tycho-tiler` directly as a pure-Rust layout library crate (`path = "../tycho-tiler"`, zero root Cargo workspace), while `tycho-tiler` stays strictly free of Wayland/Smithay/Cosmic dependencies and commits instant-snap layouts.
8. **Non-32:9 lattice defaults (Resolved):** Primary target is `32:9` (`5120×1440`, `12×6`, default `3×3`, min `2×2`), with built-in fallbacks for `21:9` (`12×6`, default `4×3`, min `2×2`) and `16:9`/`16:10` (`6×6`, default `3×3`, min `2×2`), sharing a unified 2-unit resize quantum across all profiles.
