# Phase 5A review

Range: `e687164e97e39e82556ae812a671efb885f7c3b1..cdb99012922b2039f1f124843da6d1ea99f516fa`

## Independent pass

### Traced scope
- Read every diff hunk across all 16 changed code/config/script files (`components/launcher/src/{lib,spotlight}.rs`, `components/osd/{Cargo.toml,src/{lib,main,rust_ui}.rs}`, `components/tui-suite/{config/slots.toml,bin/tycho-tui-suite-verify.sh}`, `components/tycho-control/src/slots.rs`, `components/tycho-files/{Cargo.toml,src/{lib,main,fs_core,ops,preview,tui}.rs}`).
- Verified all `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` gates (including all 4 feature combinations of `components/osd`: default `gtk4-ui`, `--no-default-features --features rust-ui`, `--all-features`, `--no-default-features`) plus `tycho-tui-suite-verify.sh --self-test`, `tycho-files --dry-run`, and `tycho-osd --benchmark-frames 5`.
- Audited for `yazi` leftovers (`git grep yazi -- components/` returned zero matches) and sensitive data (none found; tests use `testuser` and `/tmp`).

### Findings

1. **F1 (`new defect`) — Default relative starting path (`"."`) breaks Parent Miller column and `h`/`Left` parent navigation**
   - **Location:** `components/tycho-files/src/main.rs:29`, `components/tycho-files/src/fs_core.rs:208-211`, `components/tycho-files/src/tui.rs:339-345`
   - **Trigger:** Running `tycho-files` with no positional `PATH` (including the default launcher invocation `rio -e tycho-files`) or any single-component relative path such as `tycho-files subdir`.
   - **Effect:** `CliArgs::default().path` is `PathBuf::from(".")` (confirmed in `tycho-files --dry-run` outputting `"listing_dir": "."`) and is never resolved against `std::env::current_dir()`. Because `Path::new(".").parent()` is `Some("")` and both `index_miller_columns` and `handle_normal_key('h' | Left)` filter out empty parents, the Parent pane permanently displays `(root)`, the header displays `.`, and `h`/`Left` parent navigation does nothing.

2. **F2 (`new defect`) — `ConfirmDelete` re-computes `active_targets()` on confirmation and mouse events are not blocked during modal modes**
   - **Location:** `components/tycho-files/src/tui.rs:409-416`, `components/tycho-files/src/tui.rs:473-489`, `components/tycho-files/src/tui.rs:566-666`
   - **Trigger:** Pressing `D` on a file to open `InputMode::ConfirmDelete`, then scrolling/clicking in the Current pane (or receiving an async snapshot reordering entries) before pressing `y`.
   - **Effect:** `handle_mouse_event` only guards `InputMode::Mounts` and still dispatches pane clicks/scrolls while in `ConfirmDelete`, `Rename`, or `Filter`. Because `ConfirmDelete` stores no target snapshot and `handle_confirm_delete_key` calls `self.active_targets()` on `y`, `tycho-files` can permanently delete a different file than the one the user confirmed.

3. **F3 (`new defect`) — `IndexWorker` generation ID is discarded in `run_tui`, letting stale async snapshots overwrite navigation**
   - **Location:** `components/tycho-files/src/tui.rs:1242-1247`, `components/tycho-files/src/tui.rs:1272-1278`
   - **Trigger:** Navigating into/out of a directory (`l`/`h`) right after a prior `IndexWorker` result was already pushed into `res_rx`.
   - **Effect:** `run_tui` discards the `u64` generation returned by `worker.request(...)` (`let _ = worker.request(...)`) and ignores `_gen` in `while let Some((_gen, result)) = worker.try_recv()`. Applying an older queued snapshot overwrites `app.current_dir` back to the prior directory.

