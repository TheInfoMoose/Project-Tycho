# Phase 4C review

- **Range:** `47613cbdd37f890aa653fa2fed7e532d93945eb1..3a834ec64859a31608100c7af711b01d1bf87373`
- **Changed code crates:** `components/bar` (`tycho-bar`), `components/launcher` (`tycho-launcher`), `components/notifications` (`tycho-notifications`), `components/osd` (`tycho-osd`)

## Independent pass

### Verification run (blind)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy --no-default-features --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo test --no-default-features` all exited `0` in `components/bar`, `components/launcher`, `components/notifications`, and `components/osd`.
- Wire schemas compared directly against existing crates (`components/tycho-compositor/src/ipc.rs`, `components/power-session/src/{lib,actions}.rs`, `components/audio-media/src/lib.rs`, `components/network/src/lib.rs`, `components/tycho-control/src/{slots,compiler,main}.rs`, `components/tui-suite/bin/tycho-slot-launch`).
- Sensitive data scan across all four crates found zero real IPs, hostnames, emails, tokens, credentials, or `/home/` paths.

### Findings

1. **`components/bar/src/ui.rs:498-503`, `components/bar/src/sni.rs:144-153` — SNI host never registers itself (`IsStatusNotifierHostRegistered` stays permanently `false`)** (`new defect`)
   - **Trigger:** Launch `tycho-bar` with default `show_sni_tray = true` and start any standard SNI tray client (Qt, Electron, `libayatana-appindicator`).
   - **Effect:** `run_bar_ui` creates an empty `SniState::new()` and spawns `org.kde.StatusNotifierWatcher` without registering `tycho-bar` as a `StatusNotifierHost`. `IsStatusNotifierHostRegistered` stays `false`, causing compliant SNI clients to skip registration or fall back/hide their tray icons.

2. **`components/bar/src/sni.rs:105-112,171-190`, `components/bar/src/ui.rs:594-618` — SNI tray items never fetch D-Bus metadata and tray buttons have no click handler** (`new defect`)
   - **Trigger:** An SNI client calls `RegisterStatusNotifierItem` on the watcher and the user views or clicks the rendered tray button in `tycho-bar`.
   - **Effect:** `register_item` leaves `icon_name` empty and uses the raw D-Bus service/unique name (e.g. `:1.99`) as `id` and `title`; `update_metadata` is only called in unit tests and nothing queries `org.kde.StatusNotifierItem` properties (`Id`, `Title`, `IconName`, `Status`) over D-Bus. Furthermore, tray buttons created in `ui.rs:595-617` connect no click/secondary-click handler (`Activate` / `ContextMenu`), so tray entries render raw bus names and are completely non-interactive.
   - **Sibling (`components/bar/src/sni.rs:288,315-331`):** `NameOwnerChanged` cleanup removes vanished owners from `SniState` without emitting the defined `StatusNotifierItemUnregistered` D-Bus signal, and if `BlockingDBusProxy::new` or `receive_name_owner_changed` fails, the thread returns and drops `connection`, silently tearing down the watcher bus name without warning.

3. **`components/osd/src/ui.rs:429-456` — Tight 100% CPU reconnect spin loop when compositor IPC connects and closes/errors** (`new defect`)
   - **Trigger:** `tycho-osd` connects to `TYCHO_COMPOSITOR_SOCK`, and the compositor closes the connection (EOF), rejects `SubscribeEvents`, or sends a frame exceeding `MAX_OSD_LINE_BYTES`.
   - **Effect:** Backoff sleep only runs in the `Err(_)` branch of `UnixStream::connect`. The `Ok(mut stream)` branch resets `backoff_ms = 250` and immediately loops back to `UnixStream::connect` with zero sleep on EOF/write error/read error, spinning a CPU core at 100%.

4. **`components/bar/src/ui.rs:529-531` — Bar UI hardcodes `WIDE_BAR_WIDTH_PX` (`1920`) and never enters narrow layout on `<= 800px` outputs** (`new defect`)
   - **Trigger:** Run `tycho-bar` on a narrow output (e.g. `800px` or `1024px`) with a long focused app title or long Wi-Fi SSID.
   - **Effect:** `apply_snapshot` unconditionally calls `format_bar_summary(&snapshot, WIDE_BAR_WIDTH_PX, config_rc.max_title_chars)`, bypassing the `width_px <= MIN_BAR_WIDTH_PX` compacting logic (`18`-char title, `12`-char SSID, abbreviated power labels) and causing the single-row `CenterBox` bar to overflow narrow outputs.
   - **Related (`components/bar/src/ui.rs:622-643`, `components/bar/src/lib.rs:628-648`):** `labels.network` appends `" BT"` when Bluetooth is powered (`"Net: <ssid> BT"`), while `ui.rs:630-643` renders an adjacent dedicated `bluetooth_btn` (`"BT On"` / `"BT Off"`), duplicating the Bluetooth indicator and wasting horizontal space on narrow bars.

