# Phase 5A.1 review

Range: `e2d2b0b5beafc98209609297c67fa0ec81f6ab16..46fcc7a640ce13d4c68b882ffcae447545f7e41e`

## Independent pass

Changed code files traced in full:
- `components/osd/src/rust_ui.rs` (checked layout math across `width_px >= 240`, scale 1/2 transitions, all 6 `OsdEvent` variants, pixel-buffer tests, and `fmt`/`clippy`/`test` across default, `rust-ui`, `--no-default-features --features rust-ui`, and `--no-default-features` — zero defects found)
- `components/tycho-files/src/fs_core.rs`
- `components/tycho-files/src/ops.rs`
- `components/tycho-files/src/preview.rs`
- `components/tycho-files/src/tui.rs`
- `components/tycho-files/src/main.rs`
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` in both `components/osd` (including `--features rust-ui` and `--no-default-features --features rust-ui`) and `components/tycho-files` (all exited `0`).
- Checked changed code for sensitive data (IPs, hostnames, emails, tokens, real user paths): none found (`testuser` placeholder used in tests).

### Findings

1. **`components/tycho-files/src/tui.rs:264-274` (and `components/tycho-files/src/fs_core.rs:251-261`) — `regression`**
   - **Trigger:** Selecting any unreadable directory (e.g., `/lost+found`, `/root`, or a `chmod 000` directory) in `tycho-files` TUI.
   - **Effect:** `FilesApp::refresh_preview()` clears `self.preview = PreviewContent::Empty` and unconditionally sets `self.needs_reindex = true` whenever `entry.is_dir` and `self.snapshot.preview_dir` does not match `entry.path`. In `index_miller_columns()`, `index_directory(sel, &context_query).await.ok()` swallows the `PermissionDenied` error and returns `preview_dir: None`. When `apply_snapshot()` receives that snapshot and calls `refresh_preview()`, `preview_dir` is still `None`, so `self.needs_reindex = true` is re-armed on every single snapshot delivery — causing an infinite background `IndexWorker` reindex loop (repeatedly re-reading parent, current, and failing child directory) until selection moves away. It also regresses unreadable directory previews from `PreviewContent::Error("cannot read directory: ...")` (at launch commit) to a silent `(empty)`.

2. **`components/tycho-files/src/ops.rs:973-991` — `regression`**
   - **Trigger:** Having non-removable network mounts (`cifs`/`smb3`, `nfs`/`nfs4`, `fuse.sshfs`, `9p`) or non-`/dev/` filesystems (`zfs`, `virtiofs`) mounted outside `mount_root`, or an `overlay` root filesystem at `/` (live ISO / container), when opening the mounts overlay or running `tycho-files --dry-run`.
   - **Effect:** `prioritize_mounts_for_ui()` requires `mount.removable || (!is_virtual_filesystem(&mount.fs_type) && (mount.device.starts_with("/dev/") || mount.mount_point == Path::new("/")))`. Because network and ZFS/virtiofs devices do not begin with `/dev/` (e.g., `//server/share`, `host:/export`, `user@host:/path`, `tank/home`), they are silently dropped even though `is_virtual_filesystem("fuse.sshfs")` explicitly returns `false`. Likewise, `overlay` mounted at `/` is dropped by `!is_virtual_filesystem(&mount.fs_type)`. All of these were visible in the mounts list at the launch commit.

3. **`components/tycho-files/src/ops.rs:855-876` (sibling of `components/tycho-files/src/preview.rs:431-436`) — `old bug`**
   - **Trigger:** Invoking `tycho-files --inspect /path/to/pipe.tar` (or `.tar.gz`/`.tgz`/`.zip`) or calling `ops::inspect_archive()` directly on a FIFO or device node.
   - **Effect:** While `preview::build_preview()` now rejects non-regular files (`!meta.is_file()`) before opening them, `ops::inspect_archive()` still calls `File::open(path)?` without checking `metadata().is_file()`, so a FIFO with an archive extension blocks indefinitely on the `--inspect` path.

