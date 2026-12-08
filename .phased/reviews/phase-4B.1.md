# Phase 4B.1 review

Range: `a5090c6fa47b0f9e031ee5bf924186c472975e04..6ad9175564f387eeb37c0d19bd386a3d63a48d09`

## Independent pass

### Traced files and checks
- `components/network/src/vpn.rs` (including sibling `validate_wireguard_conf`): verified ASCII control-byte rejection (`< 0x20` except `\t`/`\n`/`\r`, plus `0x7f`), inline tag handling, and bare `\r` interactions.
- `components/tui-suite/bin/tycho-slot-launch`, `components/tui-suite/bin/tycho-tui-suite-verify.sh`, `components/tui-suite/README.md`: verified layered `user.d/*.toml` / `slots.toml` precedence against `components/tycho-control/src/compiler.rs::load_effective_slots`, `mawk` NUL-delimited record parsing, multi-line `args`, `[slots.<id>.env]` merging, and ran `bash -n` + `tycho-tui-suite-verify.sh --self-test`.
- `components/tycho-control/src/bridge.rs`: verified all 13 `INPUT_OVERRIDE_ENV_VARS` match `components/input-config/bin/tycho-input-apply` 1-to-1 and checked sibling `apply_*` methods.
- `components/tycho-control/src/main.rs`: verified `parse_args` `-h`/`--help` handling across all subcommands and `<CMD>` leading-`-` rejection in `slots set`.
- `components/tycho-control/src/tui.rs`: verified tab-bar width math across 29..80+ columns (exact thresholds at 63 and 49 cols), `item_count()` vs `active_page_rows()` parity for all 7 tabs in populated and degraded states, row-scoped Enter dispatch, and `pending_firewall_confirm` cancellation on tab switch.
- `components/tycho-control/src/gui.rs`: verified `spawn_backend_task` async dispatch, `GtkSwitch` error rollback guards, formatter consistency, and exit-code propagation.
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` in `components/network` and `components/tycho-control`, plus `--no-default-features` clippy in `components/tycho-control`. All passed. No sensitive data found in changed files.

### Findings

1. **`components/tycho-control/src/gui.rs:758-792` — `confirm_check` can re-enable `Apply Firewall Rules` while a Polkit apply is in flight**
   - **Class:** `new defect`
   - **Trigger:** On the Sharing page, check the firewall confirmation checkbox and click `Apply Firewall Rules` (which disables `apply_fw_btn` and dispatches `backend.apply_sharing_firewall(&cfg_job, true)` via `spawn_backend_task`). While the background task is running (e.g., waiting on a Polkit prompt), uncheck and re-check `confirm_check`.
   - **Effect:** `confirm_check` remains sensitive during flight and its `connect_toggled` handler (`gui.rs:759-761`) unconditionally calls `btn_for_check.set_sensitive(check.is_active())`, prematurely re-enabling `apply_fw_btn` and allowing concurrent duplicate privileged firewall-apply invocations. (Sibling pattern: Audio `-5%`/`+5%`/`Toggle Mute` at `gui.rs:478-566` and Power profile buttons at `gui.rs:579-608` disable only the clicked button rather than the sibling control group, allowing concurrent clicks to read a stale `current_vol` cell or race overlapping profile switches.)

2. **`components/tui-suite/bin/tycho-slot-launch:552-559` — `command -v` runs before `[slots.<id>.env]` `PATH` overrides are applied**
   - **Class:** `new defect`
   - **Trigger:** Configure a slot (or `terminal` under `--in-terminal`) with `[slots.<id>.env]` overriding `PATH` to include a directory containing `command` that is not in the parent process `PATH`, and launch without `--dry-run`.
   - **Effect:** Line 552 executes `command -v "${ARGV[0]}"` in the parent environment before line 558 (`exec env "${ENV_PAIRS[@]}" "${ARGV[@]}"`), causing `tycho-slot-launch` to fail with `command not found` (exit 127) even though `exec env` would have resolved the binary under the slot's configured `PATH`.

3. **`components/tycho-control/src/tui.rs:523-526` vs `components/tycho-control/src/tui.rs:233-250` — Degraded Audio row 1 hint contradicts row-0-only Enter dispatch**
   - **Class:** `new defect`
   - **Trigger:** Open the Audio tab when `snapshot.audio` is `None` (degraded/offline), move selection down to row 1 (`"Press Enter to retry mute or +/- to set volume"`), and press `Enter`.
   - **Effect:** Because `execute_selected_action` now restricts mute toggling to `selected_row == 0`, pressing `Enter` on row 1 performs no retry and displays `"Select row 0 (Volume) to toggle mute, or use +/- to adjust volume"`, directly contradicting row 1's on-screen instruction and referring to `"row 0 (Volume)"` when row 0 actually displays `"Audio subsystem unavailable (tycho-audio-ctl offline)"`.

4. **`components/tycho-control/src/gui.rs:304-315` — `spawn_backend_task` silently drops `gio::spawn_blocking` `Err` leaving widgets permanently disabled**
   - **Class:** `new defect`
   - **Trigger:** Any panic inside a `ControlBackend` call dispatched through `spawn_backend_task`.
   - **Effect:** `if let Ok(result) = gtk4::gio::spawn_blocking(work).await` ignores `Err(JoinError)`, so `on_done` never runs, leaving the triggering button/switch permanently insensitive (or the window stuck on `"Loading settings..."` on startup).

5. **`components/tycho-control/src/bridge.rs:1053-1060` — Unit test mutates process-wide environment variables during parallel test execution**
   - **Class:** `test defect`
   - **Trigger:** `cargo test` runs `apply_input_config_scrubs_inherited_tycho_input_env_vars` concurrently with other tests in `tycho_control` that read `std::env` or spawn child processes (`std::env::set_var` / `remove_var` mutates global `environ` without synchronization against concurrent `fork`/`exec` or `getenv`).
   - **Effect:** While no other current test reads those 13 `TYCHO_*` input variables, mutating global env vars in a parallel test introduces latent thread-safety/flakiness risk (and becomes `unsafe` under Rust 2024).

### What was not checked
- Live interactive GTK 4 window execution under a Wayland compositor (`run_gui`, `populate_settings_stack`, `GtkSwitch` visual state transitions, and real Polkit prompts — headless environment has no Wayland display server).
- Live interactive `ratatui` terminal execution on a real TTY (verified via `TestBackend` rendering and key-dispatch unit tests only).
- Real `tycho-input-apply`, `tycho-audio-ctl`, `tycho-power-ctl`, `tycho-network-ctl`, `tycho-sharing-ctl`, and `tycho-compositor` IPC daemon integration on a booted host.
- Real `openvpn` binary parsing of edge-case `.ovpn` files (verified against static analysis of OpenVPN C `isspace`/`fgets` semantics and unit tests).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 4P (`components/network/src/vpn.rs`, Advances: `BUG-0101`):** Met. `validate_openvpn_conf` rejects all ASCII control bytes `< 0x20` except `\t`/`\n`/`\r`, plus `0x7f` (`vpn.rs:606-613`), preserving existing validation rules. Required test `openvpn_validator_rejects_vt_ff_and_control_char_opaque_tag_bypass` is present and passing.
- **STEP 4Q (`components/tycho-control/src/{bridge,main}.rs`, Advances: `BUG-0102`, `BUG-0110`):** Met. `INPUT_OVERRIDE_ENV_VARS` enumerates all 13 `tycho-input-apply` keys (`bridge.rs:30-44`) and `build_input_apply_command` calls `.env_remove` on each before setting `TYCHO_INPUT_CONFIG`. `parse_args` removes the global `-h`/`--help` pre-scan, scopes help detection to command/flag positions, rejects `<CMD>` starting with `'-'` in `slots set`, and preserves `--arg -h` / `--arg --help` verbatim. Both required tests pass (with minor parallel-test env mutation noted in Finding #5).
- **STEP 4R (`components/tycho-control/src/{tui,gui}.rs`, Advances: `BUG-0105`–`BUG-0109`, `FEAT-0026`, `TASK-0025`):** Met. `render_tabs_bar` enforces exact 63-col and 49-col breakpoints (`tui.rs:647-678`), `Power` degraded `item_count == 1`, row-scoped `Enter` dispatch is active across `Audio`/`Input`/`Network`/`Power`, and `switch_tab` clears `pending_firewall_confirm` + sets `"Firewall apply cancelled"`. `gui.rs` exposes `format_output_row_label`, `format_audio_summary`, `format_power_summary`, and `check_gtk_exit_code`, dispatches initial snapshot and all 9 mutations off the GTK 4 main thread via `spawn_backend_task`, adds `Rc<Cell<bool>>` switch rollback guards, preserves zero-animation CSS/`StackTransitionType::None`, and propagates GTK exit codes. All required tests pass under both default (`gtk4-ui`) and `--no-default-features` builds (with async checkbox re-enable race noted in Finding #1, degraded Audio row 1 copy mismatch in Finding #3, and `JoinError` silent drop in Finding #4).
- **STEP 4S (`components/tui-suite/{bin/tycho-slot-launch,bin/tycho-tui-suite-verify.sh,README.md}`, Advances: `BUG-0103`, `BUG-0104`, `FEAT-0022`, `TASK-0008`):** Met. `tycho-slot-launch` implements 5-tier default and 2-tier explicit layered resolution (`user.d/*.toml` reverse lexicographical order matching `load_effective_slots`), parses `command`, single/multi-line `args = [...]`, and `[slots.<id>.env]` in `awk` without `eval` or Python, and updates `tycho-tui-suite-verify.sh` + `README.md`. All `--self-test` checks pass (with `command -v` before `ENV_PAIRS` `PATH` noted in Finding #2).
- **Scope, deferrals, and amendments:** Zero out-of-scope edits, zero deferrals, zero amendments.

### Nebulous lifecycle stage check
- `neb --root . stage --json` reports `active_phase = "production"` (`143/168` completed in `production`; `pre_production` `56/56`, `post_production` `0/0`, `backlog` `2/48`).
- Matches `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`). No git release tags exist, and the planned `production -> post_production` transition is scheduled at Phase 5B (after Phase 4C GTK 4 shell chrome and Phase 5A `tycho-files`). **No stage transition is due.**

### Rocket Bench hierarchy check
- `.rocket/` was untouched in Phase 4B.1.
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`** (only pre-existing unpushed-feature warnings on `network`, `sharing`, `tycho-files`).

### Independent finding origins & duplicate check
- Checked all open/pending `neb` items in `production` (25) and `backlog` (46): **zero duplicates** with Findings #1–#5.
- Origins: Finding #1 (`coder`), Finding #2 (`plan` — STEP 4S contract explicitly ordered `command -v` before `exec env`), Finding #3 (`coder`), Finding #4 (`coder`), Finding #5 (`coder`). No independent findings withdrawn.

## Finding Triage Cards

### Card 1 — GTK 4 `confirm_check` can re-enable `Apply Firewall Rules` mid-flight (plus sibling Audio/Power button groups)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `tycho-control` — `components/tycho-control/src/gui.rs:758-792` (siblings: `gui.rs:478-566`, `579-608`)
- **Impact:** Concrete runtime UI concurrency edge case (medium): unchecking and re-checking `confirm_check` while `apply_sharing_firewall` is waiting on Polkit re-enables `apply_fw_btn` mid-flight, permitting overlapping privileged firewall-apply calls; rapid clicks across sibling Audio (`-5%`/`+5%`/`Mute`) or Power buttons can read stale `current_vol` or overlap mutations.
- **Fix sketch:** Disable `confirm_check` (or guard `connect_toggled` with an `Rc<Cell<bool>>` `in_flight` flag) while `apply_sharing_firewall` runs; disable sibling Audio/Power button boxes during active mutations. Blast radius: `components/tycho-control/src/gui.rs` (1 file).
- **Recommended disposition:** `[backlog]` (severity `medium`) — Phase 4B.1 already served as the Phase 4B fix sub-phase; requires deliberate mid-flight UI interaction and does not block Phase 4C shell chrome.

### Card 2 — `tycho-slot-launch` checks `command -v` before applying `[slots.<id>.env]` `PATH`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `.rocket/` component `tui-suite` — `components/tui-suite/bin/tycho-slot-launch:552-559`
- **Impact:** Concrete runtime edge case (low): if a slot configures a custom `PATH` in `[slots.<id>.env]` to locate `command` outside the parent `PATH`, pre-exec `command -v "${ARGV[0]}"` exits `127` before `exec env` runs.
- **Fix sketch:** Resolve `command -v` using `MERGED_ENV[PATH]` when `PATH` is present in `MERGED_ENV` (keeping exit `127` when genuinely missing). Blast radius: `components/tui-suite/bin/{tycho-slot-launch,tycho-tui-suite-verify.sh}` (2 files).
- **Recommended disposition:** `[backlog]` (severity `low`) — rare custom-`PATH`-in-slot-env edge case; does not affect default or standard slots.

### Card 3 — Degraded Audio tab row 1 hint contradicts row-0-only Enter dispatch
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `tycho-control` — `components/tycho-control/src/tui.rs:523-526` (`execute_selected_action` at `tui.rs:233-250`)
- **Impact:** Concrete runtime UX copy mismatch (low): when `snapshot.audio` is `None`, row 1 displays `"Press Enter to retry mute or +/- to set volume"`, but pressing `Enter` on row 1 performs no retry and instructs `"Select row 0 (Volume) to toggle mute..."`.
- **Fix sketch:** Update degraded Audio rows so row 0 carries `[Enter:retry mute +/-:vol]` and row 1 directs the user to row 0 (or remove the misleading `Press Enter` prompt from row 1). Blast radius: `components/tycho-control/src/tui.rs` (1 file).
- **Recommended disposition:** `[backlog]` (severity `low`) — cosmetic copy mismatch on offline degraded Audio tab only.

### Card 4 — `spawn_backend_task` silently drops `gio::spawn_blocking` `Err`, leaving widgets stuck disabled
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `tycho-control` — `components/tycho-control/src/gui.rs:304-315`
- **Impact:** Defensive low-likelihood runtime impact (low): only triggers if a `ControlBackend` implementation panics on the GLib blocking pool; `on_done` is skipped and the triggering button/switch stays disabled (or initial `"Loading settings..."` never clears).
- **Fix sketch:** Handle `Err(_)` from `gio::spawn_blocking` by surfacing a worker-failure message and invoking a recovery callback that re-enables the widget. Blast radius: `components/tycho-control/src/gui.rs` (1 file).
- **Recommended disposition:** `[backlog]` (severity `low`) — no known panic path in `SystemControlBackend`; purely defensive.

### Card 5 — `bridge.rs` unit test mutates process-wide env vars during parallel `cargo test`
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `.rocket/` component `tycho-control` — `components/tycho-control/src/bridge.rs:1053-1060`
- **Impact:** `synthetic/test-only` — zero runtime impact and no current test failures (no other test reads the 13 `TYCHO_*` input env vars), though mutating global `environ` in parallel tests becomes `unsafe` in Rust 2024.
- **Fix sketch:** Guard env mutation with a test-only `Mutex` or run the subprocess env-inheritance assertion via an isolated child process; `Command::get_envs()` already verifies all 13 `env_remove` calls deterministically. Blast radius: `components/tycho-control/src/bridge.rs` (1 file).
- **Recommended disposition:** `[drop]` — zero runtime impact, deterministic `Command::get_envs()` coverage already present, and no active flake.

## Handoff

- **Verdict:** PASS — Phase 4B.1 (`STEP 4P`–`STEP 4S`) met all contracts with zero regressions, zero deferrals, and all Rust/shell/`rktb audit --strict` gates green. Ready to plan **Phase 4C** (GTK 4 shell chrome: `bar`, `launcher`, `notifications`, `osd`).
- **Active Nebulous stage:** `production` (no stage transition executed; next planned transition `production -> post_production` is at Phase 5B).
- **Closed `Advances:` items (14):** `BUG-0101` (`network`), `BUG-0102`, `BUG-0105`–`BUG-0110`, `FEAT-0026`, `TASK-0025` (`tycho-control`), `BUG-0103`, `BUG-0104`, `FEAT-0022`, `TASK-0008` (`tui-suite`).
- **Next-phase items filed (`production`):** None (`0`).
- **Backlog items filed (`backlog`, `pending`):**
  - `BUG-0113` (`medium`, `tycho-control`): GTK 4 `confirm_check` can re-enable `Apply Firewall Rules` mid-flight and sibling Audio/Power buttons race (`components/tycho-control/src/gui.rs:758-792`).
  - `BUG-0114` (`low`, `tycho-control`): Degraded Audio tab row 1 hint contradicts row-0-only Enter dispatch (`components/tycho-control/src/tui.rs:523-526`).
  - `BUG-0115` (`low`, `tycho-control`): GTK 4 `spawn_backend_task` silently drops `gio::spawn_blocking` `Err` (`components/tycho-control/src/gui.rs:304-315`).
  - `BUG-0116` (`low`, `tui-suite`): `tycho-slot-launch` checks `command -v` before applying `[slots.<id>.env]` `PATH` overrides (`components/tui-suite/bin/tycho-slot-launch:552-559`).
- **Deferred steps to re-split:** None.
- **Decisions for the user:** None — proceed to Phase 4C planning (`FEAT-0002`, `TASK-0001`, `FEAT-0011`, `TASK-0004`, `FEAT-0013`, `FEAT-0014`).