4. **F4 (`new defect`) — Synchronous I/O in `refresh_preview()`, unbounded `.tar.gz` scan past `max_entries`, and missing `meta.is_file()` guard for special files**
   - **Location:** `components/tycho-files/src/tui.rs:202-227`, `components/tycho-files/src/preview.rs:159-231`, `components/tycho-files/src/preview.rs:392-479`, `components/tycho-files/src/ops.rs:689-729`
   - **Trigger:** Moving cursor (`j`/`k`/scroll) onto a directory before `IndexWorker` finishes, onto a large `.tar.gz` or image, or onto a FIFO/device node with an image/archive extension or non-zero size.
   - **Effect:**
     - Every directory selection change misses `snapshot.preview_dir` and executes synchronous `build_directory_preview` (with ASCII-name-only sorting that conflicts with `FilterQuery::sort_by`), duplicating `IndexWorker` work on the UI thread.
     - `inspect_tar_reader` continues decompressing and scanning the entire tar/gzip stream until EOF even after reaching `max_entries` just to compute `total_entries`, freezing the TUI on large archives.
     - `build_preview` does not check `meta.is_file()` before `is_archive_path` / `is_image_path` / `File::open`, so a named pipe or special device (e.g., `fifo.png`) can hang the UI thread indefinitely.

5. **F5 (`new defect`) — Kitty Graphics preview uses stale pane dimensions on startup and terminal resize**
   - **Location:** `components/tycho-files/src/tui.rs:153`, `components/tycho-files/src/tui.rs:217-226`, `components/tycho-files/src/tui.rs:1259-1262`
   - **Trigger:** Starting `tycho-files` with an image as the first entry, or receiving `Event::Resize` while an image preview is active with Kitty Graphics enabled.
   - **Effect:** `FilesApp::new` encodes the Kitty Graphics sequence with fallback `(36, 18)` before the first layout pass, and `Event::Resize` calls `app.refresh_preview()` *before* `terminal.draw` updates `app.last_regions.preview`. `sync_kitty_preview` then emits an escape sequence with mismatched `c=`/`r=` dimensions that can overflow the preview pane border.

6. **F6 (`new defect`) — Mounts overlay permits ejecting `[fixed]` system mounts and exposes all `/proc/mounts` virtual filesystems**
   - **Location:** `components/tycho-files/src/tui.rs:553-560`, `components/tycho-files/src/ops.rs:902-939`
   - **Trigger:** Opening Mounts (`m`) on a live Linux host (71 mounts reported in `--dry-run`) and pressing `e` while a `[fixed]` mount (e.g., `/dev/nvme0n1p2 -> /`) is selected.
   - **Effect:** `handle_mounts_key` queues `PendingAction::EjectMount` without checking `mount.removable`, invoking `tycho-removable-media-ctl eject` on fixed partitions; virtual mounts (`proc`, `sysfs`, `cgroup2`, `tmpfs`) also bury removable `/run/media` entries in alphabetical path order.

7. **F7 (`new defect`) — Parent pane mouse scroll is undone on the next render frame**
   - **Location:** `components/tycho-files/src/tui.rs:652-661`, `components/tycho-files/src/tui.rs:861-868`
   - **Trigger:** Mouse-scrolling inside the Parent Miller column (`width >= 90`) when the parent directory has more entries than the pane height.
   - **Effect:** `handle_mouse_event` updates `self.parent_scroll`, but `render_parent_pane` unconditionally invokes `adjust_scroll(&mut app.parent_scroll, cur_idx, inner_h)` every frame, immediately snapping the scroll offset back so `current_dir` remains visible.

8. **F8 (`new defect`) — Bulk rename UI splits single-file renames on commas and truncates the active input tail**
   - **Location:** `components/tycho-files/src/tui.rs:509-515`, `components/tycho-files/src/tui.rs:833`, `components/tycho-files/src/tui.rs:850`
   - **Trigger:** Pressing `r` on a single file whose current or new name contains `,`, or editing a rename string longer than `footer_area.width`.
   - **Effect:** `input.split([',', '\n'])` treats a comma inside a single filename as multiple targets and fails with `BulkRenameMismatch`; `truncate_ellipsis` cuts off the right side of the footer where typing and Backspace take effect.