5. **`components/bar/src/lib.rs:153-157,531`, `components/bar/src/ui.rs:433,691,859` — Invalid `clock_format` passes config validation and panics at runtime** (`new defect`)
   - **Trigger:** User sets a malformed strftime specifier (e.g. `clock_format = "%Q"` or trailing `"%"`) in `bar.toml`.
   - **Effect:** `BarConfig::validate()` only checks `!clock_format.trim().is_empty()`. `chrono::Local::now().format(&clock_format).to_string()` returns `fmt::Error` inside `Display::fmt`, which Rust's `ToString` converts into an unhandled panic, crashing `tycho-bar` on startup (`--status`, `--dry-run`, or GTK UI).

6. **`components/bar/src/lib.rs:493-503` — Quick-action launches leak zombie child processes in long-lived `tycho-bar` daemon** (`new defect`)
   - **Trigger:** Click any quick-action button in `tycho-bar` (`Apps`, `Net`, `BT`, `Mixer`, `Mon`, `Power`).
   - **Effect:** `Command::new(program)...spawn()?` immediately drops the `std::process::Child` handle without waiting/reaping or double-forking, accumulating `<defunct>` zombie entries in the process table for the lifetime of `tycho-bar`.

7. **`components/bar/src/lib.rs:334-360`, `components/bar/src/ui.rs:665-705` — Unbounded subprocess `.output()` in `SystemBarBackend` can permanently wedge bar refreshes** (`new defect`)
   - **Trigger:** Any polled subsystem CLI (`tycho-audio-ctl`, `tycho-network-ctl`, or `tycho-power-session`) stalls or hangs on D-Bus/PipeWire.
   - **Effect:** `run_json_command` calls `Command::output()` with no timeout; while hung, `refresh_in_flight` stays `true` indefinitely, blocking all subsequent workspace, focus, audio, network, power, and tray refreshes.

8. **`components/launcher/src/ui.rs:754-839,1117-1205` — Mouse row selection desynchronizes from keyboard activation and arrow navigation does not scroll viewport** (`new defect`)
   - **Trigger:** (a) Single-click a non-first row in App Menu or Spotlight (visually highlighting it in `ListBox`) and press `Return`; or (b) press `Down` repeatedly past the visible list height.
   - **Effect:** Neither `run_app_menu` nor `run_spotlight` connects `list_box.connect_row_selected`, so `Return` launches the stale index (`state.selected_index` / `selected_idx`, e.g. row 0) instead of the visually selected row. Additionally, `Up`/`Down` calls `list_box.select_row` without scrolling the `ScrolledWindow` adjustment to keep the selected row visible.

9. **`components/launcher/src/ui.rs:779-844` — App Menu capture-phase key handler hijacks `Return` when category sidebar or footer buttons have focus** (`new defect`)
   - **Trigger:** Tab focus to a category button (`Games`, `Pinned`, etc.) or footer button (`Settings`, `Terminal`, `Power`) in App Menu and press `Return`.
   - **Effect:** `EventControllerKey` in `PropagationPhase::Capture` unconditionally maps `Return`/`KP_Enter` to `LauncherDisposition::ActivateSelected`, launching the selected app in the list instead of activating the focused button.

10. **`components/launcher/src/ui.rs:627,1056` — `.desktop` entries with absolute file-path `Icon=` values render missing icons** (`new defect`)
    - **Trigger:** Discover a `.desktop` file specifying an absolute icon path (e.g. `Icon=/usr/share/pixmaps/app.png`, common for AppImage/Steam/Electron apps).
    - **Effect:** Both `run_app_menu` and `run_spotlight` unconditionally pass `icon_name` to `gtk4::Image::from_icon_name`, which fails to load filesystem paths instead of dispatching absolute paths to `gtk4::Image::from_file`.

11. **`components/notifications/src/lib.rs:42,981` — `ControlRequest::History` fails with `FrameTooLarge` when history approaches default `max_history = 50`** (`new defect`)
    - **Trigger:** Accumulate ~20–50 realistic notifications (within default `max_history = 50`) and send `ControlRequest::History` via `send_control_request`.
    - **Effect:** The server serializes all `NotificationRecord` items into one JSON line, while `send_control_request` caps the response read at `MAX_CONTROL_LINE_BYTES` (`16_384` bytes), returning `Err(NotificationError::FrameTooLarge)`.

