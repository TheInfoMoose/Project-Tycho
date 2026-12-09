# Phase 4C.1 review

- **Range:** `a15ab5d42642cfc4cb70c617296eb0c5b93b3b5a..bfa1ca6217c883445f734a685213a91ae6b58883`
- **Changed code files:**
  - `components/bar/src/lib.rs`
  - `components/bar/src/sni.rs`
  - `components/bar/src/ui.rs`
  - `components/launcher/src/ui.rs`
  - `components/notifications/src/lib.rs`
  - `components/notifications/src/main.rs`
  - `components/notifications/src/ui.rs`
  - `components/osd/src/main.rs`
  - `components/osd/src/ui.rs`

## Independent pass

### Traced areas
- Verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` exit `0` across `bar`, `launcher`, `notifications`, and `osd`.
- Read all diff hunks in full and traced callers, state writers, error/rollback paths, narrow-width pixel/character budgets, test assertions, sibling loops, and sensitive-data hygiene across all 9 changed files and adjacent crate modules (`bar/src/main.rs`, `osd/src/lib.rs`).
- No sensitive data (real IPs, hostnames, usernames, credentials, tokens, or internal paths) found in any diff hunk.
- No existing test assertions were loosened or deleted.

### Findings

1. **`components/osd/src/ui.rs:78-115` (interacting with `components/osd/src/lib.rs:288-333`) — `new defect`**
   - **Trigger:** `run_compositor_ipc_session_loop_with_backoff` sets a 250ms read timeout (`set_read_timeout`) and calls `read_bounded_line` in a loop, continuing on `ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted`. If a newline-delimited JSON frame arrives across two stream reads separated by a timeout or `EINTR`, `read_bounded_line` consumes the first chunk into its local `buf: Vec<u8>` before `fill_buf()?` returns the error.
   - **Effect:** Continuing discards the already-consumed prefix in `buf`, so the remaining tail is read on the next iteration as malformed JSON and the compositor IPC event (e.g., `ModifiersChanged` / Caps Lock toggle) is silently dropped.
   - **Sibling:** `components/bar/src/ui.rs:346-371` (`spawn_compositor_event_listener`) re-initializes `let mut line = String::new()` inside the read loop and `continue`s on `WouldBlock`/`TimedOut`, dropping any partial line bytes consumed by `read_line` before the timeout (`old bug`).

2. **`components/bar/src/sni.rs:446-468` & `components/bar/src/sni.rs:513-514` — `new defect`**
   - **Trigger:** `spawn_sni_watcher` mutates shared `state` via `guard.register_local_host(std::process::id())` before connecting to the session D-Bus (`Builder::session()...build()`). If D-Bus is unavailable or `org.kde.StatusNotifierWatcher` is already owned, `spawn_sni_watcher` returns `Err(BarError::Dbus(_))` without rolling back `state.hosts`.
   - **Effect:** `SniState::is_host_registered()` falsely reports `true` even though no watcher or local host was registered. Separately, line 513 comments `// Keep the owned D-Bus connection alive if the signal stream terminates.` directly above `drop(connection);`, which actually drops it.

3. **`components/bar/src/sni.rs:255-290` & `components/bar/src/sni.rs:352-380` — `new defect`**
   - **Trigger:** (a) In `apply_fetched_metadata`, when `id` is `Some(non_empty)` and `title` is `None` or whitespace-only, `entry.title` is unconditionally overwritten with `new_id`, even if `entry.title` already holds a real human-readable title rather than the initial `entry.service` fallback. (b) In `register_status_notifier_item`, re-registering an existing item still spawns a new unbounded OS thread (`spawn_sni_metadata_fetch`) performing 4 blocking D-Bus property reads, and completing a metadata fetch does not trigger a bar UI refresh (relying on the 2s periodic poll).
   - **Effect:** A re-registration whose `Title` property fetch transiently fails or returns empty overwrites a valid tray title with the raw `Id`; repeated registrations can spawn unbounded threads; newly registered tray icons/titles wait up to `refresh_interval_ms` (2000ms) to render.

4. **`components/launcher/src/ui.rs:203-214` & `components/notifications/src/ui.rs:102-113` — `new defect`**
   - **Trigger:** Supplying an absolute filesystem path that does not exist on disk (e.g. a stale `.desktop` `Icon=/opt/removed/app.png` or missing notification `app_icon`) to `resolve_icon_source` or `resolve_notification_icon` falls through to `ThemeName("/opt/removed/app.png")` instead of returning the fallback theme icon (`"application-x-executable"`) in launcher or `None` in notifications.
   - **Effect:** Passing a nonexistent absolute path to `gtk4::Image::from_icon_name` causes GTK to render a broken `image-missing` placeholder instead of the launcher fallback icon or a clean iconless notification header.