4. **`components/tycho-files/src/tui.rs:126-130` — `new defect`**
   - **Trigger:** Constructing `FilesApp::new()` directly with an unnormalized absolute path containing `.` or `..` (e.g., `/tmp/work/..`).
   - **Effect:** `if current_dir.is_absolute() { current_dir } else { resolve_start_dir(&current_dir).unwrap_or(current_dir) }` skips `resolve_start_dir()` for absolute paths, even though `resolve_start_dir()` already handles absolute paths without calling `current_dir()`. Pressing `h` then computes `Path::parent()` lexically on `/tmp/work/..` -> `/tmp/work` instead of `/`. (Does not affect `run_tui()` or `main.rs`, which both call `resolve_start_dir()` unconditionally.)

5. **`components/tycho-files/src/tui.rs:221-237` and `components/tycho-files/src/tui.rs:1382-1404` — `new defect`**
   - **Trigger:** Viewing a Kitty Graphics image preview and resizing the terminal to width >= 48 and height <= 4 (so `preview_rect` is `Some` with `height == 2`, inner `rows == 0`).
   - **Effect:** `sync_preview_to_layout()` skips refreshing when `cols == 0 || rows == 0`, leaving the previously encoded `kitty_sequence: Some(...)` intact, while `sync_kitty_preview()` checks only `app.last_regions.preview.is_some()` and still writes the stale full-size Kitty sequence into the 0-row preview frame.

6. **`components/tycho-files/src/ops.rs:1337-1360` and `components/tycho-files/src/preview.rs:667` — `test defect`**
   - **Trigger:** Reviewing test coverage of `prioritize_mounts_for_ui()` and running `cargo test` in environments without `/usr/bin/mkfifo`.
   - **Effect:** `tycho_files_tar_early_stop_and_mount_prioritization` asserts `!is_virtual_filesystem("fuse.sshfs")` in isolation but never passes a `fuse.sshfs`/`cifs`/`nfs` entry to `prioritize_mounts_for_ui()`, allowing Finding 2 to pass undetected. Separately, `tycho_files_preview_rejects_fifo_special_file_without_blocking` hardcodes `/usr/bin/mkfifo` instead of resolving `mkfifo` from `PATH`.

### Not checked
- Live Wayland compositor rendering of `tycho-osd --rust-ui` (offline ARGB8888 rasterization and unit tests verified only).
- Live interactive terminal (`rio`/Kitty) execution of `tycho-files` TUI and live `tycho-removable-media-ctl` eject execution (`TestBackend` and unit tests verified only).
- Documentation files (`components/osd/README.md`, `docs/baselines/phase5a-rust-ui-eval.md`) — deferred to the post-seal contract pass.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-Step Contract Compliance

- **STEP 5F (`TASK-0151`) — `components/tycho-files/src/{fs_core,ops,preview}.rs`:**
  - All contract requirements, `Must still work` checks, `Drops:` note, and tests implemented verbatim and verified (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all exit `0`).
  - **Origin mapping:**
    - Independent Finding 2 (`ops.rs:973-991`, `prioritize_mounts_for_ui` dropping network/ZFS/`overlay`-root mounts): **Origin = `plan`** (`STEP 5F` Contract §2 literally specified `device.starts_with("/dev/") || mount_point == Path::new("/")` alongside `!is_virtual_filesystem`). Not withdrawn — remains a runtime regression.
    - Independent Finding 3 (`ops.rs:855-876`, `inspect_archive` missing `!meta.is_file()` FIFO guard): **Origin = `pre-existing`** (sibling of `STEP 5F` Contract §3 which guarded `preview::build_preview` only).
    - Independent Finding 6 (`ops.rs:1337-1360`, `preview.rs:667`): **Origin = `plan`** (`STEP 5F` Tests section omitted network mounts from the `prioritize_mounts_for_ui` test input and explicitly specified `/usr/bin/mkfifo`).