9. **F9 (`new defect`) — Pure-Rust OSD `render_osd_pill_argb8888` clips `value_label` prematurely even when text fits at `scale = 2`**
   - **Location:** `components/osd/src/rust_ui.rs:424-473`
   - **Trigger:** Rendering `OsdEvent::Media { action: "play-pause" }` (`title = "Media"`, `value_label = "play-pause"`) at narrow `240px` (`usable_w = 212`, `max_value_w = 106`) or default `260px` (`usable_w = 232`, `max_value_w = 116`).
   - **Effect:** `needed_2x = 58 + 118 + 12 = 188 <= usable_w`, so `scale = 2` is chosen; yet line 444 caps value width at `usable_w / 2` (`106px` / `116px`) instead of remaining width after `title`, clipping `"PLAY-PAUSE"` (`118px`) to `"PLAY-PAUS"` despite 24–44px of unused gap. At `scale = 1`, 20-char `Media` labels (`119px`) are likewise clipped to 17 chars at `240px`, losing the `"..."` suffix while 77px sits empty.

10. **F10 (`new defect`) — Pure-Rust OSD CLI accepts conflicting `--benchmark-frames` combinations and daemon uses static config width instead of configured surface width**
    - **Location:** `components/osd/src/main.rs:158-168`, `components/osd/src/main.rs:201-219`, `components/osd/src/rust_ui.rs:721-726`, `components/osd/src/rust_ui.rs:910`
    - **Trigger:** Running `tycho-osd --benchmark-frames 10 --backend gtk4` or `--benchmark-frames 10 --dry-run`; or receiving a `zwlr_layer_surface_v1::configure` size differing from `config.width_px`.
    - **Effect:** `--benchmark-frames` silently overrides `--dry-run` and ignores `--backend gtk4`; in the daemon loop, `present_osd_event(applied, effective_width)` computes text character budgets from config width rather than `wayland_state.width`.

11. **F11 (`new defect`) — `CopyConflictPolicy::Overwrite` in `copy_entries`/`move_entries` conflates symlink-to-source with identical path and deletes existing destination before verifying move**
    - **Location:** `components/tycho-files/src/ops.rs:370-380`, `components/tycho-files/src/ops.rs:408-419`
    - **Trigger:** Calling `move_entries` with `CopyConflictPolicy::Overwrite` when `dest_dir/<name>` is a symlink pointing to `src`, or when `move_single_path` fails after `remove_entry_no_follow(&target)`.
    - **Effect:** `resolve_canonical_for_containment` follows symlinks so `src_resolved == dst_resolved` causes `move_entries` to silently skip moving `src` while reporting success; and when overwriting a distinct destination, `target` is removed before `move_single_path` succeeds with no rollback on error.

12. **F12 (`new defect`) — `index_directory` fails the entire listing on per-entry `PermissionDenied` from `symlink_metadata`**
    - **Location:** `components/tycho-files/src/fs_core.rs:138-142`
    - **Trigger:** Opening a directory containing an inaccessible FUSE/special entry (e.g., `/run/user/$UID/gvfs`) where `lstat` returns `EACCES`.
    - **Effect:** `index_directory` only skips `ErrorKind::NotFound` and aborts the whole directory listing on `PermissionDenied`, unlike `preview.rs:176` which skips entries whose `symlink_metadata` fails.

13. **F13 (`test defect`) — TUI and pure-Rust OSD tests miss default relative-path startup, modal mouse guards, and text clipping bounds**
    - **Location:** `components/tycho-files/src/tui.rs:1452-1606`, `components/osd/src/rust_ui.rs:957-1039`
    - **Trigger:** Current test suite passes despite F1, F2, F3, F5, F7, and F9.
    - **Effect:** TUI tests always seed `FilesApp` with an absolute path and never exercise `CliArgs::default()` (`"."`), modal mouse isolation, or `parent_scroll` persistence across redraws; pure-Rust OSD tests only check pixel color presence anywhere in the buffer (`contains(&[...])`) and do not verify non-clipping of `Media` `"play-pause"` or glyph placement bounds.