5. **`components/launcher/src/ui.rs:721-785` & `components/launcher/src/ui.rs:1185-1246` — `new defect`**
   - **Trigger:** User scrolls down in a long App Menu or Spotlight list, then switches category (`populate_list`) or changes search query (`populate_list` / `populate_results`), resetting selection to row `0`.
   - **Effect:** Neither repopulation closure resets `scrolled.vadjustment()` to `0.0` (or calls `scroll_row_into_view`), so row `0` can remain selected off-screen above the visible viewport whenever the repopulated list exceeds viewport height.

6. **`components/osd/src/ui.rs:29-38` & `components/osd/src/ui.rs:822-883` — `test defect`**
   - **Trigger:** `next_reconnect_backoff_ms` is exported and unit-tested in `osd_compositor_ipc_eof_backoff_avoids_spin_loop`, but `run_compositor_ipc_session_loop_with_backoff` never calls it (re-implementing the backoff inline with `Duration`). The live-socket test only exercises immediate-EOF (`received_valid_frame == false`), never exercising valid-frame backoff reset against the real loop.
   - **Effect:** Production backoff logic in `run_compositor_ipc_session_loop_with_backoff` can drift from `next_reconnect_backoff_ms` without failing tests, and the valid-frame reset path is untested end-to-end.

7. **`components/bar/src/ui.rs:343-379` — `old bug`**
   - **Trigger:** In `spawn_compositor_event_listener`, `backoff` is unconditionally reset to `250ms` immediately after `UnixStream::connect` + `SubscribeEvents` write, before receiving any valid IPC frame.
   - **Effect:** If the compositor accepts and immediately closes with EOF, `tycho-bar` reconnects every 250ms indefinitely instead of exponentially backing off to 5s (non-spinning sibling of the OSD EOF backoff defect).

8. **`components/osd/src/main.rs:53-105` — `new defect` / `old bug`**
   - **Trigger:** `-h`/`--help` sets `parsed.show_help = true` without short-circuiting before the new `--send` + `--once` conflict check (so `--send '{}' --once '{}' --help` errors instead of displaying help, unlike `bar` and `notifications`). Pre-existing: `--send` combined with `--dry-run` is not rejected and silently sends to the live socket instead of dry-running.
   - **Effect:** Inconsistent CLI flag handling for `--help` and unintended live IPC send when `--dry-run` is paired with `--send`.

### Not checked
- Live GTK 4 + `gtk4-layer-shell` Wayland surface rendering, pointer/keyboard focus, `FlowBox` wrapping, and `ScrolledWindow` viewport behavior under a running `tycho-compositor` session (headless environment).
- Live D-Bus session bus integration for `StatusNotifierWatcher` / `StatusNotifierItem` (`spawn_sni_watcher`, `spawn_sni_metadata_fetch`, `activate_sni_item`) with real tray applications.
- Unmodified components outside `bar`, `launcher`, `notifications`, and `osd`.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step & Contract Compliance
- **STEP 4Z (`components/bar/src/{lib,sni,ui}.rs` — `BUG-0117`, `BUG-0118`, `BUG-0120`, `BUG-0121`, closes `FEAT-0002`, `TASK-0001`):** Met all `Contract & Behavior`, `Must still work`, and `Tests` requirements (`local_host_service_name`, `parse_sni_status`, `register_local_host`, `apply_fetched_metadata`, `remove_by_owner_keys`, `activate_sni_item`, live watcher local-host registration/metadata fetch/unregister signals/thread park, `StrftimeItems` validation + panic-free `format_clock_at`/`format_clock_safe`, `format_bluetooth_label` + removal of duplicate `" BT"` suffix, `resolve_effective_bar_width` + dynamic `focused_label` width cap + SNI file icon & click worker).
- **STEP 4AA (`components/launcher/src/ui.rs` — `BUG-0122`, `BUG-0123`, `BUG-0124`, closes `FEAT-0011`, `TASK-0004`):** Met all `Contract & Behavior`, `Must still work`, and `Tests` requirements (`AppMenuState::set_selected_index`, `handle_app_menu_key`, `compute_scroll_value_for_row`, `IconSource`/`resolve_icon_source`, `create_icon_widget`, `scroll_row_into_view` on `MoveNext`/`MovePrev`, `connect_row_selected` in App Menu and Spotlight, `button_has_focus` capture-phase `Return` pass-through).
- **STEP 4AB (`components/notifications/src/{lib,ui,main}.rs` — `BUG-0125`, `BUG-0126`, `BUG-0127`, `BUG-0128`, closes `FEAT-0013`):** Met all `Contract & Behavior`, `Must still work`, and `Tests` requirements (`MAX_CONTROL_RESPONSE_BYTES = 524_288`, `FrameTooLarge` wording, `FormattedCard.app_icon`, `NotificationIconSource`/`resolve_notification_icon`, `max_actions_per_row`, `NOTIFICATIONS_CSS` zero-animation `flowbox`/`flowboxchild`, 20px header icon, wrapping `gtk4::FlowBox` actions, `Peekable` non-greedy `--notify-test` + conflicting-action rejection + binary CLI tests).
- **STEP 4AC (`components/osd/src/{ui,main}.rs` — `BUG-0119`, `BUG-0128`, closes `FEAT-0014`):** Met all `Contract & Behavior`, `Must still work`, and `Tests` requirements (`IPC_RECONNECT_INITIAL_MS`, `IPC_RECONNECT_MAX_MS`, `next_reconnect_backoff_ms`, `run_compositor_ipc_session_loop_with_backoff` with interruptible sleep + bounded EOF backoff, `stop_ipc` lifecycle hook in `run_osd_daemon`, `--send`/`--once` conflict rejection + binary CLI tests).
- **Scope, Deferrals, Amendments:** Zero unrequested file modifications (all 9 changed files match the exact union of `ALLOWED_FILES`), zero deferrals, and zero amendments during Phase 4C.1.