- **STEP 5G (`TASK-0152`) — `components/tycho-files/src/{tui,main}.rs`:**
  - All contract requirements, `Must still work` checks (including `tycho-files --dry-run` returning absolute `listing_dir`), and tests implemented verbatim.
  - **Origin mapping:**
    - Independent Finding 1 (`tui.rs:264-274` + `fs_core.rs:251-261`, infinite async reindex loop and lost error message on unreadable directory selection): **Origin = `plan`** (`STEP 5G` Contract §2 specified unconditionally setting `self.preview = PreviewContent::Empty; self.needs_reindex = true;` when `entry.is_dir` and `preview_dir` is absent, without accounting for `index_miller_columns` discarding `read_dir` errors via `.await.ok()` -> `preview_dir: None`). Not withdrawn — remains a high-severity runtime regression.
    - Independent Finding 4 (`tui.rs:126-130`, `FilesApp::new` skipping `resolve_start_dir` for absolute paths): **Origin = `plan`** (`STEP 5G` Contract §2 literally wrote `whenever !current_dir.is_absolute()`).
    - Independent Finding 5 (`tui.rs:221-237, 1382-1404`, `sync_kitty_preview` emitting stale sequence when preview inner dims are `0`): **Origin = `plan`** (`STEP 5G` Contract §2 gated `sync_preview_to_layout` on `cols > 0 && rows > 0` without mirroring the guard in `sync_kitty_preview`).
- **STEP 5H (`TASK-0153`) — `components/osd/src/rust_ui.rs`:**
  - All contract requirements, 4-way feature matrix (`default`, `--no-default-features`, `--no-default-features --features rust-ui`, `--all-features`), and pixel-bounds regression tests implemented cleanly. Zero findings.
- **STEP 5I (`TASK-0154`) — `docs/baselines/phase5a-rust-ui-eval.md`, `components/osd/README.md`:**
  - Restaged deferred `STEP 5E` (`TASK-0148`, `TASK-0149`) cleanly with fixed `grep -qE -- '--benchmark-frames'` gate.
  - All 4 required report sections (`## Scope & Methodology`, `## Empirical Measurements`, `## Toolkit Evaluation Matrix`, `## Per-Slot Recommendation`), empirical offline measurements (`gtk4-ui` vs. `rust-ui` binary size, `ldd`, `VmHWM`, `--benchmark-frames 200` at `240x64` & `320x64`), `iced`/`egui`/`xilem` assessment, offline-vs-live `TASK-0022` boundary, zero sensitive host identifiers, and `components/osd/README.md` updates verified complete. Zero findings.
- **Deferrals & Amendments:** None during Phase 5A.1 (all 4 steps `STEP 5F`–`5I` passed without deferral or amendment; prior `.phased/deferred/5E.md` is resolved by `STEP 5I`).

### Rocket Bench Audit & Hierarchy Check
- `.rocket/` was unchanged in Phase 5A.1.
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`** findings (3 pre-existing informational warnings for unpushed local features on `network`, `sharing`, `tycho-files`).

### Nebulous Lifecycle Stage Check
- `neb --root . stage --json`: `active_phase = "production"` (`208` total, `193` completed, `15` open/pending). Matches plan header `**Nebulous stage:** production`; `git tag -l` has no release tags yet.
- Of the `15` open/pending items in `production`:
  - `10` items were advanced/completed by Phase 5A.1 (`BUG-0142`, `BUG-0143`, `BUG-0144`, `BUG-0145`, `BUG-0146`, `BUG-0147`, `BUG-0148`, `TASK-0148`, `TASK-0149`, `TASK-0150`) — proposed to close (with F1 and F2 filed as follow-up regressions).
  - `5` items remain open in `production` (`FEAT-0006`, `TASK-0003`, `TASK-0022`, `TASK-0023`, `TASK-0024`), which are Phase 5B stabilization/umbrella/research items.
- **Stage transition readiness (`production -> post_production`):** `### Future phases` designates Phase 5B (`post_production`) once Phases 3D–5A are feature-complete. All Phase 3D–5A features and the Phase 5A pure-Rust UI evaluation are now complete; only F1 & F2 (`tycho-files` hardening fixes) plus Phase 5B stabilization/packaging/hardware verification remain. Proposing `production -> post_production` now (carrying over the 5 open items via `neb move` and folding F1 + F2 into the first step of Phase 5B) avoids a `5A.2` sub-phase drift cycle.