### Not checked
- Live interactive Wayland compositor rendering of `tycho-osd --backend rust` (`zwlr_layer_shell_v1` SHM surface mapping/unmapping against a running `tycho-compositor` or Sway/Weston session).
- Live interactive PTY rendering of `tycho-files` inside `rio` with real Kitty Graphics image display and real `udisksctl` / `tycho-removable-media-ctl` device ejection.
- Performance/memory behavior on 100k+ entry directories or multi-gigabyte ZIP/tar.gz archives.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 5A (`TASK-0144`, closed — `components/tycho-files` core):** Delivered `Cargo.toml`/`Cargo.lock` (standalone, zero Lua/DDS/Wayland/GTK deps), `lib.rs`, `fs_core.rs`, and `ops.rs` matching all required public types and unit tests. Defects found in blind pass: **F4** (`inspect_tar_reader` scanning past `max_entries`, origin: `coder`), **F11** (`Overwrite` symlink-to-source and delete-before-move, origin: `coder`), and **F12** (`index_directory` failing whole dir on per-entry `PermissionDenied`, origin: `coder`).
- **STEP 5B (`TASK-0145`, closed — `components/tycho-files` preview, TUI & CLI):** Delivered `preview.rs`, `tui.rs`, `main.rs`, and `README.md` with responsive breakpoints and passing headless tests, but exhibits multiple runtime contract gaps:
  - **F1 (contract gap, origin: `plan` + `coder`):** Plan specified default `[PATH] = "."` without noting canonicalization, and coder never resolved relative paths against `current_dir()`, breaking both the `Parent` Miller column and `h`/`Left` parent navigation on default launch.
  - **F2 (contract gap, origin: `plan` + `coder`):** Plan specified `InputMode::ConfirmDelete` as a unit variant without snapshotted targets, and coder omitted modal guards in `handle_mouse_event` and re-read `active_targets()` on `y`, enabling deletion of an unconfirmed entry.
  - **F3 (contract gap, origin: `coder`):** Plan required `IndexWorker` generation cancellation, but `run_tui` discards the returned generation ID (`let _ = worker.request(...)`, `(_gen, result)`), allowing stale snapshots to overwrite navigation.
  - **F4 (contract gap, origin: `coder`):** Plan stated the TUI never blocks on slow directories, but `refresh_preview()` falls through to synchronous `build_directory_preview` on every cursor move onto a directory and `build_preview` lacks a `meta.is_file()` guard for FIFOs/device nodes.
  - **F5 (contract gap, origin: `coder`):** Plan required Kitty Graphics images scaled to `preview_cols`/`preview_rows`, but startup uses fallback `(36, 18)` and `Event::Resize` re-encodes before `terminal.draw` updates `last_regions.preview`.
  - **F6 (contract gap, origin: `plan` + `coder`):** Plan required `parse_proc_mounts` to return all `/proc/mounts` lines sorted by `mount_point` and `e` to eject via `MountActionRunner`; coder did not filter/prioritize removable mounts in the UI or guard `e` on `mount.removable`.
  - **F7 (contract gap, origin: `coder`):** `render_parent_pane` resets `parent_scroll` every frame, undoing parent-pane mouse wheel scrolling.
  - **F8 (`new defect`, origin: `coder`):** Single-file rename splits on commas and right-truncates active typing in the footer.
  - **F13 (`test defect`, origin: `coder`):** Headless TUI test only uses absolute paths and omits modal mouse and scroll-persistence checks.
