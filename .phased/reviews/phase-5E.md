# Phase 5E review

Range: `07f475586dff97f730e65849efc8a7b324982a11..128db2e5b2e333ecaeef07c26eefefc146a7be6a`

## Independent pass

### Findings

1. **`components/tui-suite/config/slots.toml:113-118` (and `components/tui-suite/README.md:49`) — `network_tui` default slot invokes unsupported `tycho-control tui --tab network` CLI flag (`new defect`)**
   - **Trigger:** Launching `network_tui` via `tycho-slot-launch network_tui` or `tycho-slot-launch --in-terminal network_tui` against the shipped `components/tui-suite/config/slots.toml` (`command = "tycho-control"`, `args = ["tui", "--tab", "network"]`).
   - **Effect:** `tycho-control tui` (`components/tycho-control/src/main.rs:510-533`) only accepts `--config-dir <DIR>`, `--dry-run`, and `-h`/`--help`; passing `--tab network` fails immediately with `unexpected argument '--tab' for tui`. This also conflicts with `tycho-control`'s own `SlotRegistry::default()` (`components/tycho-control/src/slots.rs:148-153`), which defines `network_tui` as `command = "tycho-network-ctl"`, `args = []`.

2. **`components/launcher/src/spotlight.rs:497-505` & `components/launcher/src/ui.rs:721-727` — Spotlight frecency key mismatch for `[Desktop Action ...]` items (`new defect`)**
   - **Trigger:** Activating any desktop action entry in Spotlight (e.g., `"Chromium — New Incognito Window"`) and later searching for it again.
   - **Effect:** `search_spotlight_with_frecency` (`components/launcher/src/spotlight.rs:497-505`) looks up frecency scores under `action_key = format!("{}::{}", app.id, desktop_action.id)` (e.g., `"chromium.desktop::incognito"`), while `spotlight_frecency_key` (`components/launcher/src/ui.rs:721-727`) records `SpotlightItem::Action(action)` launches under `action.name` (e.g., `"Chromium — New Incognito Window"`). Because write and lookup keys never match, desktop action frecency is never applied to search ranking.

3. **`components/bar/src/ui.rs:658-683` & `components/bar/src/ui.rs:1245-1250` — Multi-monitor `tycho-bar` exits entire process if Wayland closes one monitor's layer surface before GDK emits `monitors::items-changed` (`new defect`)**
   - **Trigger:** Hot-unplugging one monitor in a multi-monitor session when the compositor sends `zwlr_layer_surface_v1.closed` for that monitor's window before GDK's `monitors::items-changed` callback sets `removed.closing.set(true)`.
   - **Effect:** The per-window `connect_close_request` / `connect_destroy` handlers see `!closing_flag.get()`, set `stop_events = true`, and call `main_loop.quit()`, terminating `tycho-bar` on all remaining active monitors instead of removing only the closed monitor's entry and keeping remaining bars alive.

4. **`components/session-entry/systemd/tycho-session.target:4` — `Wants=` references two unshipped systemd user units (`tycho-notifications.service`, `tycho-osd.service`) (`new defect`)**
   - **Trigger:** Activating `tycho-session.target` from the repository's packaged units.
   - **Effect:** `tycho-session.target` declares `Wants=... tycho-notifications.service tycho-osd.service ...`, but neither `components/notifications/` nor `components/osd/` ships a `.service` unit file (whereas `tycho-bar.service`, `tycho-audio.target`, and all 8 plumbing units exist). Because `Wants=` is soft, session startup does not abort, but notifications and OSD services will not auto-start with the session.