### Nebulous Lifecycle Stage Check
- `neb --root . stage --json` reports `active_phase = "production"` (`167/190` completed; `pre_production` `56/56`, `post_production` `0/0`, `backlog` `56` pending).
- Plan header declares `**Nebulous stage:** \`production\``, and `### Future phases` keeps Phase 5A (`tycho-files` + Pure-Rust UI Evaluation) in `production`, deferring `production -> post_production` until Phase 5B (feature-complete DE milestone / release tag). No git tags exist.
- **Stage transition due:** None — remain in `production`.

### Rocket Bench Hierarchy & Audit Check
- `.rocket/` was not modified in Phase 4C.1.
- `rktb --path . audit --strict` exited `0` with zero `[ERROR]` and zero `[WARN] HierarchyDrift` findings (3 unrelated `[WARN]` lines for unpushed local features on `network`, `sharing`, `tycho-files`).
- Non-blocking note: `.rocket/components/notifications.toml` and `.rocket/components/osd.toml` still carry `flags = ["placeholder"]`; leave for Phase 5B `.rocket/` card reconciliation (`TASK-0034`).

### Independent Finding Origins & Duplicate Check
Checked read-only against all 304 `neb` items (`production` + `backlog`): **zero duplicates** found. No independent findings are withdrawn.
- **F1** (`osd/src/ui.rs:78-115`, sibling `bar/src/ui.rs:346-371`): origin **`plan` + `coder`** (`plan` asked for timeout-retry around `read_bounded_line` without `osd/src/lib.rs` in scope; `bar` sibling is `pre-existing`).
- **F2** (`bar/src/sni.rs:446-468, 513-514`): origin **`plan` + `coder`** (`plan` asked to register local host before serving; `coder` omitted failure rollback and left contradictory comment above `drop(connection)`).
- **F3** (`bar/src/sni.rs:255-290, 352-380`): origin **`plan` + `coder`** (`plan` specified `id`-over-`title` fallback without checking existing custom title; `coder` spawns metadata fetch thread on duplicate registrations without dedup or UI refresh).
- **F4** (`launcher/src/ui.rs:203-214`, `notifications/src/ui.rs:102-113`): origin **`plan`** (plan contracts and tests explicitly mapped nonexistent absolute paths to `ThemeName(path)`).
- **F5** (`launcher/src/ui.rs:721-785, 1185-1246`): origin **`plan`** (plan only requested `scroll_row_into_view` on `MoveNext`/`MovePrev`, omitting repopulation scroll reset).
- **F6** (`osd/src/ui.rs:29-38, 822-883`): origin **`plan` + `coder`** (`plan` specified fixed-constant `next_reconnect_backoff_ms` separate from the generic `Duration` loop and only required immediate-EOF in the live socket test).
- **F7** (`bar/src/ui.rs:343-379`): origin **`pre-existing`**.
- **F8** (`osd/src/main.rs:53-105`): origin **`coder`** (`--help` vs conflict check) / **`pre-existing`** (`--send` + `--dry-run`).