- **STEP 5C (`TASK-0146`, closed — `file_manager` slot cutover):** Fully met across `tycho-control`, `tui-suite`, and `launcher`. Zero `yazi` leftovers in `components/`; all override tests and `tycho-tui-suite-verify.sh --self-test` pass.
- **STEP 5D (`TASK-0147`, closed — `components/osd` opt-in `rust-ui`):** Met all feature-matrix gates (`default = ["gtk4-ui"]`, `--no-default-features`, `--no-default-features --features rust-ui`, `--all-features`) with zero GTK 4 regressions. Plan referenced `OsdStateMachine` and `config.bottom_margin_px` while existing code uses `OsdDisplayState` and `config.margin_bottom_px`; coder properly matched the existing codebase. Defects found in blind pass:
  - **F9 (contract gap, origin: `coder`):** `render_osd_pill_argb8888` caps `max_value_w = usable_w / 2`, clipping `"play-pause"` at both `240px` and `260px` even when `scale = 2` fits with unused gap.
  - **F10 (`new defect`, origin: `coder` + `plan`):** `--benchmark-frames` silently overrides `--dry-run` and ignores `--backend gtk4` (sibling of existing `backlog/osd` `BUG-0141`), and `run_rust_ui_osd_daemon` uses config `effective_width` instead of compositor-configured `wayland_state.width`.
  - **F13 (`test defect`, origin: `coder`):** `osd_rust_ui_renders_narrow_long_text_alert_and_benchmark` checks pixel presence anywhere in the buffer without verifying text non-clipping bounds.
- **STEP 5E (`TASK-0148`, DEFERRED — benchmark & evaluation report):**
  - Deferred via `.phased/deferred/5E.md` (`orrery: grep defect review needed`). Neon filed `TASK-0149` (`production/osd`, `pending`, `high`): `STEP 5E` `[POST_GATE]` in `STEPPED_IMPLEMENTATION_PLAN.md:7431` runs `grep -qE '--benchmark-frames' components/osd/README.md` without `--` (or `-e`), causing GNU `grep` to exit `2` (`unrecognized option '--benchmark-frames'`).
  - `docs/baselines/phase5a-rust-ui-eval.md` and the `components/osd/README.md` update were reverted (preserved locally in `.git/phased/deferred/5E.patch`). Must be re-staged in `Phase 5A.1` with the fixed `grep -qE -- '--benchmark-frames'` gate.
- **Amendments:** None in `.phased/amendments/`.

### Nebulous lifecycle stage & Rocket Bench check
- **Nebulous stage:** `.tracker/project.toml` has `active_phase = "production"`, matching `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`). Zero git release tags exist. Because `STEP 5E` is deferred and `tycho-files` has high-severity runtime defects (`F1`–`F3`, `F6`), Phase 5A is **not** feature-complete yet; **keep `active_phase = "production"`** through `Phase 5A.1` and transition `production -> post_production` after `Phase 5A.1` completes.
- **Rocket Bench audit:** `rktb --path . audit --strict` exits `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`**. (3 informational `[WARN]` lines note unpushed local features on `network`, `sharing`, and `tycho-files`, which were scaffolded in `STEP 3Z` and have not yet had `rktb push` run.)
- **`Advances:` items to close:** None (`TASK-0144..0147` are already `closed`; `TASK-0148` and `TASK-0149` remain `pending` for `Phase 5A.1`).
- **Duplicate check:** `BUG-0141` (`backlog/osd`) covers existing CLI conflict gaps in `components/osd/src/main.rs` (noted on F10); `TASK-0148`/`TASK-0149` already cover deferred `STEP 5E` (no duplicate filed).

## Finding Triage Cards

### F1 — Default relative `"."` breaks Parent Miller column & `h`/`Left` parent navigation
- **Class:** `contract gap` / `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/main.rs:29`, `src/fs_core.rs:208-211`, `src/tui.rs:339-345`)
- **Impact:** Concrete runtime defect on every default launch (`tycho-files` or Spotlight `rio -e tycho-files`) and single-component relative paths: Parent pane shows `(root)` and `h`/`Left` is dead.
- **Fix sketch:** Resolve `args.path` to an absolute path (`std::env::current_dir()?.join(&path)` + lexical/canonical normalization) in `main.rs`/`run_tui` and `index_miller_columns`. Blast radius: `components/tycho-files/src/{main,fs_core,tui}.rs`.
- **Recommended disposition:** **`next-phase`** (`high` severity, scope `tycho-files` — breaks primary launch path).