5. **`components/session-entry/src/main.rs:438-470` & `components/session-entry/src/main.rs:538-600` — Signal teardown blocks up to 5s on IPC timeout before sending `SIGTERM` to a hung compositor, and ignores signals during startup readiness/profile execution (`new defect`)**
   - **Trigger:** Sending `SIGTERM`, `SIGHUP`, or `SIGINT` to `tycho-session` while (a) `tycho-compositor` is hung/unresponsive on its IPC socket, or (b) `tycho-session` is still inside `wait_for_compositor_ready_for_pid` (up to 10s) or `execute_startup_profile` (up to 1.5s per entry).
   - **Effect:** In (a), `wait_for_compositor_or_signal` calls `send_request(socket, IpcCommand::ExitSession)` (which blocks up to `DEFAULT_IO_TIMEOUT = 5s` in `components/session-entry/src/ipc.rs:21`) before sending `libc::kill(raw_pid, SIGTERM)` and starting the 3s grace timer, extending teardown to ~8s+. In (b), signals installed at line 538 set `SHUTDOWN_REQUESTED`, but neither the readiness loop nor startup profile execution checks `SHUTDOWN_REQUESTED`, delaying teardown until startup completes or times out.

6. **`components/session-entry/src/lib.rs:306-322` — `query_workspace_window_count` conflates IPC errors with `0` windows during `wait_for_map` (`new defect`)**
   - **Trigger:** A transient `GetWorkspaces` IPC error while sampling the pre-spawn `baseline` (`components/session-entry/src/lib.rs:347`) on a workspace that already has `>= 1` windows, followed by a successful post-spawn `GetWorkspaces` poll.
   - **Effect:** `query_workspace_window_count` returns `0` on IPC error, so the first post-spawn poll sees the pre-existing `window_count >= 1 > 0` and exits the wait loop immediately before the newly spawned application maps its window.

7. **`components/bar/src/ui.rs:801-824` — SNI tray rendering does not fall back to `IconPixmap` when `IconName` is non-empty but unresolved in the GTK icon theme (`new defect`)**
   - **Trigger:** An SNI tray client (common in Electron/Qt apps) exports both a custom/app-private `IconName` (absent from the active system GTK icon theme, or relying on unfetched `IconThemePath`) and a valid `IconPixmap`.
   - **Effect:** `apply_snapshot_to_entry` unconditionally enters `if !item.icon_name.is_empty()` and calls `gtk4::Image::from_icon_name(&item.icon_name)`, rendering a broken/missing icon placeholder instead of checking whether the theme has the icon and falling back to `item.icon_pixmap`.

8. **`components/launcher/src/spotlight.rs:483-516` — `[Desktop Action ...]` Spotlight entries drop parent `DesktopEntry.terminal` and `working_dir` (`new defect`)**
   - **Trigger:** Launching a `[Desktop Action ...]` from Spotlight whose parent `.desktop` entry defines `Terminal=true` or `Path=<dir>`.
   - **Effect:** Desktop actions are converted to `SpotlightAction` without `terminal` or `working_dir`, so `build_spotlight_launch_plan` spawns the command directly instead of wrapping it through the configured `terminal` slot or applying `working_dir`.

9. **`components/launcher/src/lib.rs:593-595` & `components/launcher/src/spotlight.rs:261-263` — `tycho-launcher` still hardcodes `-e` for terminal-wrapped launches (`old bug`)**
   - **Trigger:** Swapping the `terminal` slot to a non-`-e` terminal such as `wezterm` (`start --`) or `gnome-terminal`/`kgx` (`--`) (supported by `tycho-slot-launch --in-terminal`) and launching a `Terminal=true` desktop entry or terminal Spotlight builtin action from `tycho-launcher`.
   - **Effect:** `build_desktop_launch_plan` (`components/launcher/src/lib.rs:594`) and `builtin_actions` (`components/launcher/src/spotlight.rs:262`) unconditionally append `"-e"`, causing launch failure on terminals that do not accept `-e` (and passing `TYCHO_TERMINAL_EXEC_FLAG` into child env if set in `[slots.terminal.env]`).

### Verification & Scope Traced

- Read every changed code/config/unit diff in full across `components/bar/`, `components/launcher/`, `components/session-entry/`, `components/tui-suite/`, and `components/tycho-compositor/src/drm_backend.rs`.
- Traced `drm_backend.rs` DPMS-Off `last_render_failed` clearing and `next_dispatch_timeout_for_power` idle sleep / wake paths: clean, no regressions found.
- Traced sensitive-data patterns across all changed components: no real IPs, hostnames, emails, tokens, or `/home/` leaks found.
- Verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass on `components/bar` (default + `--no-default-features`), `components/launcher` (default + `--no-default-features`), `components/session-entry`, `components/tycho-compositor` (`drm_backend` 17/17 pass), and `./components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test` passes.