## Finding Triage Cards

### F1 — Partial IPC frame bytes dropped on read timeout / `EINTR` (Medium)
- **Class:** `new defect`
- **Origin:** `plan` / `coder` (`bar` sibling: `pre-existing`)
- **Location:** `osd` (`components/osd/src/ui.rs:78-115`, `components/osd/src/lib.rs:288-333`) & `bar` (`components/bar/src/ui.rs:346-371`)
- **Impact:** Runtime — if a newline-delimited compositor IPC JSON frame is split across two reads separated by the 250ms/500ms read timeout or `EINTR`, `read_bounded_line` / `read_line` drops the already-consumed prefix and corrupts that event (e.g., missed Caps Lock OSD or workspace refresh). Low trigger likelihood on local Unix sockets emitting small frames in single writes.
- **Fix sketch:** Maintain a persistent line buffer across `WouldBlock`/`TimedOut`/`Interrupted` retries in `osd/src/ui.rs` (or pass `&mut Vec<u8>` into `read_bounded_line`) and move `let mut line = String::new()` outside the inner retry branch in `bar/src/ui.rs` (2–3 files).
- **Recommended disposition:** `backlog` (`osd` scope, severity `medium`) — non-regression, low local-socket incidence; Phase 4C.1 is already the fix sub-phase for Phase 4C.

### F2 — `spawn_sni_watcher` mutates `SniState` local host before fallible D-Bus setup & misleading `drop(connection)` comment (Low)
- **Class:** `new defect`
- **Origin:** `plan` / `coder`
- **Location:** `bar` (`components/bar/src/sni.rs:446-468, 513-514`)
- **Impact:** Runtime — if session D-Bus connection or `org.kde.StatusNotifierWatcher` bus-name acquisition fails, `SniState::is_host_registered()` falsely remains `true`; line 513 comment contradicts `drop(connection)`.
- **Fix sketch:** Roll back `local_host` on `Builder::session()` failure (or pass an initialized `SniState` update / guard only after `.build()` succeeds while keeping `is_host_registered()` true before serving), and fix the line 513 comment (1 file).
- **Recommended disposition:** `backlog` (`bar` scope, severity `low`) — non-blocking edge state when D-Bus is already unavailable.

### F3 — `apply_fetched_metadata` clobbers custom title on re-register & duplicate registrations spawn unbounded fetch threads without UI refresh (Low)
- **Class:** `new defect`
- **Origin:** `plan` / `coder`
- **Location:** `bar` (`components/bar/src/sni.rs:255-290, 352-380`)
- **Impact:** Runtime — re-registering an existing SNI item with an empty/failed `Title` read overwrites a previously fetched title with `Id`; repeated registrations spawn redundant blocking D-Bus threads without deduping, and fetched metadata waits up to 2s (`refresh_interval_ms`) to render.
- **Fix sketch:** Only fall back `entry.title = new_id` when `entry.title.is_empty() || entry.title == entry.service`, return an `inserted: bool` flag from `register_item` to skip duplicate thread spawns, and notify the bar refresh atomic flag when metadata updates (2 files).
- **Recommended disposition:** `backlog` (`bar` scope, severity `low`) — minor tray polish; baseline SNI registration, metadata fetch, and click activation work.

### F4 — Nonexistent absolute icon paths fall through to `ThemeName(abs_path)` instead of fallback / omission (Low)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `launcher` (`components/launcher/src/ui.rs:203-214`) & `notifications` (`components/notifications/src/ui.rs:102-113`)
- **Impact:** Runtime — stale `.desktop` `Icon=/opt/missing.png` or missing notification `app_icon` passes an absolute path to `gtk4::Image::from_icon_name`, rendering GTK's `image-missing` placeholder instead of `"application-x-executable"` (launcher) or omitting the icon (notifications).
- **Fix sketch:** When `Path::new(trimmed).is_absolute() && !path.is_file()`, return `IconSource::ThemeName(fallback.to_owned())` in `launcher` and `None` in `notifications`, updating unit tests (2 files).
- **Recommended disposition:** `backlog` (`launcher` scope, severity `low`) — minor cosmetic degradation only on broken/stale absolute icon paths.

### F5 — Repopulating launcher list on category switch or search change does not reset scroll position to row 0 (Low)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `launcher` (`components/launcher/src/ui.rs:721-785, 1185-1246`)
- **Impact:** Runtime — scrolling down in App Menu or Spotlight and then switching category or changing query resets selection to row 0 while leaving `ScrolledWindow` scrolled down, placing the selected row off-screen above the viewport.
- **Fix sketch:** Capture `scrolled.clone()` in `populate_list` and `populate_results` and call `scrolled.vadjustment().set_value(0.0)` when repopulating (1 file).
- **Recommended disposition:** `backlog` (`launcher` scope, severity `low`) — minor UX polish; arrow-key `Up`/`Down` auto-scroll works.