### F2 — `ConfirmDelete` re-reads `active_targets()` on `y` & mouse events bypass modal modes
- **Class:** `contract gap` / `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:409-416,473-489,566-666`)
- **Impact:** Concrete runtime data-loss bug: scrolling/clicking or receiving an async snapshot while `ConfirmDelete` is open shifts `selected_index`, causing `y` to permanently delete a different file than confirmed.
- **Fix sketch:** Change `InputMode::ConfirmDelete` to `ConfirmDelete { targets: Vec<PathBuf> }` (snapshotted on `D`), display target count/name from it, and early-return in `handle_mouse_event` when `mode` is `ConfirmDelete`/`Rename`/`Filter`. Blast radius: `components/tycho-files/src/tui.rs`.
- **Recommended disposition:** **`next-phase`** (`high` severity, scope `tycho-files` — destructive data-loss risk).

### F3 — `run_tui` discards `IndexWorker` generation ID, letting stale snapshots revert navigation
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:1242-1247,1272-1278`)
- **Impact:** Concrete runtime race: stale `IndexWorker` result queued in `res_rx` overwrites `app.current_dir` back to the prior directory after `l`/`h` navigation.
- **Fix sketch:** Track `latest_request_gen: u64` in `run_tui` (updated on every `worker.request(...)`) and ignore any `try_recv()` result with `gen < latest_request_gen`. Blast radius: `components/tycho-files/src/tui.rs`.
- **Recommended disposition:** **`next-phase`** (`high` severity, scope `tycho-files` — breaks async navigation integrity).

### F4 — Synchronous directory/archive/special-file I/O on TUI thread & unbounded `.tar.gz` scan
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:202-227`, `src/preview.rs:159-231,392-479`, `src/ops.rs:689-729`)
- **Impact:** Concrete runtime hang/freeze: every cursor move onto a directory runs duplicate synchronous `read_dir`+`lstat` with mismatched sort order; `.tar.gz` inspection decompresses past `max_entries` to EOF; selecting a FIFO/device (e.g. `fifo.png`) blocks the UI thread indefinitely.
- **Fix sketch:** Wait for `IndexWorker` `preview_dir` instead of calling synchronous `build_directory_preview` on miss; stop `inspect_tar_reader` once `entries.len() == max_entries` (marking `truncated = true` on the next entry); reject `!meta.is_file()` in `build_preview` as `PreviewContent::Binary` (special file) before opening. Blast radius: `components/tycho-files/src/{tui,preview,ops}.rs`.
- **Recommended disposition:** **`next-phase`** (`medium` severity, scope `tycho-files` — prevents UI hangs on FIFOs/large archives).