## Finding Triage Cards

### F1 — `tycho-files`: Infinite async reindex loop and lost error preview on unreadable directory selection
- **Class:** `regression` (`high`)
- **Origin:** `plan` (`STEP 5G`)
- **Location:** `tycho-files` — `components/tycho-files/src/tui.rs:264-274`, `components/tycho-files/src/fs_core.rs:251-261`
- **Impact:** Concrete runtime regression — selecting any unreadable directory (`/lost+found`, `/root`, `chmod 000`) spins `IndexWorker` endlessly every ~50ms re-indexing parent/current/child and displays `(empty)` instead of an error message.
- **Fix sketch:** Propagate directory preview errors (e.g., `preview_error: Option<(PathBuf, String)>` on `MillerSnapshot` or `Result` wrapper) so `refresh_preview()` displays `PreviewContent::Error` and does not re-arm `needs_reindex` after the snapshot already attempted `entry.path`. Blast radius: 2 files (`fs_core.rs`, `tui.rs`).
- **Recommended disposition:** `[next-phase]` — runtime infinite-loop regression introduced by `STEP 5G`.

### F2 — `tycho-files`: `prioritize_mounts_for_ui` silently drops network (`cifs`/`nfs`/`fuse.sshfs`) and non-`/dev/` (`zfs`/`virtiofs`) mounts and `overlay`-backed `/`
- **Class:** `regression` (`medium`)
- **Origin:** `plan` (`STEP 5F`)
- **Location:** `tycho-files` — `components/tycho-files/src/ops.rs:973-991`
- **Impact:** Concrete runtime regression — SMB/NFS/SSHFS/ZFS mounts outside `/run/media` and `overlay` root (`/`) are hidden from the Mounts drawer and `--dry-run` count, contradicting `is_virtual_filesystem("fuse.sshfs") == false`.
- **Fix sketch:** Retain mounts where `mount.removable || mount.mount_point == Path::new("/") || !is_virtual_filesystem(&mount.fs_type)` (removing the `/dev/` device-prefix restriction for non-virtual filesystems) and add regression assertions for `cifs`/`nfs4`/`fuse.sshfs`/`overlay` `/`. Blast radius: 1 file (`ops.rs`).
- **Recommended disposition:** `[next-phase]` — runtime regression hiding network mounts (directly paired with `components/sharing`).

### F3 — `tycho-files`: `ops::inspect_archive` (`--inspect` CLI path) lacks `!meta.is_file()` FIFO/special-file guard
- **Class:** `old bug` (`low`)
- **Origin:** `pre-existing`
- **Location:** `tycho-files` — `components/tycho-files/src/ops.rs:855-876`
- **Impact:** Concrete runtime hang only when explicitly passing a FIFO with an archive extension to `tycho-files --inspect` or `ops::inspect_archive` directly (TUI preview is already protected by `preview.rs:431`).
- **Fix sketch:** Check `fs::metadata(path)?.is_file()` before `File::open` in `inspect_archive()` and return `FilesError::Archive(...)` for non-regular files. Blast radius: 1 file (`ops.rs`).
- **Recommended disposition:** `[backlog]` — low-severity pre-existing CLI sibling.

### F4 — `tycho-files`: `FilesApp::new` skips `resolve_start_dir` for unnormalized absolute paths (`/tmp/work/..`)
- **Class:** `new defect` (`low`)
- **Origin:** `plan` (`STEP 5G`)
- **Location:** `tycho-files` — `components/tycho-files/src/tui.rs:126-130`
- **Impact:** Direct library-caller edge case only — `main.rs` and `run_tui()` already call `resolve_start_dir()` unconditionally before `FilesApp::new`.
- **Fix sketch:** Replace the `if current_dir.is_absolute()` branch with unconditional `resolve_start_dir(&current_dir).unwrap_or(current_dir)`. Blast radius: 1 file (`tui.rs`).
- **Recommended disposition:** `[backlog]` — minor library hygiene, unreachable from CLI/`run_tui`.