### Not Checked

- Live Wayland / GTK 4 runtime rendering, monitor hot-plug event ordering, D-Bus SNI daemon live integration, and DRM hardware scanout / DPMS transitions (no active graphical Wayland compositor, session D-Bus, or DRM/KMS device in headless sandbox).
- `components/tycho-compositor` `state::tests::seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` failed in the restricted sandbox (untouched `src/state.rs`; sandbox error reported by harness).

<!-- SEALED: Independent pass locked -->


## Contract pass

### Step & Contract Verification (`STEP 5AJ`–`STEP 5AP`)

- **`STEP 5AJ` (`TASK-0195`, `BUG-0211`):** Met in full. `clear_render_failure()`, `try_apply_dpms_off_clear`, `sync_output_power()` restore, and `next_dispatch_timeout_for_power()` DPMS-Off early return match contract; `drm_dpms_off_clears_stale_render_failure_and_sleeps_idle` and all 17 `drm_backend` tests pass.
- **`STEP 5AK` (`TASK-0196`, `BUG-0166`):** Met in full. All 17 canonical slots added to `components/tui-suite/config/slots.toml`, configurable `--in-terminal` exec-flag resolution added to `tycho-slot-launch`, `tycho-tui-suite-verify.sh --self-test` passes (including `tycho-control slots list --config-dir` check). Finding #1 (`network_tui` -> `tycho-control tui --tab network`) was explicitly mandated by `D14` and `STEP 5AK` ahead of Phase 5G (`BUG-0181`, `BUG-0184`), which adds `--tab network` to `tycho-control`.
- **`STEP 5AL` (`TASK-0197`, `BUG-0164`, `TASK-0163`):** Met in full. `GeometryCommits` deserialization, real compositor mock, `config/bar.toml`, `/etc/tycho/bar.toml` auto-load precedence, and `systemd/tycho-bar.service` all match contract.
- **`STEP 5AM` (`TASK-0198`, `BUG-0165`):** Contract items implemented (`select_best_icon_pixmap`, `secondary_activate_sni_item`, `context_menu_sni_item`, SNI signal match rules, `visible_tray_items`, multi-monitor `gdk::Monitor` bar windows, coalesced event-driven wakeups removing 100 ms polling). Coder defect in multi-monitor close-request handling (Finding #3).
- **`STEP 5AN` (`TASK-0199`, `BUG-0176`) & `STEP 5AO` (`TASK-0200`, `BUG-0176`, `TASK-0168`):** Deferred once for `STEP 5AN` scope lapse (`.phased/deferred/5AN.md`, `5AO.md`), resolved cleanly via `phase-issue` (`TASK-0202`, commit `240ac18`, `Restaged: 1` — **ratify**; no remaining deferrals). All contract items implemented except a coder-origin contract gap on Spotlight frecency key parity for `[Desktop Action ...]` items (Finding #2).
- **`STEP 5AP` (`TASK-0201`, `BUG-0168`, `BUG-0169`, `BUG-0170`):** Met in full (`tycho-session.target`, `tycho.desktop --xwayland`, `--outputs-config`, `/etc/tycho/startup.toml`, `GetWorkspaces` map sync, `SIGTERM`/`SIGHUP`/`SIGINT` teardown, Rust-crate metadata reconciliation). Finding #4 (`tycho-notifications.service`, `tycho-osd.service` not yet shipped) was explicitly required by `STEP 5AP` ahead of Phase 5F (`TASK-0169`, `TASK-0170`); coder-origin edge cases noted in Findings #5 and #6.
- **Scope-lock audit:** Every modified/added file in `07f475586dff97f730e65849efc8a7b324982a11..128db2e5b2e333ecaeef07c26eefefc146a7be6a` is within the union of `STEP 5AJ`–`STEP 5AP` `ALLOWED_FILES`. Zero unrequested file mutations.

### Nebulous Lifecycle Stage Check

- `neb --root . stage --json`: `active_phase = "post_production"` (`70 / 111` completed; `pre_production` `56/56`, `production` `203/203`, `backlog` `2/76`).
- Plan header (`**Nebulous stage:** post_production`), `D16`, and `### Future phases` specify remaining in `post_production` through Phases `5F`–`5I` until all 50 RC1 audit items close and `v1.0.0-rc2` is cut (`git tag`: `v1.0.0-rc1` only).
- **Result:** Aligned; **no stage transition** proposed.

### Rocket Bench Hierarchy Check

- `.rocket/components/session-entry.toml` updated (`tech_stack = ["rust", "systemd", "dbus"]`, reconciled description) while preserving `parent_id = "desktop"`, `[position] col = 0, row = 0`, and all `[[features]]`/`[[external_tasks]]`.
- `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Origin Assignment (Independent Findings)

| Finding | Summary | Origin |
|---|---|---|
| #1 | `tui-suite` `network_tui` invokes `tycho-control tui --tab network` (not yet supported by `tycho-control`) | `plan` (`D14` / `STEP 5AK`; implemented in Phase 5G `BUG-0181`/`BUG-0184`) |
| #2 | `launcher` Spotlight frecency key mismatch for `[Desktop Action ...]` (`<app_id>::<action_id>` lookup vs `action.name` write) | `coder` (contract gap on `STEP 5AO`) |
| #3 | `bar` multi-monitor `connect_close_request`/`connect_destroy` quits entire `main_loop` if `zwlr_layer_surface_v1.closed` fires before `monitors::items-changed` | `coder` |
| #4 | `session-entry` `tycho-session.target` `Wants=` references unshipped `tycho-notifications.service` and `tycho-osd.service` | `plan` (`STEP 5AP`; shipped in Phase 5F `TASK-0169`/`TASK-0170`) |
| #5 | `session-entry` signal teardown blocks up to 5s on IPC timeout before `SIGTERM` on hung compositor and ignores `SHUTDOWN_REQUESTED` during startup readiness/profile sync | `coder` |
| #6 | `session-entry` `query_workspace_window_count` returns `0` on transient IPC error, falsely satisfying `wait_for_map` on non-empty workspaces | `coder` |
| #7 | `bar` SNI tray rendering never falls back to `IconPixmap` when non-empty `IconName` is missing from GTK icon theme | `plan` (`STEP 5AM` specified empty `icon_name` check only) |
| #8 | `launcher` Spotlight `[Desktop Action ...]` items drop parent `DesktopEntry.terminal` and `working_dir` | `plan` (`STEP 5AN` mapped desktop actions to `SpotlightAction`) |
| #9 | `launcher` `build_desktop_launch_plan` and `builtin_actions` hardcode `-e` for terminal-wrapped launches | `pre-existing` (partially overlaps backlog `BUG-0132`) |

## Finding Triage Cards

### Card 1 — Multi-monitor `tycho-bar` exits all monitors if Wayland closes one output's bar before GDK `items-changed` (Finding #3)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `bar` — `components/bar/src/ui.rs:658-683`, `components/bar/src/ui.rs:1245-1250`
- **Impact:** Runtime crash/exit of the status bar on all remaining monitors during multi-monitor hot-unplug whenever `zwlr_layer_surface_v1.closed` arrives ahead of `gdk::Display::monitors()` `items-changed`.
- **Fix sketch:** On `close-request`/`destroy`, remove the closing entry from `entries` and quit `main_loop` only when `!closing_flag.get()` AND `entries` becomes empty (or a compositor/session shutdown occurs), rather than quitting whenever any single monitor window closes. Blast radius: `components/bar/src/ui.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (severity `medium`, scope `bar`) — real multi-monitor runtime defect in newly added Phase 5E code; tiny, isolated 1-file fix.

### Card 2 — Spotlight frecency key mismatch for `[Desktop Action ...]` items (Finding #2)
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `launcher` — `components/launcher/src/spotlight.rs:497-505`, `components/launcher/src/ui.rs:721-727`
- **Impact:** Runtime ranking defect: launching a `[Desktop Action ...]` item writes frecency under `action.name` (`"<App> — <Action>"`), while `search_spotlight_with_frecency` reads `format!("{}::{}", app.id, desktop_action.id)`, so desktop-action frecency never boosts search rank.
- **Fix sketch:** Add an optional/explicit `frecency_key` (or unify on `action.name` / dedicated `SpotlightAction.frecency_key` with `#[serde(default)]`) so write and lookup keys match identically, plus a unit test verifying desktop-action frecency boost round-trip. Blast radius: `components/launcher/src/{spotlight.rs,ui.rs}` (2 files).
- **Recommended disposition:** `[next-phase]` (severity `medium`, scope `launcher`) — direct contract gap in newly implemented frecency ranking; clean 2-file fix.

### Card 3 — `session-entry` signal teardown blocks up to 5s on IPC timeout before `SIGTERM` and ignores `SHUTDOWN_REQUESTED` during startup readiness/profile sync (Finding #5)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `session-entry` — `components/session-entry/src/main.rs:438-470`, `components/session-entry/src/main.rs:538-600`
- **Impact:** Runtime teardown delay: if `tycho-compositor` hangs on IPC, `send_request(ExitSession)` blocks up to 5s before `SIGTERM` is even sent (8s+ total instead of 3s grace); signals arriving during the 10s readiness wait or startup profile sync do not abort early.
- **Fix sketch:** Use a short bounded timeout (e.g., 250–500 ms) for best-effort `ExitSession` or send `SIGTERM` immediately after/alongside it, and check `SHUTDOWN_REQUESTED` inside the `wait_for_compositor_ready_for_pid` liveness callback and between startup profile entries. Blast radius: `components/session-entry/src/{ipc.rs,lib.rs,main.rs}` (2–3 files).
- **Recommended disposition:** `[backlog]` (severity `low`, scope `session-entry`) — normal graceful shutdown works cleanly; only affects hung-compositor or mid-startup signal edge cases.

### Card 4 — `session-entry` `query_workspace_window_count` conflates IPC errors with `0` windows during `wait_for_map` (Finding #6)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `session-entry` — `components/session-entry/src/lib.rs:306-322`, `components/session-entry/src/lib.rs:346-364`
- **Impact:** Runtime edge case: if pre-spawn `GetWorkspaces` fails transiently on a workspace with existing windows, `baseline` defaults to `0` and the first successful post-spawn poll returns early before the new app maps.
- **Fix sketch:** Return `Option<usize>` from `query_workspace_window_count`; if baseline is `None`, skip/warn or retry briefly instead of treating an IPC error as `0`, and ignore `None` polls in the wait loop. Blast radius: `components/session-entry/src/lib.rs` (1 file).
- **Recommended disposition:** `[backlog]` (severity `low`, scope `session-entry`) — transient IPC error on local Unix socket during startup is rare and non-fatal.

### Card 5 — `bar` SNI tray does not fall back to `IconPixmap` when non-empty `IconName` is missing from GTK icon theme (Finding #7)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `.rocket/` component `bar` — `components/bar/src/ui.rs:801-824`
- **Impact:** Runtime UI polish issue: Electron/Qt SNI tray apps that advertise both a private/missing `IconName` and a valid `IconPixmap` render a missing-icon glyph instead of the decoded `IconPixmap`.
- **Fix sketch:** For non-empty non-path `item.icon_name`, check `gdk::Display::default().is_some_and(|d| gtk4::IconTheme::for_display(&d).has_icon(&item.icon_name))` before selecting `from_icon_name`, falling through to `item.icon_pixmap` when absent. Blast radius: `components/bar/src/ui.rs` (1 file).
- **Recommended disposition:** `[backlog]` (severity `low`, scope `bar`) — non-regression enhancement; plan explicitly specified fallback only on empty `icon_name`.

### Card 6 — `launcher` Spotlight `[Desktop Action ...]` items drop parent `DesktopEntry.terminal` and `working_dir` (Finding #8)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `.rocket/` component `launcher` — `components/launcher/src/spotlight.rs:483-516`, `components/launcher/src/ui.rs:455-475`
- **Impact:** Runtime edge case: invoking a `[Desktop Action ...]` whose parent `.desktop` specifies `Terminal=true` or `Path=<dir>` launches without terminal wrapping or working directory.
- **Fix sketch:** Add `#[serde(default)] pub working_dir: Option<PathBuf>` and `#[serde(default)] pub terminal: bool` (or wrap terminal actions in `search_spotlight_with_frecency` / `build_spotlight_launch_plan`). Blast radius: `components/launcher/src/{spotlight.rs,ui.rs}` (2 files).
- **Recommended disposition:** `[backlog]` (severity `low`, scope `launcher`) — uncommon for `Terminal=true` apps to define `[Desktop Action]`; non-regression.

### Card 7 — `launcher` hardcodes `-e` for terminal-wrapped launches instead of terminal exec-flag resolution (Finding #9)
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `.rocket/` component `launcher` — `components/launcher/src/lib.rs:593-595`, `components/launcher/src/spotlight.rs:261-263`
- **Impact:** Runtime launch failure when a user swaps the `terminal` slot to `wezterm` (`start --`) or `gnome-terminal`/`kgx` (`--`) and launches a `Terminal=true` app or terminal Spotlight action from `tycho-launcher` (also leaks `TYCHO_TERMINAL_EXEC_FLAG` into child env if set in `[slots.terminal.env]`).
- **Fix sketch:** Mirror `tycho-slot-launch` terminal exec-flag inference (`wezterm` -> `start --`, `gnome-terminal`/`kgx` -> `--`, `[slots.terminal.env]` `TYCHO_TERMINAL_EXEC_FLAG` stripped from child env, default `-e`) in a shared helper in `components/launcher/src/lib.rs` used by `build_desktop_launch_plan` and `builtin_actions`. Blast radius: `components/launcher/src/{lib.rs,spotlight.rs}` (2 files).
- **Recommended disposition:** `[backlog]` (severity `low`, scope `launcher`) — pre-existing; default `rio` uses `-e`; pairs cleanly with existing backlog `BUG-0132`.

### Card 8 — `tui-suite` `network_tui` default slot invokes `tycho-control tui --tab network` (not yet implemented in `tycho-control`) (Finding #1)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `.rocket/` component `tui-suite` — `components/tui-suite/config/slots.toml:113-118`, `components/tycho-control/src/main.rs:510-533`
- **Impact:** Runtime failure (`unexpected argument '--tab' for tui`) until Phase 5G implements `tycho-control tui --tab network` and updates `SlotRegistry::default()`.
- **Fix sketch:** Implement `--tab <TAB>` in `tycho-control tui` and align `SlotRegistry::default()` `network_tui` per `D14` (already scheduled in Phase 5G under `BUG-0181` & `BUG-0184`). Blast radius: `components/tycho-control/src/{main.rs,slots.rs,tui.rs}`.
- **Recommended disposition:** `[drop]` — already explicitly tracked in `post_production` by `BUG-0181` and `BUG-0184` (Phase 5G); filing a new item would duplicate existing roadmap work.

### Card 9 — `session-entry` `tycho-session.target` `Wants=` references unshipped `tycho-notifications.service` and `tycho-osd.service` (Finding #4)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `.rocket/` component `session-entry` — `components/session-entry/systemd/tycho-session.target:4`
- **Impact:** Notifications and OSD daemons will not auto-start with `tycho-session.target` until their systemd user units are shipped (soft `Wants=` does not fail login).
- **Fix sketch:** Ship `components/notifications/systemd/tycho-notifications.service` and `components/osd/systemd/tycho-osd.service` (already scheduled in Phase 5F under `TASK-0169` & `TASK-0170`). Blast radius: `components/{notifications,osd}/systemd/`.
- **Recommended disposition:** `[drop]` — already explicitly tracked in `post_production` by `TASK-0169` and `TASK-0170` (Phase 5F); filing a new item would duplicate immediate next-phase work.

## Proposed `Advances:` Closures (10 items)

- `BUG-0211` (`tycho-compositor`): DRM DPMS-Off `last_render_failed` polling regression fixed (`STEP 5AJ`).
- `BUG-0166` (`tui-suite`): All 17 canonical slots + configurable `--in-terminal` exec flag shipped (`STEP 5AK`).
- `BUG-0164` (`bar`): `SwitchWorkspace` `GeometryCommits` deserialization + real mock fixed (`STEP 5AL`).
- `TASK-0163` (`bar`): `systemd/tycho-bar.service`, `config/bar.toml`, and `/etc/tycho/bar.toml` auto-load shipped (`STEP 5AL`).
- `BUG-0165` (`bar`): SNI `IconPixmap`/signals/`SecondaryActivate`/`ContextMenu`/hidden `Passive`, multi-monitor windows, and event-driven wakeups shipped (`STEP 5AM`; follow-up hot-unplug close race in Card 1).
- `BUG-0176` (`launcher`): `.desktop` parser (`TryExec`, escapes, `[Desktop Action]`), Spotlight bare `>` hint & frecency, `/etc/tycho/launcher.toml`, capture-phase arrow fix, visible error/empty UI, and `--dmenu` mode shipped (`STEP 5AN`–`5AO`; follow-up desktop-action frecency key mismatch in Card 2).
- `TASK-0168` (`launcher`): Deferred `.desktop` scan, incremental `ListBoxRow` pool, and `Layer::Overlay` shipped (`STEP 5AO`).
- `BUG-0168` (`session-entry`): Full `tycho-session.target` autostart, `tycho.desktop --xwayland`, `--outputs-config`, and `/etc/tycho/startup.toml` fallback shipped (`STEP 5AP`).
- `BUG-0169` (`session-entry`): Startup workspace-map sync and `SIGTERM`/`SIGHUP`/`SIGINT` graceful teardown shipped (`STEP 5AP`).
- `BUG-0170` (`session-entry`): `nebulous.component.toml` and `.rocket/components/session-entry.toml` Rust-crate metadata reconciled (`STEP 5AP`).


## Handoff

- **Verdict:** Pass with minor follow-ups (all 7 steps `STEP 5AJ`–`5AP` met; `5AN`/`5AO` restage `TASK-0202` ratified; `rktb audit --strict` clean with zero `HierarchyDrift`).
- **Nebulous stage:** `post_production` (no transition executed; remain in `post_production` through Phase 5I / `v1.0.0-rc2`).
- **Closed `Advances:` (10):** `BUG-0211`, `BUG-0166`, `BUG-0164`, `TASK-0163`, `BUG-0165`, `BUG-0176`, `TASK-0168`, `BUG-0168`, `BUG-0169`, `BUG-0170`.
- **Next-phase items (`post_production`, pending, medium):**
  - `BUG-0214` (`bar`): multi-monitor `tycho-bar` quits entire `main_loop` if Wayland closes one output before GDK `items-changed` (`components/bar/src/ui.rs`).
  - `BUG-0215` (`launcher`): Spotlight frecency key mismatch for `[Desktop Action ...]` items (`<app_id>::<action_id>` lookup vs `action.name` write; `components/launcher/src/{spotlight.rs,ui.rs}`).
- **Backlog items (`backlog`, pending, low):**
  - `BUG-0216` (`session-entry`): signal teardown blocks up to 5s on `ExitSession` IPC timeout before `SIGTERM` and ignores `SHUTDOWN_REQUESTED` during startup.
  - `BUG-0217` (`session-entry`): `query_workspace_window_count` conflates IPC errors with `0` windows during `wait_for_map`.
  - `BUG-0218` (`bar`): SNI tray does not fall back to `IconPixmap` when non-empty `IconName` is absent from GTK icon theme.
  - `BUG-0219` (`launcher`): Spotlight `[Desktop Action ...]` items drop parent `DesktopEntry.terminal` and `working_dir`.
  - `BUG-0220` (`launcher`): `build_desktop_launch_plan` and `builtin_actions` hardcode `-e` for terminal-wrapped launches (pairs with `BUG-0132`).
- **Deferred steps to re-split:** None.
- **Decisions / notes for Phase 5F `phase-plan`:** Fold `BUG-0214` (1 file) and `BUG-0215` (2 files) into Phase 5F alongside `notifications` (`TASK-0169`, `BUG-0177`), `osd` (`TASK-0170`, `BUG-0178`), and `power-session` (`BUG-0179`, `BUG-0180`).