### F5 — Kitty Graphics preview encoded with stale pane dimensions on startup and `Event::Resize`
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:153,217-226,1259-1262`)
- **Impact:** Concrete runtime visual corruption in `rio`: startup image preview encodes at fallback `36x18` cells and resize re-encodes with pre-resize rect before `terminal.draw` updates `last_regions.preview`, overflowing pane borders.
- **Fix sketch:** Track `last_preview_dims: Option<(u16, u16)>` and refresh image previews *after* `terminal.draw` whenever `app.last_regions.preview` dimensions change (including first frame and `Event::Resize`). Blast radius: `components/tycho-files/src/tui.rs`.
- **Recommended disposition:** **`next-phase`** (`medium` severity, scope `tycho-files` — core `rio` Kitty Graphics feature).

### F6 — Mounts overlay permits ejecting `[fixed]` mounts and buries removable drives under virtual mounts
- **Class:** `contract gap` / `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:553-560,1085-1125`, `src/ops.rs:902-939`)
- **Impact:** Concrete runtime safety & UX defect: pressing `e` on a fixed partition invokes `tycho-removable-media-ctl eject` on system disks; 71 `/proc/mounts` virtual filesystems bury `/run/media` drives.
- **Fix sketch:** Guard `KeyCode::Char('e')` on `mount.removable` (showing a status message for fixed mounts) and sort removable mounts first (filtering virtual pseudo-filesystems from the overlay or prioritizing `removable` + real `/dev/` mounts). Blast radius: `components/tycho-files/src/{tui,ops}.rs`.
- **Recommended disposition:** **`next-phase`** (`medium` severity, scope `tycho-files` — prevents fixed-disk eject attempts).

### F9 — Pure-Rust OSD `render_osd_pill_argb8888` prematurely clips `value_label` at `usable_w / 2`
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `osd` (`components/osd/src/rust_ui.rs:424-473`)
- **Impact:** Concrete runtime truncation: `OsdEvent::Media { action: "play-pause" }` renders `"PLAY-PAUS"` at both narrow `240px` and default `260px` widths despite 24–44px of unused gap; 20-char `Media` labels lose their `"..."` suffix at `240px`.
- **Fix sketch:** Compute `title_w = text_width_px(&presentation.title, scale)` and allow `max_value_w = usable_w.saturating_sub(title_w.min(usable_w / 2).saturating_add(min_gap))` so short titles yield unused space to `value_label`. Blast radius: `components/osd/src/rust_ui.rs`.
- **Recommended disposition:** **`next-phase`** (`medium` severity, scope `osd` — small fix alongside `STEP 5E` re-staging).

### F13 — Test blind spots for relative startup, modal mouse guard, scroll persistence, and OSD text bounds
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:1452-1606`), `osd` (`components/osd/src/rust_ui.rs:957-1039`)
- **Impact:** Synthetic/test-only coverage gap: existing tests pass despite F1–F7 and F9.
- **Fix sketch:** Add regression tests covering default relative `"."` resolution, modal `ConfirmDelete` mouse/snapshot isolation, `IndexWorker` stale-generation filtering, post-resize Kitty preview dimensions, fixed-mount eject refusal, and `Media { action: "play-pause" }` full glyph rendering in `render_osd_pill_argb8888`. Blast radius: test modules in `components/tycho-files/src/{tui,preview,ops}.rs` and `components/osd/src/rust_ui.rs`.
- **Recommended disposition:** **`next-phase`** (`medium` severity, scope `tycho-files` — or fold directly into F1–F6/F9 acceptance tests if you prefer `drop` as a standalone tracker item).

### F7 — Parent pane mouse scroll snaps back on next redraw
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:652-661,861-868`)
- **Impact:** Minor UX defect: scrolling the Parent column with the mouse wheel reverts to keeping `current_dir` visible on the next frame.
- **Fix sketch:** Only call `adjust_scroll` for `parent_scroll` when `current_dir` changes (e.g., on `apply_snapshot`/`navigate_to_dir`), not unconditionally inside `render_parent_pane`. Blast radius: `components/tycho-files/src/tui.rs`.
- **Recommended disposition:** **`backlog`** (`low` severity, scope `tycho-files` — non-blocking UI polish).

### F8 — Single-file rename splits on commas and truncates active input tail
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/tui.rs:509-515,833,850`)
- **Impact:** Edge-case UX defect when renaming a single file containing `,` or editing a string wider than the terminal.
- **Fix sketch:** Only split on `,`/`\n` when `targets.len() > 1` (treat input verbatim for single-target rename) and left-truncate long prompt text so the editable tail stays visible. Blast radius: `components/tycho-files/src/tui.rs`.
- **Recommended disposition:** **`backlog`** (`low` severity, scope `tycho-files` — non-blocking UX edge case).

### F10 — `tycho-osd` `--benchmark-frames` ignores `--dry-run`/`--backend gtk4` and daemon uses static config width
- **Class:** `new defect`
- **Origin:** `coder` + `plan`
- **Location:** `osd` (`components/osd/src/main.rs:158-168,201-219`, `src/rust_ui.rs:721-726,910`)
- **Impact:** Minor CLI flag-conflict gap (sibling of existing `backlog/osd` `BUG-0141`) and minor text-budget desync if compositor configures a non-default layer width.
- **Fix sketch:** Reject `--benchmark-frames` with `--dry-run` or `--backend gtk4` in `parse_args`, and pass `wayland_state.width as i32` to `present_osd_event`. Blast radius: `components/osd/src/{main,rust_ui}.rs`.
- **Recommended disposition:** **`backlog`** (`low` severity, scope `osd` — pairs cleanly with existing `BUG-0141`).