### F5 — `tycho-files`: `sync_kitty_preview` still emits stale Kitty sequence when preview pane has 0 inner rows/cols (`height <= 4`)
- **Class:** `new defect` (`low`)
- **Origin:** `plan` (`STEP 5G`)
- **Location:** `tycho-files` — `components/tycho-files/src/tui.rs:221-237`, `components/tycho-files/src/tui.rs:1382-1404`
- **Impact:** Edge-case visual glitch at terminal height `<= 4` (width `>= 48`) while previewing an image with Kitty Graphics enabled.
- **Fix sketch:** Require `preview_rect.width > 2 && preview_rect.height > 2` in `sync_kitty_preview()` before emitting the sequence (clearing Kitty graphics otherwise). Blast radius: 1 file (`tui.rs`).
- **Recommended disposition:** `[backlog]` — low-severity extreme-height terminal edge case.

### F6 — `tycho-files`: Mount test omits network mounts from `prioritize_mounts_for_ui` and FIFO test hardcodes `/usr/bin/mkfifo`
- **Class:** `test defect` (`low`)
- **Origin:** `plan` (`STEP 5F`)
- **Location:** `tycho-files` — `components/tycho-files/src/ops.rs:1337-1360`, `components/tycho-files/src/preview.rs:667`
- **Impact:** `synthetic/test-only` — network-mount test gap is directly subsumed by F2's fix; `/usr/bin/mkfifo` is standard on Debian/`NovOS` hosts.
- **Fix sketch:** Fold network-mount assertions into F2's test; optionally switch `/usr/bin/mkfifo` to `"mkfifo"` via `PATH`. Blast radius: 2 files (`ops.rs`, `preview.rs`).
- **Recommended disposition:** `[drop]` — mount test gap is covered by F2; `/usr/bin/mkfifo` is valid on Debian/`NovOS`.

## Handoff

- **Verdict:** PASS WITH REGRESSIONS TO FIX (`STEP 5F`–`5I` contracts met; 0 defects in `osd` or `docs/baselines/phase5a-rust-ui-eval.md`; 2 `tycho-files` regressions filed for Phase 5B Step 1).
- **Nebulous stage:** Transitioned `production -> post_production` (`production` 203/203 complete; `post_production` active with 7 open/pending items). Carried over `FEAT-0006`, `TASK-0003`, `TASK-0022`, `TASK-0023`, `TASK-0024` via `neb move`. Update `STEPPED_IMPLEMENTATION_PLAN.md` header `**Nebulous stage:**` to `` `post_production` `` in Phase 5B `phase-plan`.
- **Closed items (10):** `BUG-0142`, `BUG-0143`, `BUG-0144`, `BUG-0145`, `BUG-0146`, `BUG-0147`, `BUG-0148`, `TASK-0148`, `TASK-0149`, `TASK-0150`.
- **Next-phase (`post_production`, `tycho-files`) — fix in Phase 5B Step 1:**
  - `BUG-0154` (`high`): infinite async reindex loop and lost `PreviewContent::Error` when selecting an unreadable directory (`fs_core.rs`, `tui.rs`).
  - `BUG-0155` (`medium`): `prioritize_mounts_for_ui` drops network (`cifs`/`nfs`/`fuse.sshfs`), `zfs`/`virtiofs`, and `overlay` `/` mounts (`ops.rs`).
- **Backlog (`backlog`, `tycho-files`):**
  - `BUG-0156` (`low`): `ops::inspect_archive` (`--inspect`) missing `!meta.is_file()` FIFO guard (`ops.rs`).
  - `BUG-0157` (`low`): `FilesApp::new` skips `resolve_start_dir` for unnormalized absolute paths (`tui.rs`).
  - `BUG-0158` (`low`): `sync_kitty_preview` emits stale sequence when preview inner dims are `0` (`tui.rs`).
- **Deferred steps to re-split:** None (`.phased/deferred/5E.md` resolved by `STEP 5I`).
- **Decisions for Phase 5B `phase-plan`:** Fold `BUG-0154` + `BUG-0155` into Phase 5B's first step alongside `.rocket/` card reconciliation, `NovOS` packaging validation, and `[USER]` `TASK-0022` hardware RAM/VRAM + VRR sign-off before tagging v1.0.