12. **`components/notifications/src/ui.rs:190-201` and sibling `components/osd/src/ui.rs:257-268` — Fallback socket path uses non-exported `$UID` and falls back to per-process PID** (`new defect`)
    - **Trigger:** Run `tycho-notifications` or `tycho-osd` daemon and a CLI client (`--status`, `--dnd`, `--dismiss-all`, `--send`) in an environment where `XDG_RUNTIME_DIR` is unset (or empty).
    - **Effect:** `env::var("UID")` is normally unset in Linux process environments (Bash does not export `UID`), so both helpers fall back to `std::process::id()`. The daemon binds `/tmp/tycho-*-<daemon_pid>.sock` while the CLI connects to `/tmp/tycho-*-<cli_pid>.sock`, guaranteeing `NotFound` failure.
    - **Sibling (`components/launcher/src/ui.rs:264-268`):** When `XDG_RUNTIME_DIR` is unset, `default_toggle_socket_path` falls back to `/tmp/tycho-launcher.sock` with no per-UID isolation, risking cross-user collision in shared `/tmp`.

13. **`components/notifications/src/ui.rs:419-447` — Multi-action notification button row overflows `MIN_CARD_WIDTH_PX` (`320px`)** (`new defect`)
    - **Trigger:** Receive a notification with 3–4 actions whose labels are 15–24 chars (such as the unit test's 4-action fixture) at `card_width_px = 320` or `340`.
    - **Effect:** `actions_row` is a single horizontal `gtk4::Box` with non-wrapping, non-ellipsized `gtk4::Button`s. Total button width exceeds `card_width_px`, forcing the layer-shell card wider than configured.

14. **`components/notifications/src/lib.rs:488`, `components/notifications/src/ui.rs:92-99,364-418` — Advertises `"icon-static"` capability on D-Bus but never renders `app_icon`** (`new defect`)
    - **Trigger:** Send a notification with `app_icon` set (e.g. `"dialog-information"` or file path).
    - **Effect:** `GetCapabilities` advertises `"icon-static"`, and `NotificationRecord` stores `app_icon`, but `FormattedCard` omits `app_icon` and the GTK 4 card layout never creates an icon widget.

15. **`components/notifications/src/main.rs:101-109` — `--notify-test` greedily consumes subsequent `--flag` as optional `BODY`** (`new defect`)
    - **Trigger:** Invoke `tycho-notifications --notify-test "Summary" --config /path/to/cfg.toml` (or `--notify-test "Summary" --help`).
    - **Effect:** `args.next()` unconditionally consumes `"--config"` as `body`, leaving `/path/to/cfg.toml` as an unrecognized positional argument error.

16. **`components/launcher/src/spotlight.rs:146,186-194` — Spotlight `File Manager` builtin unconditionally wraps `file_manager` slot in terminal `-e`** (`new defect`)
    - **Trigger:** Override the `file_manager` slot in `slots.toml` / `user.d/` to a GUI file manager (e.g. `tycho-files` or `nautilus`) and launch `File Manager` from Spotlight.
    - **Effect:** `builtin_actions` always uses `terminal_wrapped_action` (`rio -e <file_manager>`), spawning a spurious terminal window for GUI file managers.

17. **`components/bar/src/ui.rs:538-619` — Periodic 2s bar refresh destroys and recreates all workspace and tray buttons unconditionally** (`new defect`)
    - **Trigger:** Hover over or press a workspace pill or tray icon while the 2-second `refresh_interval_ms` timer fires.
    - **Effect:** `apply_snapshot` removes all children of `workspaces_box` and `tray_box` and rebuilds new `gtk4::Button` widgets every tick even when workspace/tray state is unchanged, cancelling in-progress pointer press/hover states.

18. **`components/notifications/src/main.rs` & `components/osd/src/main.rs` — Zero unit tests for binary CLI parsing** (`test defect`)
    - **Trigger:** Run `cargo test --workspace` in `components/notifications` and `components/osd`.
    - **Effect:** Both binary targets report `running 0 tests`; CLI flag parsing, mutual-exclusion, error paths, and `--notify-test` / `--once` / `--send` / `--dry-run` dispatch have no automated test coverage (allowing Defect #15 to slip through).

19. **`components/osd/src/ui.rs:531-534`, `components/osd/src/lib.rs:386-388` — No graceful shutdown path to clean up OSD socket, and `set_permissions` failure leaks bound socket** (`new defect`)
    - **Trigger:** (a) Close/terminate `tycho-osd` daemon cleanly; or (b) `fs::set_permissions` fails after `UnixListener::bind`.
    - **Effect:** `run_osd_daemon` never attaches `close_request` or signal termination to `main_loop`, so `_socket_handle` is never dropped on shutdown; in `OsdSocketServer::bind`, a `set_permissions` error leaves the newly bound socket file behind with default umask permissions (unlike `launcher` and `notifications`).

### Not checked
- Live Wayland / `gtk4-layer-shell` surface placement, exclusive-zone reservation, and visual pixel inspection (no active Wayland compositor in this headless sandbox).
- Live session D-Bus round-trip testing for `org.kde.StatusNotifierWatcher` (`bar`) and `org.freedesktop.Notifications` (`notifications`) (no active session D-Bus daemon in this sandbox).
- Line-by-line audit of generated `Cargo.lock` dependency trees.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step & Plan Audit (`STEP 4T` – `STEP 4Y`)
- **Execution status:** All 6 Phase 4C steps (`STEP 4T` / `TASK-0133`, `STEP 4U` / `TASK-0134`, `STEP 4V` / `TASK-0135`, `STEP 4W` / `TASK-0136`, `STEP 4X` / `TASK-0137`, `STEP 4Y` / `TASK-0138`) completed with zero deferrals and zero amendments (`.phased/deferred/` has no Phase 4C entries; `.phased/amendments/` is absent).
- **Standalone isolation & CI parity:** Zero root `Cargo.toml` created; zero cross-component `path` dependencies across `bar`, `launcher`, `notifications`, and `osd`; all four crates pass `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` in both default (`gtk4-ui`) and `--no-default-features` modes.
- **Rocket Bench check:** `.rocket/` was untouched in Phase 4C. `rktb --path . audit --strict` exits `0` with zero `[ERROR]` and zero `[WARN] HierarchyDrift` (only 3 pre-existing unpushed-feature warnings on `network`, `sharing`, `tycho-files`). Note: `.rocket/components/{notifications,osd}.toml` still retain Phase 0B `flags = ["placeholder"]` (reconciled under Phase 5B / `TASK-0034`).
- **Nebulous lifecycle stage check:** `.tracker/project.toml` `active_phase = "production"` matches `**Nebulous stage:** \`production\`` in `STEPPED_IMPLEMENTATION_PLAN.md`. No git release tags exist, and `### Future phases` schedules `production -> post_production` at Phase 5B after Phase 5A (`tycho-files` + pure-Rust UI evaluation). **No stage transition is due.**

### Contract Gaps & Origin Mapping

| # | Independent Finding | Origin | Contract / Spec Note |
|---|---|---|---|
| F1 | `bar` never registers itself as `StatusNotifierHost` (`IsStatusNotifierHostRegistered` permanently `false`) | `coder` | Breaks live SNI tray contract in `STEP 4T`/`4U` (`FEAT-0002`) |
| F2 | `bar` SNI items never fetch D-Bus `StatusNotifierItem` properties, tray buttons have no click handler, `NameOwnerChanged` omits `StatusNotifierItemUnregistered`, proxy init error drops watcher | `plan` + `coder` | `STEP 4T`/`4U` contracted `SniState::update_metadata` and tray buttons without specifying D-Bus property fetch/`Activate`; coder left `update_metadata` test-only and signal unemitted |
| F3 | `osd` compositor IPC loop spins at 100% CPU when `UnixStream::connect` succeeds then closes/errors | `coder` | Violates `STEP 4Y` contract ("bounded reconnect backoff") |
| F4 | `bar` `apply_snapshot` hardcodes `WIDE_BAR_WIDTH_PX` (`1920`) and duplicates `" BT"` label alongside `bluetooth_btn` | `coder` | Bypasses `STEP 4T`/`4U` narrow-width (`<= 800px`) formatting in live GTK UI |
| F5 | `bar` `BarConfig::validate` accepts invalid strftime `clock_format`, panicking at runtime | `coder` | Violates Rust no-panic production standard on user config input |
| F6 | `bar` `launch_quick_action` drops `Child` handles without reaping (zombie leak) | `coder` | Sibling of backlog `BUG-0056` (`session-entry`) |
| F7 | `bar` `run_json_command` uses unbounded `Command::output()`, wedging `refresh_in_flight` on hung CLI | `coder` | Undercuts `STEP 4U` non-blocking refresh resilience |
| F8 | `launcher` mouse row selection desynced from `Return` activation; `Up`/`Down` does not scroll viewport | `coder` | Breaks interactive App Menu and Spotlight list navigation (`STEP 4W`) |
| F9 | `launcher` App Menu capture-phase key handler hijacks `Return` on focused category/footer buttons | `plan` + `coder` | `STEP 4W` defined global `Return -> ActivateSelected`; capture phase prevents keyboard activation of sidebar/footer buttons |
| F10 | `launcher` passes absolute file-path `.desktop` `Icon=` values to `from_icon_name` instead of `from_file` | `coder` | Breaks icons for AppImage/Steam/Electron `.desktop` entries |
| F11 | `notifications` `ControlRequest::History` fails with `FrameTooLarge` when history exceeds 16 KiB | `plan` + `coder` | `STEP 4X` specified `MAX_CONTROL_LINE_BYTES = 16_384` alongside `max_history = 50`; client applied request cap to full history response |
| F12 | `notifications`/`osd` fallback socket path uses non-exported `$UID` -> PID; `launcher` uses shared `/tmp/tycho-launcher.sock` | `coder` | Sibling of backlog `BUG-0069` (`power-session`); breaks CLI-to-daemon discovery when `XDG_RUNTIME_DIR` is unset |
| F13 | `notifications` `actions_row` horizontal `Box` overflows `MIN_CARD_WIDTH_PX` (`320px`) on 3–4 actions | `coder` | Violates `STEP 4X` `320px` no-horizontal-blowup contract |
| F14 | `notifications` advertises `"icon-static"` on D-Bus but omits `app_icon` from `FormattedCard` and GTK 4 card UI | `plan` + `coder` | `STEP 4X` mandated `"icon-static"` in `GetCapabilities` while omitting `app_icon` from `FormattedCard` |
| F15 | `notifications` `--notify-test` greedily consumes following `--flag` as optional `BODY` | `coder` | Breaks valid flag ordering such as `--notify-test "Hi" --config ...` |
| F16 | `launcher` Spotlight `File Manager` unconditionally wraps `file_manager` slot in terminal `-e` | `plan` | `STEP 4V` explicitly mandated `terminal + file_manager`; breaks if user swaps `file_manager` to a GUI app |
| F17 | `bar` 2s refresh unconditionally destroys and recreates all workspace and tray buttons | `coder` | Interrupts hover/press interactions on periodic refresh |
| F18 | `notifications/src/main.rs` and `osd/src/main.rs` have 0 binary CLI unit tests | `plan` + `coder` | `STEP 4X`/`4Y` omitted CLI parser tests (unlike `STEP 4U`/`4W`), allowing F15 to slip through |
| F19 | `osd` lacks graceful shutdown exit path (`_socket_handle` never dropped) and `set_permissions` error leaves socket file | `coder` | Minor daemon lifecycle hygiene gap vs `launcher`/`notifications` |

## Pre-filing Triage Cards

### Recommended `[next-phase]` (Phase 4C.1 — Shell Chrome Hardening)

- **F1 — `bar`: SNI host never registers itself (`IsStatusNotifierHostRegistered` stays `false`)**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `high`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/ui.rs:498-503`, `components/bar/src/sni.rs:144-153`
  - **Impact:** Runtime — compliant SNI tray apps (Qt/Electron/AppIndicator) check `IsStatusNotifierHostRegistered` and refuse to populate the tray.
  - **Fix sketch:** Register `org.kde.StatusNotifierHost-<pid>` on `SniState` (and emit host signal / seed before serving) when `spawn_sni_watcher` starts. Blast radius: `components/bar/src/{sni,ui}.rs`.
  - **Recommended disposition:** `[next-phase]` — core `FEAT-0002` SNI tray functionality is broken without a registered host.

- **F2 — `bar`: SNI items never fetch D-Bus metadata, tray buttons are non-interactive, and watcher drops silently on proxy error / omits unregister signal**
  - **Class:** `new defect` / `contract gap` | **Origin:** `plan` + `coder` | **Severity:** `high`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/sni.rs:105-112,171-190,288,315-331`, `components/bar/src/ui.rs:594-618`
  - **Impact:** Runtime — every tray icon displays a truncated raw D-Bus bus name (`:1.99`) with no icon and does nothing when clicked; vanished items never emit `StatusNotifierItemUnregistered`.
  - **Fix sketch:** Query `org.kde.StatusNotifierItem` properties (`Id`, `Title`, `IconName`, `Status`) on registration via D-Bus proxy, wire button clicks to `Activate(0, 0)` off the main thread, emit `StatusNotifierItemUnregistered` on `NameOwnerChanged` removal, and keep `connection` alive even if proxy watch degrades. Blast radius: `components/bar/src/{sni,ui}.rs`.
  - **Recommended disposition:** `[next-phase]` — required for a usable built-in SNI tray (`FEAT-0002`).

- **F3 — `osd`: Tight 100% CPU reconnect spin loop when compositor IPC connects then closes/errors**
  - **Class:** `new defect` / `contract gap` | **Origin:** `coder` | **Severity:** `high`
  - **Location:** `.rocket/components/osd.toml` — `components/osd/src/ui.rs:429-456`
  - **Impact:** Runtime — burns 100% of a CPU core if `TYCHO_COMPOSITOR_SOCK` accepts and closes or returns an error/oversized frame.
  - **Fix sketch:** Apply bounded exponential backoff sleep after any stream EOF/error in the `Ok(stream)` branch (resetting backoff only after receiving a valid line or sustained connection), plus respect a stop flag. Blast radius: `components/osd/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — severe CPU spin bug violating `STEP 4Y` bounded-backoff contract.

- **F4 — `bar`: Live UI hardcodes `WIDE_BAR_WIDTH_PX` (`1920`) and duplicates Bluetooth indicator**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/ui.rs:529-531,622-643`, `components/bar/src/lib.rs:628-648`
  - **Impact:** Runtime — `<= 800px` outputs never switch to compact labels and overflow; `"Net: <ssid> BT"` duplicates adjacent `"BT On"` button.
  - **Fix sketch:** Query actual allocated/monitor width (`window.width()` with monitor geometry fallback) for `format_bar_summary`, and omit redundant `" BT"` from `network_btn` label when `bluetooth_btn` is rendered separately. Blast radius: `components/bar/src/{lib,ui}.rs`.
  - **Recommended disposition:** `[next-phase]` — real narrow-output layout defect in `bar`.

- **F5 — `bar`: Malformed `clock_format` passes `BarConfig::validate()` and panics at runtime**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/lib.rs:153-157,531`, `components/bar/src/ui.rs:433,691,859`
  - **Impact:** Runtime — invalid strftime sequence in `bar.toml` crashes `tycho-bar` with an unhandled panic.
  - **Fix sketch:** Validate `StrftimeItems::new(&self.clock_format)` contains no `Item::Error` in `BarConfig::validate()` and format via `std::fmt::Write` fallback helper. Blast radius: `components/bar/src/{lib,ui}.rs`.
  - **Recommended disposition:** `[next-phase]` — user-config-triggered panic in a core shell daemon.

- **F8 — `launcher`: Mouse row selection desynced from `Return` activation and `Up`/`Down` does not scroll viewport**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/launcher.toml` — `components/launcher/src/ui.rs:754-839,1117-1205`
  - **Impact:** Runtime — clicking row N then pressing `Return` launches row 0; keyboard navigation past viewport height moves selection offscreen.
  - **Fix sketch:** Connect `list_box.connect_row_selected` to update `state.selected_index` / `selected_idx` and scroll `ScrolledWindow` vadjustment when selecting via `Up`/`Down`. Blast radius: `components/launcher/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — directly affects core interactive launcher usability (`FEAT-0011`).

- **F9 — `launcher`: App Menu capture-phase key handler hijacks `Return` on focused category/footer buttons**
  - **Class:** `new defect` | **Origin:** `plan` + `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/launcher.toml` — `components/launcher/src/ui.rs:779-844`
  - **Impact:** Runtime — Tabbing to a category or footer button (`Settings`, `Terminal`, `Power`) and pressing `Return` launches the list's first app instead of clicking the focused button.
  - **Fix sketch:** Check if focused widget is a `gtk4::Button` (sidebar/footer) before intercepting `Return` in `connect_key_pressed`, returning `Propagation::Proceed` so GTK activates the focused button. Blast radius: `components/launcher/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — breaks keyboard-only navigation in App Menu (`FEAT-0011`).

- **F10 — `launcher`: Absolute file-path `.desktop` `Icon=` entries fail to render**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/launcher.toml` — `components/launcher/src/ui.rs:627,1056`
  - **Impact:** Runtime — AppImage, Steam, and Electron `.desktop` files with `Icon=/path/to/icon.png` show broken icons.
  - **Fix sketch:** Add helper `icon_widget(icon: &str, pixel_size: i32) -> gtk4::Image` using `Image::from_file(path)` when `Path::new(icon).is_absolute() && Path::new(icon).is_file()`, falling back to `Image::from_icon_name`. Blast radius: `components/launcher/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — cheap, clean fix for common real-world `.desktop` entries.

- **F11 — `notifications`: `ControlRequest::History` fails with `FrameTooLarge` above 16 KiB**
  - **Class:** `new defect` / `contract gap` | **Origin:** `plan` + `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/notifications.toml` — `components/notifications/src/lib.rs:42,981`
  - **Impact:** Runtime — querying `History` with ~20–50 entries (default `max_history = 50`) returns `Err(NotificationError::FrameTooLarge)`.
  - **Fix sketch:** Separate `MAX_CONTROL_RESPONSE_BYTES` (e.g. `524_288`) from `MAX_CONTROL_LINE_BYTES` (`16_384` request cap) in `send_control_request`, and add a 50-entry `History` round-trip test. Blast radius: `components/notifications/src/lib.rs`.
  - **Recommended disposition:** `[next-phase]` — breaks a documented control socket command under default config.

- **F13 — `notifications`: Multi-action button row overflows `MIN_CARD_WIDTH_PX` (`320px`)**
  - **Class:** `new defect` / `contract gap` | **Origin:** `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/notifications.toml` — `components/notifications/src/ui.rs:419-447`
  - **Impact:** Runtime — notifications with 3–4 actions widen the overlay card past `320px`/`340px`.
  - **Fix sketch:** Replace single-row `gtk4::Box` with a wrapping `gtk4::FlowBox` (with `SelectionMode::None`) and ellipsized button labels capped to fit `card_width_px`. Blast radius: `components/notifications/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — directly violates `STEP 4X` narrow-width card contract.

- **F14 — `notifications`: Advertises `"icon-static"` capability on D-Bus without rendering `app_icon`**
  - **Class:** `contract gap` | **Origin:** `plan` + `coder` | **Severity:** `medium`
  - **Location:** `.rocket/components/notifications.toml` — `components/notifications/src/lib.rs:488`, `components/notifications/src/ui.rs:92-99,364-418`
  - **Impact:** Runtime — apps sending `app_icon` per advertised `"icon-static"` see no notification icon.
  - **Fix sketch:** Add `pub app_icon: Option<String>` to `FormattedCard` and render an `18px`/`24px` `gtk4::Image` (handling both theme icon names and absolute paths) in the card header/body. Blast radius: `components/notifications/src/ui.rs`.
  - **Recommended disposition:** `[next-phase]` — aligns UI with advertised D-Bus capability.

- **F15 + F18 — `notifications` & `osd`: `--notify-test` greedily consumes following `--flag` as `BODY`, and both binaries lack CLI parser unit tests**
  - **Class:** `new defect` + `test defect` | **Origin:** `coder` (`F15`), `plan` + `coder` (`F18`) | **Severity:** `medium`
  - **Location:** `.rocket/components/notifications.toml`, `.rocket/components/osd.toml` — `components/notifications/src/main.rs:101-109`, `components/osd/src/main.rs:35-100`
  - **Impact:** Runtime (`F15`) + test gap (`F18`) — `tycho-notifications --notify-test "Hi" --config ...` treats `--config` as body; neither binary tests CLI parsing.
  - **Fix sketch:** Use `Peekable` iterator in `notifications/src/main.rs` so `--notify-test` only consumes a following token as `body` when it does not start with `"-"` (or support `--`), and add CLI parser unit tests to both `notifications/src/main.rs` and `osd/src/main.rs`. Blast radius: `components/notifications/src/main.rs`, `components/osd/src/main.rs`.
  - **Recommended disposition:** `[next-phase]` — fixes real CLI bug and closes test blind spot in both binaries.

### Recommended `[backlog]` (Non-blocking hardening / future polish)

- **F6 — `bar`: `launch_quick_action` drops `Child` handles without reaping (zombie process leak)**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `low`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/lib.rs:493-503`
  - **Impact:** Runtime — accumulates `<defunct>` child entries in `tycho-bar` until exit.
  - **Fix sketch:** Reap spawned child on a detached waiter thread or use double-fork/`SIGCHLD` `SIG_IGN`. Blast radius: `components/bar/src/lib.rs`.
  - **Recommended disposition:** `[backlog]` — matches `BUG-0056` (`session-entry`) triage; low immediate impact.

- **F7 — `bar`: Unbounded `Command::output()` in `SystemBarBackend::run_json_command` can wedge `refresh_in_flight`**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `low`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/lib.rs:334-360`, `components/bar/src/ui.rs:665-705`
  - **Impact:** Runtime — a hung subsystem CLI (`tycho-audio-ctl` / `tycho-network-ctl` / `tycho-power-session`) stalls bar refreshes indefinitely.
  - **Fix sketch:** Replace blocking `.output()` with bounded `spawn()` + `try_wait()` deadline polling (e.g. 2s timeout + `kill()`/`wait()`). Blast radius: `components/bar/src/lib.rs`.
  - **Recommended disposition:** `[backlog]` — defensive resilience hardening under hung external daemons.

- **F12 — `notifications`, `osd`, `launcher`: Fallback socket paths when `XDG_RUNTIME_DIR` is unset use non-exported `$UID` -> PID (or un-namespaced `/tmp`)**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `low`
  - **Location:** `.rocket/components/{notifications,osd,launcher}.toml` — `components/notifications/src/ui.rs:190-201`, `components/osd/src/ui.rs:257-268`, `components/launcher/src/ui.rs:264-268`
  - **Impact:** Runtime — only when `XDG_RUNTIME_DIR` is unset; CLI and daemon compute mismatched per-PID socket paths (`notifications`/`osd`) or share a single `/tmp/tycho-launcher.sock` across users (`launcher`).
  - **Fix sketch:** Read real effective UID (e.g. `/proc/self/status` `Uid:` or `libc::geteuid()`) to construct a `0o700` per-UID temp directory fallback. Blast radius: `components/{notifications,osd,launcher}/src/ui.rs`.
  - **Recommended disposition:** `[backlog]` — matches existing `BUG-0069` (`power-session`); Wayland sessions always export `XDG_RUNTIME_DIR`.

- **F16 — `launcher`: Spotlight `File Manager` builtin unconditionally wraps `file_manager` slot in terminal `-e`**
  - **Class:** `new defect` | **Origin:** `plan` | **Severity:** `low`
  - **Location:** `.rocket/components/launcher.toml` — `components/launcher/src/spotlight.rs:146,186-194`
  - **Impact:** Runtime — swapping `file_manager` to a GUI app launches it inside an extraneous `rio -e` terminal.
  - **Fix sketch:** Detect or configure terminal wrapping per slot category/flag (or direct-launch GUI overrides) when `tycho-files` / slot metadata evolves in Phase 5A. Blast radius: `components/launcher/src/spotlight.rs`.
  - **Recommended disposition:** `[backlog]` — Phase 4 (`yazi`) and Phase 5A (`tycho-files`) are both TUI file managers; only affects custom GUI slot overrides.

- **F17 — `bar`: 2s refresh destroys and recreates all workspace and tray buttons unconditionally**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `low`
  - **Location:** `.rocket/components/bar.toml` — `components/bar/src/ui.rs:538-619`
  - **Impact:** Runtime — can interrupt active hover/press states during periodic telemetry polls when workspaces and tray items have not changed.
  - **Fix sketch:** Cache last rendered `Vec<WorkspaceItem>` and `Vec<SniItemSummary>` and rebuild `workspaces_box` / `tray_box` only on diff. Blast radius: `components/bar/src/ui.rs`.
  - **Recommended disposition:** `[backlog]` — low-severity UX polish.

- **F19 — `osd`: No graceful shutdown hook to drop `_socket_handle`, and `set_permissions` failure leaves bound socket**
  - **Class:** `new defect` | **Origin:** `coder` | **Severity:** `low`
  - **Location:** `.rocket/components/osd.toml` — `components/osd/src/ui.rs:531-534`, `components/osd/src/lib.rs:386-388`
  - **Impact:** Runtime — daemon exit leaves stale `tycho-osd.sock` until next startup cleans it; failed `chmod` leaves socket with umask permissions.
  - **Fix sketch:** Unlink socket on `set_permissions` error in `OsdSocketServer::bind`, and wire `close_request`/SIGINT/SIGTERM shutdown to quit `main_loop` and stop IPC thread. Blast radius: `components/osd/src/{lib,ui}.rs`.
  - **Recommended disposition:** `[backlog]` — low-severity lifecycle hygiene (stale socket is already recovered safely on restart).

## Handoff
- **Verdict:** PASS WITH FIXES — run bounded Phase 4C.1 fix sub-phase (4 steps, 1 per shell crate) before closing Phase 4C feature/task items.
- **Active Nebulous stage:** `production` (no stage transition due; `production -> post_production` scheduled for Phase 5B).
- **Unclosed `Advances:` items (close in Phase 4C.1):** `FEAT-0002`, `TASK-0001` (`bar`); `FEAT-0011`, `TASK-0004` (`launcher`); `FEAT-0013` (`notifications`); `FEAT-0014` (`osd`).
- **Deferred steps:** none.
- **Next-phase (`production`, `pending`) — high:**
  - `BUG-0117` (`bar`): SNI host never registers itself (`IsStatusNotifierHostRegistered` stays `false`).
  - `BUG-0118` (`bar`): SNI items never fetch D-Bus metadata, tray buttons lack `Activate` click handler, `NameOwnerChanged` omits unregister signal.
  - `BUG-0119` (`osd`): Tight 100% CPU reconnect spin loop when compositor IPC connects then closes/errors.
- **Next-phase (`production`, `pending`) — medium:**
  - `BUG-0120` (`bar`): Live UI hardcodes `WIDE_BAR_WIDTH_PX` (1920) and duplicates `BT` label next to `bluetooth_btn`.
  - `BUG-0121` (`bar`): Invalid strftime `clock_format` passes `BarConfig::validate` and panics at runtime.
  - `BUG-0122` (`launcher`): Mouse row selection desynced from `Return` activation; `Up`/`Down` does not scroll viewport.
  - `BUG-0123` (`launcher`): App Menu capture-phase key handler hijacks `Return` on focused category/footer buttons.
  - `BUG-0124` (`launcher`): Absolute file-path `.desktop` `Icon=` entries passed to `from_icon_name` instead of `from_file`.
  - `BUG-0125` (`notifications`): `ControlRequest::History` fails with `FrameTooLarge` above 16 KiB under default `max_history = 50`.
  - `BUG-0126` (`notifications`): Multi-action horizontal `Box` overflows `MIN_CARD_WIDTH_PX` (320px).
  - `BUG-0127` (`notifications`): `GetCapabilities` advertises `icon-static` without rendering `app_icon` in UI.
  - `BUG-0128` (`notifications` & `osd`): `--notify-test` consumes following `--flag` as `BODY`; both binaries have 0 CLI unit tests.
- **Backlog (`backlog`, `pending`) — low:** `BUG-0129` (`bar` zombie leak), `BUG-0130` (`bar` unbounded CLI timeout), `BUG-0131` (`notifications`/`osd`/`launcher` unset `XDG_RUNTIME_DIR` socket fallback), `BUG-0132` (`launcher` Spotlight `File Manager` terminal wrap), `BUG-0133` (`bar` 2s unconditional button rebuild), `BUG-0134` (`osd` shutdown/chmod socket cleanup).
- **Operator decisions:** None pending; Option A approved (keep all 6 `Advances:` items open for Phase 4C.1).