### F6 — `next_reconnect_backoff_ms` unused by production loop & live socket test omits valid-frame reset path (Low)
- **Class:** `test defect`
- **Origin:** `plan` / `coder`
- **Location:** `osd` (`components/osd/src/ui.rs:29-38, 125-131, 822-883`)
- **Impact:** Synthetic/test-only — `run_compositor_ipc_session_loop_with_backoff` duplicates backoff math inline rather than calling `next_reconnect_backoff_ms`, and the live socket test only covers immediate-EOF (`received_valid_frame == false`).
- **Fix sketch:** Drive the session loop through a shared backoff helper and add a second test phase sending a valid JSON frame before EOF to verify backoff reset (1 file).
- **Recommended disposition:** `backlog` (`osd` scope, severity `low`) — test-hygiene improvement; EOF spin-loop regression is already covered by the live test.

### F7 — `bar` compositor event listener resets backoff to 250ms before receiving a valid frame (Low)
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `bar` (`components/bar/src/ui.rs:343-379`)
- **Impact:** Runtime — if `tycho-compositor` accepts and immediately closes with EOF, `tycho-bar` reconnects every 250ms indefinitely instead of backing off to 5s (non-spinning since it still sleeps 250ms).
- **Fix sketch:** Track `received_valid_frame` inside `spawn_compositor_event_listener` and only reset `backoff = Duration::from_millis(250)` after a valid JSON event line is parsed (1 file).
- **Recommended disposition:** `backlog` (`bar` scope, severity `low`) — pre-existing low-impact reconnect jitter.

### F8 — `tycho-osd` `--help` fails when combined with conflicting flags and `--send --dry-run` is not rejected (Low)
- **Class:** `new defect` / `old bug`
- **Origin:** `coder` (`--help`) / `pre-existing` (`--send --dry-run`)
- **Location:** `osd` (`components/osd/src/main.rs:53-105`)
- **Impact:** Runtime — `tycho-osd --send '{}' --once '{}' --help` errors instead of printing usage (unlike `bar` and `notifications`), and `tycho-osd --send '{}' --dry-run` silently sends to the live OSD socket instead of rejecting or dry-running.
- **Fix sketch:** Short-circuit `-h`/`--help` immediately in `parse_args` and reject `parsed.send_json.is_some() && parsed.dry_run` with `OsdError::Validation` (1 file).
- **Recommended disposition:** `backlog` (`osd` scope, severity `low`) — minor CLI edge case.

## Handoff

- **Verdict:** PASS — Phase 4C.1 (`STEP 4Z`, `4AA`, `4AB`, `4AC`) met all contracts with zero regressions and all 4 shell chrome crates passing fmt/clippy/test (`default` + `--no-default-features`).
- **Nebulous stage:** `production` (no stage transition executed; Phase 5A remains in `production`, transition to `post_production` scheduled for Phase 5B).
- **Closed items (18):** `BUG-0117`–`BUG-0128`, `FEAT-0002`, `TASK-0001`, `FEAT-0011`, `TASK-0004`, `FEAT-0013`, `FEAT-0014`; `.rocket/` synced via `rktb pull` (`rktb audit --strict` exit `0`, zero `HierarchyDrift`).
- **Filed `next-phase` items:** None.
- **Filed `backlog` items (8, all `pending`):**
  - `medium`: `BUG-0135` (`osd` + `bar` partial IPC frame dropped on timeout/`EINTR`).
  - `low`: `BUG-0136` (`bar` local host registration before fallible D-Bus build), `BUG-0137` (`bar` SNI metadata title clobber / duplicate fetch spawn), `BUG-0138` (`launcher` + `notifications` missing absolute icon fallback), `BUG-0139` (`launcher` repopulation scroll reset), `TASK-0143` (`osd` unify backoff helper + live reset test), `BUG-0140` (`bar` EOF backoff reset before valid frame), `BUG-0141` (`osd` `--help` conflict short-circuit & `--send --dry-run`).
- **Deferred steps to re-split:** None.
- **Next action:** Start **Phase 5A** (`tycho-files` + Pure-Rust UI Evaluation) via `phase-plan` in a fresh `Neon High` session (or `Carbon` for the pure-Rust UI evaluation spike).