### F11 — `CopyConflictPolicy::Overwrite` conflates symlink-to-source and deletes target before move succeeds
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/ops.rs:370-380,408-419`)
- **Impact:** Library-API-only edge case (TUI always uses `CopyConflictPolicy::AutoRename`): overwriting a symlink that points to `src` silently skips moving `src`, and a failed move after `remove_entry_no_follow` loses the overwritten target.
- **Fix sketch:** Compare parent-canonicalized entry paths without dereferencing the final symlink component, and stage/backup overwritten targets before `move_single_path` so failures roll back. Blast radius: `components/tycho-files/src/ops.rs`.
- **Recommended disposition:** **`backlog`** (`low` severity, scope `tycho-files` — not triggered by TUI).

### F12 — `index_directory` fails entire listing on per-entry `PermissionDenied`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-files` (`components/tycho-files/src/fs_core.rs:138-142`)
- **Impact:** Edge-case runtime failure when opening a directory containing an inaccessible FUSE mount (e.g., `/run/user/$UID/gvfs`).
- **Fix sketch:** Skip `ErrorKind::PermissionDenied` alongside `ErrorKind::NotFound` on per-entry `symlink_metadata` (matching `preview.rs:176`). Blast radius: `components/tycho-files/src/fs_core.rs`.
- **Recommended disposition:** **`backlog`** (`low` severity, scope `tycho-files` — rare FUSE edge case).

## Handoff

- **Verdict:** Incomplete — schedule `Phase 5A.1` fix & restage sub-phase (`STEP 5C` clean; `STEP 5A`/`5B`/`5D` have runtime/contract defects; `STEP 5E` deferred on `POST_GATE` grep bug).
- **Nebulous stage:** `production` (unchanged; transition `production -> post_production` after `Phase 5A.1` completes).
- **Rocket Bench:** `rktb audit --strict` exited `0` (zero errors, zero `HierarchyDrift`; `rktb pull` synced 25 components).
- **Next-phase items (`production`, `pending`):**
  - **High:** `BUG-0142` (`tycho-files` default relative `.` breaks Parent column & `h`/`Left`), `BUG-0143` (`ConfirmDelete` re-reads `active_targets()` & modal mouse bypass), `BUG-0144` (`run_tui` discards `IndexWorker` generation ID), `TASK-0149` (pre-filed `STEP 5E` `POST_GATE` missing `--` before `--benchmark-frames`).
  - **Medium:** `BUG-0145` (`refresh_preview` sync dir/FIFO I/O & unbounded tar scan), `BUG-0146` (stale Kitty Graphics dims on startup/resize), `BUG-0147` (Mounts drawer ejects fixed mounts & lists 71 virtual mounts), `BUG-0148` (`osd` `rust-ui` clips `Media` `"play-pause"` at `usable_w / 2`), `TASK-0150` (Phase 5A.1 regression test coverage), `TASK-0148` (deferred `STEP 5E` benchmark & evaluation report).
- **Backlog items (`backlog`, `pending`, `low`):** `BUG-0149` (parent mouse scroll snap-back), `BUG-0150` (single-file comma rename & footer tail truncation), `BUG-0151` (`osd` `--benchmark-frames` flag conflict & static daemon width; pairs with `BUG-0141`), `BUG-0152` (`Overwrite` symlink-to-source & non-atomic delete before move), `BUG-0153` (`index_directory` per-entry `PermissionDenied`).
- **Deferred steps to restage:** `STEP 5E` (`TASK-0148`) — fix `grep -qE -- '--benchmark-frames'` (`TASK-0149`); prior attempt saved in `.git/phased/deferred/5E.patch`.
- **Decisions for next `phase-plan`:** Bundle `BUG-0142`–`BUG-0147` + `TASK-0150` (`tycho-files`), `BUG-0148` (`osd`), and restaged `STEP 5E` (`TASK-0148`/`TASK-0149`) into `Phase 5A.1` (2–3 steps), then advance `production -> post_production` for Phase 5B.
