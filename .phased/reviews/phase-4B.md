# Phase 4B review

Range: `4593366bedbcaa1dfb75540461d274c38620c988..f3d672ba03d0d6dc9eae54e8dd95da454bc673ac`

## Independent pass

### Findings

1. **OpenVPN inline opaque-tag validator bypass via ASCII VT (`\x0b`) / FF (`\x0c`)**
   - **Location:** `components/network/src/vpn.rs:617-627`
   - **Class:** `new defect`
   - **Trigger:** An `.ovpn` profile containing an opaque inline block closed with a leading vertical tab or form feed, e.g. `<ca>\n\x0b</ca>\nscript-security 2\nup /bin/id\n</ca>\nremote 192.0.2.1 1194\n`.
   - **Effect:** `raw_line.trim_matches([' ', '\t', '\r'])` does not strip `\x0b` or `\x0c`, so inside `in_opaque_tag` both `line == format!("</{tag}>")` and `line.starts_with('<')` are `false`. The validator remains in opaque-tag mode and silently skips `script-security 2` and `up /bin/id` until the second `</ca>`, while OpenVPN's C `isspace()`-based inline reader closes `<ca>` at `\x0b</ca>` / `\x0c</ca>` and parses the forbidden directives.

2. **`SystemControlBackend::apply_input_config` does not scrub inherited `TYCHO_*` input env vars**
   - **Location:** `components/tycho-control/src/bridge.rs:585-589`
   - **Class:** `new defect`
   - **Trigger:** Running `tycho-control` inside a live Tycho session where `tycho-input-apply` already exported `TYCHO_KB_REPEAT_DELAY_MS`, `TYCHO_KB_REPEAT_RATE`, `TYCHO_POINTER_ACCEL_PROFILE`, `TYCHO_POINTER_ACCEL_SPEED`, `TYCHO_POINTER_NATURAL_SCROLL`, and `TYCHO_TOUCHPAD_TAP_TO_CLICK` into the user session environment (`components/input-config/bin/tycho-input-apply:309-314,336-337`), then updating `input.conf` and calling `apply_input_config`.
   - **Effect:** `tycho-input-apply` (`lines 77-88, 199-204`) gives inherited process environment variables higher precedence than `$TYCHO_INPUT_CONFIG`, silently overwriting all 6 keyboard-repeat and libinput settings from the newly compiled `input.conf` back to the stale session values.

3. **`tycho-slot-launch` silently drops configured `args = [...]` (and `[slots.<id>.env]`) from `slots.toml`**
   - **Location:** `components/tui-suite/bin/tycho-slot-launch:134-191`
   - **Class:** `new defect`
   - **Trigger:** Launching any slot whose `slots.toml` entry specifies `args` — including `tycho-control`'s own compiled default `power_menu` (`command = "tycho-power-session"`, `args = ["--menu"]`) or any slot updated with `tycho-control slots set <ID> <CMD> --arg ...` (or a `terminal` slot with `args` under `--in-terminal`).
   - **Effect:** `parse_slot_command` only parses `command = "..."` and never reads `args` (or `env`). Verified live: running `tycho-slot-launch --slots-file <compiled> --dry-run power_menu` emits `tycho-power-session` without `--menu`.

4. **`tycho-slot-launch` does not layer user `slots.toml` over `/etc/tycho/slots.toml` or read `user.d/*.toml`**
   - **Location:** `components/tui-suite/bin/tycho-slot-launch:105-125,171-187`
   - **Class:** `new defect`
   - **Trigger:** Creating a partial per-user override file `${XDG_CONFIG_HOME:-~/.config}/tycho/slots.toml` (e.g., overriding only `[slots.browser]`, as described in `components/tui-suite/README.md:28`) or placing drop-in overrides under `<config-dir>/user.d/*.toml` (as supported by `tycho-control::load_effective_slots`).
   - **Effect:** `resolve_slots_file` selects a single file with no fallback merge, so a partial `~/.config/tycho/slots.toml` causes exit `2` (`unknown or unconfigured slot`) for all unoverridden slots and breaks `--in-terminal` (`terminal` slot missing); `user.d/*.toml` overrides are ignored completely, causing `tycho-slot-launch` and `tycho-control slots get` to resolve different commands.

5. **GTK 4 Display page `Toggle Tearing` never updates the output row label (and Audio/Power summaries drop detail)**
   - **Location:** `components/tycho-control/src/gui.rs:391-410` (siblings at `gui.rs:439,460,479,512`)
   - **Class:** `new defect`
   - **Trigger:** Clicking `Toggle Tearing` for an output row in `tycho-control gui`.
   - **Effect:** `tearing_for_btn` and the bottom status bar update, but the output row's `info` label is never updated (unlike `Cycle VRR` at `gui.rs:378-381`), leaving stale `Tearing: off`/`on` text displayed on the row until `Cycle VRR` is clicked. Similarly, Audio volume/mute updates drop the sink name from the summary label and Power profile updates drop the `Available:` list.

6. **GTK 4 Bluetooth and mDNS `Switch::connect_state_set` leave `active` desynced on backend error**
   - **Location:** `components/tycho-control/src/gui.rs:559-573,596-610`
   - **Class:** `new defect`
   - **Trigger:** Toggling the Bluetooth or mDNS `gtk4::Switch` when `set_bluetooth_power` or `set_sharing_mdns` fails (e.g., daemon offline or Polkit cancelled).
   - **Effect:** Returning `glib::Propagation::Stop` prevents `switch.state` from changing while leaving `switch.active` at the failed target value, leaving the GTK switch visually half-toggled/desynced and causing the next click to dispatch the inverted value.

7. **`run_gui` blocks the GTK 4 main thread on synchronous IPC/Polkit subprocesses and discards GTK exit status**
   - **Location:** `components/tycho-control/src/gui.rs:287,597,635,709`
   - **Class:** `new defect`
   - **Trigger:** (a) Starting `tycho-control gui` or clicking `Apply Firewall Rules` / toggling `mDNS` (which spawns `tycho-sharing-ctl` -> `pkexec` via `Command::output()` with no timeout); (b) invoking `tycho-control gui` without an active Wayland/X11 display.
   - **Effect:** (a) Blocking `Command::output()` freezes the GTK 4 UI thread and Wayland redraw/ping handling while the Polkit password dialog is open; (b) `let _exit = app.run_with_args::<&str>(&[]); Ok(())` ignores non-zero `glib::ExitCode`, making `tycho-control gui` exit `0` when GTK fails to open a display.

8. **TUI `Tabs` bar clips tab titles below 63 columns, and the narrow-render test masks it**
   - **Location:** `components/tycho-control/src/tui.rs:603-623` and `components/tycho-control/src/tui.rs:967-987`
   - **Class:** `new defect` and `test defect`
   - **Trigger:** Rendering `ControlDeckApp` at width `< 63` columns (including the tested `60x18` size). The 7 tab titles require `41` title chars + `14` default padding chars + `6` `|` dividers + `2` borders = `63` columns.
   - **Effect:** At `width = 60` (`58` inner cols), `"Slots"` is clipped to `" Slo"`; below `56` `"Sharing"` clips, below `46` `"Network"` clips, below `36` `"Input"` clips, below `28` `"Power"` clips, and below `20` `"Audio"` clips. The test at `tui.rs:982-986` checks `rendered.contains(tab.title())` across the entire buffer instead of `chunks[0]`, passing only because the body `Block` title in `chunks[1]` also renders `" Slots "`.

9. **TUI action dispatch and row-count mismatches on `Network`, `Audio`, `Input`, `Power`, and `Sharing` tabs**
   - **Location:** `components/tycho-control/src/tui.rs:115-118,215-270,365-377,485-496`
   - **Class:** `new defect`
   - **Trigger:** (a) Pressing `Enter`/`Space` while rows 1–3 (`Active SSID`, `WireGuard`, `OpenVPN`) are selected on `Network` (or row 1 on `Audio` / `Input`); (b) pressing `j` on `Power` when `snapshot.power_profile` is `None`; (c) highlighting a specific profile row on `Power` and pressing `Enter`; (d) switching tabs (`Tab`/`1-7`) while `pending_firewall_confirm` is armed.
   - **Effect:** (a) Pressing `Enter` on informational `Network` rows unexpectedly toggles Bluetooth power (and `Audio`/`Input` row 1 trigger row 0's mutation); (b) `item_count()` returns `3` while only `1` unavailable row is rendered, creating phantom cursor steps; (c) pressing `Enter` on `performance` ignores `selected_row` and cycles from the active profile; (d) switching tabs clears `pending_firewall_confirm` but leaves the `"Confirm firewall apply? ..."` text stuck in the footer status message.

10. **`tycho-control slots set <ID> --dry-run` treats `--dry-run` as `<CMD>` and writes it to disk**
    - **Location:** `components/tycho-control/src/main.rs:173-175,243-289`
    - **Class:** `new defect`
    - **Trigger:** Running `tycho-control slots set browser --dry-run` (missing `<CMD>`), or `tycho-control slots set mytool mycmd --arg -h`.
    - **Effect:** `args[3]` (`"--dry-run"`) is unconditionally consumed as `command` before flag parsing starts at `i = 4`, `dry_run` stays `false`, `validate_slot_spec` accepts `"--dry-run"`, and `write_slots_atomic` overwrites `slots.toml` with `command = "--dry-run"`. Separately, `args.iter().any(|a| a == "-h" || a == "--help")` at line 173 hijacks `--arg -h` / `--arg --help` into printing CLI usage.

11. **`ControlConfig::validate` allows empty `input.xkb_layout` and duplicate `outputs[].connector`**
    - **Location:** `components/tycho-control/src/compiler.rs:131-173,238-240`
    - **Class:** `new defect`
    - **Trigger:** Compiling a `ControlConfig` with `input.xkb_layout = ""` or two `OutputEntry` items with the same `connector` (e.g., `"DP-1"`).
    - **Effect:** `compile_configs` succeeds and writes `TYCHO_XKB_LAYOUT=""` (rejected with exit `2` by `components/input-config/bin/tycho-input-apply:213-216`) and duplicate `[[outputs]]` connectors (rejected with `DuplicateConnector` by `components/tycho-compositor/src/output_config.rs:load_output_profiles_from_str`).

12. **`validate_path_arg` permits leading `-`, enabling CLI flag injection into `tycho-network-ctl` / `tycho-sharing-ctl`**
    - **Location:** `components/tycho-control/src/bridge.rs:435-445`
    - **Class:** `new defect`
    - **Trigger:** Passing a `-`-prefixed path (such as `--dry-run` or `-h`) to `import_vpn_file`, `plan_sharing_firewall`, or `apply_sharing_firewall`.
    - **Effect:** Both `tycho-network-ctl` (`components/network/src/main.rs:175-185`) and `tycho-sharing-ctl` (`components/sharing/src/main.rs:115-126`) match `--dry-run`/`-h`/`--help` anywhere in argv, so a `-`-prefixed path is interpreted as an option flag instead of a file path.

### What was not checked
- Live GTK 4 widget rendering and interaction under an active Wayland compositor (`tycho-control gui`).
- Live TTY raw-mode / alternate-screen loop (`run_tui`) and terminal resize handling.
- Live execution of `tycho-slot-launch` against installed host binaries (`rio`, `chromium`, `yazi`, `btop`, `bluetui`, `wiremix`, `lazygit`, `nvim`) or live Chromium policy/Wayland/PipeWire runtime behavior.
- Live host execution of `tycho-audio-ctl`, `tycho-power-session`, `tycho-input-apply`, `tycho-network-ctl`, `tycho-sharing-ctl`, or Polkit (`pkexec`) through `SystemControlBackend`.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Plan & Contract Verification
- **Steps executed:** All 5 Phase 4B steps (`STEP 4K` / `TASK-0124`, `STEP 4L` / `TASK-0125`, `STEP 4M` / `TASK-0126`, `STEP 4N` / `TASK-0127`, `STEP 4O` / `TASK-0128`) completed and closed with zero deferrals and zero amendments. All modified files stayed inside each step's `ALLOWED_FILES`; zero root `Cargo.toml` was created; `components/tycho-control/Cargo.toml` has zero sibling path dependencies.
- **STEP 4K (`BUG-0097`, `components/network`):** Satisfied all explicit contract bullets (`genkey`, `memstats`, `ifconfig-pool-persist`, ASCII `' ' | '\t' | '\r'` trimming, exact lowercase `<tag>`/`</tag>`, nested `<` rejection inside opaque blocks, and unit test). However, **Independent Finding 1** (`\x0b`/`\x0c` VT/FF bypass inside opaque inline blocks) remains an active OpenVPN C `isspace()` parser differential (`origin: plan`, since STEP 4K specified `' ' | '\t' | '\r'` only).
- **STEP 4L (`tycho-control` core):** `SlotRegistry` (17 defaults), `ControlConfig`, `compile_configs`, `load_effective_slots`, atomic writes, `user.d/` preservation, and symlink rejection match the contract. **Independent Finding 11** (empty `xkb_layout` and duplicate `outputs[].connector` accepted by `ControlConfig::validate`, `origin: plan`) is a minor schema parity gap against `tycho-input-apply` and `tycho-compositor`.
- **STEP 4M (`tycho-control` bridge & CLI):** Compositor IPC framing (`GetOutputs`, `SetOutputVrr`, `SetOutputTearing`), graceful degradation in `snapshot()`, explicit confirmation guard in `apply_sharing_firewall`, CLI subcommands, and `README.md` match the contract. **Independent Findings 2, 10, and 12** (`origin: coder`) are concrete runtime/CLI defects missed by unit tests (which only exercised `--dry-run` CLI paths and compositor IPC).
- **STEP 4N (`tycho-control` dual UIs):** Both `ratatui` Control Deck (`tui.rs`) and feature-gated zero-animation GTK 4 UI (`gui.rs`, `StackTransitionType::None`, builds cleanly with both default features and `--no-default-features`) match the specified page list and zero-animation constraints.
  - **Contract violation (`origin: coder`):** **Independent Finding 8** breaks STEP 4N's requirement that the header bar show all 7 tabs cleanly without overflow at `60x18` (`"Slots"` clips below 63 columns, masked by the full-buffer test assertion).
  - **Contract violation (`origin: coder`):** **Independent Finding 9** breaks STEP 4N's row-count clamping and row-scoped action dispatch (`Network`/`Audio`/`Input` trigger row 0's mutation from informational rows; degraded `Power` has `item_count = 3` for 1 rendered row; tab switch leaves stale firewall confirmation footer).
  - **Runtime/UI defects (`origin: coder`):** **Independent Findings 5, 6, and 7** (stale `Toggle Tearing` row label, GTK `Switch` error desync, main-thread blocking during Polkit/IPC subprocesses, and discarded non-zero `gtk4::Application` exit code).
- **STEP 4O (`tui-suite` & `desktop-compat`):** Pinned Phase 4 defaults (`rio`, `chromium`, `yazi`, `btop`, `bluetui`, `wiremix`, `lazygit`, `nvim`), Chromium Wayland/PipeWire/keyring flags and hardening policy JSON, `desktop-compat` `chromium.desktop` MIME alignment, and both `--self-test` scripts pass.
  - **Contract/integration defects (`origin: plan`):** **Independent Findings 3 and 4** stem from STEP 4O Contract 3 specifying single-file `command = "..."` parsing only, which drops `args = [...]` (breaking `tycho-control`'s own compiled `power_menu` default `--menu` and any `slots set ... --arg`) and fails to layer partial `~/.config/tycho/slots.toml` / `user.d/*.toml` overrides onto `/etc/tycho/slots.toml` (contradicting `components/tui-suite/README.md:28` and `tycho-control::load_effective_slots`).

### Nebulous Lifecycle Stage Check
- `neb --root . stage --json` reports `active_phase = "production"` (`137/154` closed), matching `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`).
- `git tag -l` is empty; Phases 4C (`bar`, `launcher`, `notifications`, `osd`) and 5A (`tycho-files`) remain in `production`, with `production -> post_production` scheduled for Phase 5B.
- **Stage transition:** None needed.

### Rocket Bench Hierarchy Check
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`** findings. (`.rocket/` was not modified in Phase 4B; 3 pre-existing `[WARN]` unpushed-feature notices on `network`, `sharing`, and `tycho-files` are unchanged.)

### Finding Origin Summary
- `plan`: Findings 1, 3, 4, 11
- `coder`: Findings 2, 5, 6, 7, 8, 9, 10, 12
- `pre-existing`: none

## Finding Triage Cards

### Card 1 — OpenVPN opaque-tag validator bypass via ASCII VT (`\x0b`) / FF (`\x0c`)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` (`components/network/src/vpn.rs:617-627`)
- **Impact:** Concrete runtime security bypass: `\x0b</ca>` or `\x0c</ca>` closes OpenVPN's C `isspace()` inline block while the Rust validator stays in opaque mode, allowing arbitrary `script-security 2` + `up` command execution through root `tycho-network-helper`.
- **Fix sketch:** Reject ASCII control chars outside `\t`/`\r`/`\n` (or trim `\x0b`/`\x0c` and reject any `<` inside opaque blocks) in `validate_openvpn_conf`, plus regression test. Blast radius: `components/network/src/vpn.rs` (1 file).
- **Recommended disposition:** `next-phase` (high) — privileged validator bypass must be closed before shipping.

### Card 2 — `apply_input_config` does not scrub inherited `TYCHO_*` input env vars
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/bridge.rs:585-589`)
- **Impact:** Concrete runtime failure in every live Tycho session: inherited `TYCHO_KB_REPEAT_*`, `TYCHO_POINTER_*`, and `TYCHO_TOUCHPAD_*` env vars exported at login override `$TYCHO_INPUT_CONFIG` inside `tycho-input-apply`, silently reverting all 6 settings.
- **Fix sketch:** Call `.env_remove(...)` for all 13 `TYCHO_*` input keys before running `tycho-input-apply` in `apply_input_config`, and add a mock-script test verifying overrides apply. Blast radius: `components/tycho-control/src/bridge.rs` (1 file).
- **Recommended disposition:** `next-phase` (high) — silently breaks live input settings updates.

### Card 3 — `tycho-slot-launch` drops configured `args = [...]` (and `env`) from `slots.toml`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tui-suite` (`components/tui-suite/bin/tycho-slot-launch:134-191`)
- **Impact:** Concrete runtime breakage across `tycho-control` ↔ `tui-suite`: compiled default `power_menu` (`args = ["--menu"]`) and any `tycho-control slots set <ID> <CMD> --arg ...` customization launch without their arguments.
- **Fix sketch:** Resolve slot `command` + `args` (and optional `env`) — either by querying `tycho-control slots get` when available or parsing `args = [...]` in POSIX/awk safely without `eval` — and verify in `tycho-tui-suite-verify.sh`. Blast radius: `components/tui-suite/bin/{tycho-slot-launch,tycho-tui-suite-verify.sh}` (2 files).
- **Recommended disposition:** `next-phase` (high) — breaks `tycho-control` slot contract ahead of Phase 4C `bar`/`launcher`.

### Card 4 — `tycho-slot-launch` does not overlay user `slots.toml` onto `/etc/tycho/slots.toml` or read `user.d/*.toml`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tui-suite` (`components/tui-suite/bin/tycho-slot-launch:105-125,171-187`)
- **Impact:** Concrete runtime failure: a partial `~/.config/tycho/slots.toml` breaks every unoverridden slot and `--in-terminal`, and `user.d/*.toml` overrides honored by `tycho-control` are silently ignored.
- **Fix sketch:** Layer candidate files in reverse precedence (`user.d/*.toml` -> user `slots.toml` -> `/etc/tycho/slots.toml` -> fallback) when resolving each slot ID, matching `load_effective_slots`, and test partial overlay + `user.d/` in `tycho-tui-suite-verify.sh`. Blast radius: `components/tui-suite/bin/{tycho-slot-launch,tycho-tui-suite-verify.sh}` (2 files).
- **Recommended disposition:** `next-phase` (medium) — pairs directly with Card 3 in the same 2 files.

### Card 5 — GTK 4 `Toggle Tearing` never updates output row label (and Audio/Power summaries drop detail)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/gui.rs:391-410,439,460,479,512`)
- **Impact:** Concrete UI state desync: clicking `Toggle Tearing` leaves stale `Tearing: off`/`on` on the output row until `Cycle VRR` is clicked; Audio/Power updates lose sink name / available list.
- **Fix sketch:** Clone `info` and `vrr_state` into `tear_btn.connect_clicked` to refresh the row label (matching `vrr_btn`), and preserve sink name / available profiles in Audio/Power summary updates. Blast radius: `components/tycho-control/src/gui.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — straightforward UI correctness fix.

### Card 6 — GTK 4 Bluetooth and mDNS `Switch::connect_state_set` desync on backend failure
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/gui.rs:559-573,596-610`)
- **Impact:** Concrete UI state desync: when `set_bluetooth_power` or `set_sharing_mdns` fails (e.g., Polkit cancel or daemon offline), returning `Propagation::Stop` leaves `switch.active != switch.state` (visually half-toggled, next click sends inverted value).
- **Fix sketch:** On error, revert `switch.set_active(!active)` under a re-entrancy guard before returning `Propagation::Stop`. Blast radius: `components/tycho-control/src/gui.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — straightforward UI correctness fix bundled with Card 5.

### Card 7 — `run_gui` blocks GTK 4 main thread on synchronous IPC/Polkit subprocesses and discards GTK exit code
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/gui.rs:287,597,635,709`)
- **Impact:** Concrete runtime UX/CLI bug: clicking `Apply Firewall Rules` or `mDNS` freezes the GTK 4 window while `pkexec` waits for password input; running `tycho-control gui` without a display silently exits `0` because `app.run_with_args` exit code is discarded.
- **Fix sketch:** Return `Err` when `app.run_with_args` exits non-zero, and offload blocking backend calls (at minimum Polkit-backed `apply_sharing_firewall` / `set_sharing_mdns` and action handlers) off the GTK main thread via `std::thread::spawn` + `glib::idle_add_once` / async channel. Blast radius: `components/tycho-control/src/gui.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — prevents frozen UI during Polkit authentication and fixes headless exit code.

### Card 8 — TUI `Tabs` bar clips below 63 columns and narrow-render test masks it
- **Class:** `new defect` + `test defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/tui.rs:603-623,967-987`)
- **Impact:** Concrete narrow-terminal UI defect: at `< 63` columns (including the contracted `60x18` size), `"Slots"` (and progressively earlier tabs below `56`/`46`/`36` cols) clips in the header bar; the test passes only by matching the body block title.
- **Fix sketch:** Remove per-tab padding (`padding("", "")`) or use compact titles when `area.width < 63` so all 7 tabs fit down to `<= 60` columns (with sliding/abbreviated fallback below 50 cols), and assert tab visibility strictly on header row `y = 1` in the unit test. Blast radius: `components/tycho-control/src/tui.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — directly breaks STEP 4N `60x18` contract and test integrity.

### Card 9 — TUI action dispatch and row-count mismatches on `Network`, `Audio`, `Input`, `Power`, and `Sharing`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/tui.rs:115-118,215-270,365-377,485-496`)
- **Impact:** Concrete interactive bug: pressing `Enter` on `Active SSID`/`WireGuard`/`OpenVPN` rows on `Network` toggles Bluetooth power; degraded `Power` tab allows `selected_row` up to `2` on a 1-row list; switching tabs leaves `"Confirm firewall apply? ..."` stuck in the footer.
- **Fix sketch:** Guard `Enter` dispatch by `selected_row == 0` on `Audio`/`Input`/`Network`, select the highlighted profile on `Power` (and return `1` from `item_count()` when `power_profile.is_none()`), and update `status_message` when `switch_tab` cancels `pending_firewall_confirm`. Blast radius: `components/tycho-control/src/tui.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — prevents unexpected hardware mutations from informational rows, bundled with Card 8.

### Card 10 — `tycho-control slots set <ID> --dry-run` writes `command = "--dry-run"` to disk (and `--arg -h` triggers `--help`)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/main.rs:173-175,243-289`)
- **Impact:** Concrete CLI safety bug: omitting `<CMD>` in `slots set browser --dry-run` consumes `--dry-run` as `<CMD>` and writes it to `slots.toml` on disk; passing `--arg -h` prints help instead of setting the arg.
- **Fix sketch:** Reject flag-like `command` tokens (starting with `-`) in `slots set` parsing (or reject leading `-` in `validate_slot_spec` unless explicitly allowed) and only treat `-h`/`--help` as help outside `--arg` values; add real execution + error tests in `main.rs`. Blast radius: `components/tycho-control/src/main.rs` (1 file).
- **Recommended disposition:** `next-phase` (medium) — `--dry-run` mutating disk on malformed invocation is a clear safety footgun.

### Card 11 — `ControlConfig::validate` allows empty `input.xkb_layout` and duplicate `outputs[].connector`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-control` (`components/tycho-control/src/compiler.rs:131-173,238-240`)
- **Impact:** Low runtime impact: only affects manually crafted invalid `ControlConfig` TOML; downstream `tycho-input-apply` and `tycho-compositor` reject the resulting files cleanly.
- **Fix sketch:** Require `!self.xkb_layout.trim().is_empty()` in `InputSettings::validate` and check `HashSet` uniqueness of `outputs[].connector` in `ControlConfig::validate`. Blast radius: `components/tycho-control/src/compiler.rs` (1 file).
- **Recommended disposition:** `backlog` (low) — minor validation parity tightening.

### Card 12 — `validate_path_arg` permits leading `-`, allowing flag injection into `tycho-network-ctl` / `tycho-sharing-ctl`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-control` (`components/tycho-control/src/bridge.rs:435-445`)
- **Impact:** Low runtime impact: requires a path beginning with `-` (e.g., `--dry-run`); related `BUG-0092` is already parked in `backlog`.
- **Fix sketch:** Reject `raw.starts_with('-')` in `validate_path_arg` (matching `validate_unit_name` and `validate_vpn_profile_name`). Blast radius: `components/tycho-control/src/bridge.rs` (1 file).
- **Recommended disposition:** `backlog` (low) — low-probability edge case, pairs with `BUG-0092`.

## Handoff

- **Verdict:** Conditional pass (`STEP 4K`–`4O` green; `Phase 4B.1` hardening sub-phase needed before `Phase 4C`).
- **Nebulous stage:** `production` (no transition executed; `production -> post_production` remains scheduled for Phase 5B).
- **Closed items:** `BUG-0097`, `FEAT-0025` (`FEAT-0026`, `TASK-0025`, `FEAT-0022`, `TASK-0008` held open until Phase 4B.1 fixes land).
- **Deferred steps:** none.
- **Next-phase (`production`, `pending`):**
  - **High:**
    - `BUG-0101` (`network`): `validate_openvpn_conf` opaque-tag bypass via ASCII VT (`\x0b`) / FF (`\x0c`).
    - `BUG-0102` (`tycho-control`): `apply_input_config` does not scrub inherited `TYCHO_*` session env vars.
    - `BUG-0103` (`tui-suite`): `tycho-slot-launch` drops configured `args` / `env` from `slots.toml`.
  - **Medium:**
    - `BUG-0104` (`tui-suite`): `tycho-slot-launch` ignores partial user overlay and `user.d/*.toml` drop-ins.
    - `BUG-0105` (`tycho-control`): GTK 4 `Toggle Tearing` skips output row label refresh; Audio/Power summaries drop detail.
    - `BUG-0106` (`tycho-control`): GTK 4 Bluetooth/mDNS `Switch` handlers desync `active` on backend error.
    - `BUG-0107` (`tycho-control`): `run_gui` blocks GTK 4 main thread on IPC/Polkit calls and discards non-zero exit code.
    - `BUG-0108` (`tycho-control`): TUI `Tabs` bar clips below 63 cols (breaking `60x18`) and narrow-render test masks it.
    - `BUG-0109` (`tycho-control`): TUI row-dispatch & degraded `Power` row-count mismatches + stale firewall-confirm footer.
    - `BUG-0110` (`tycho-control`): `slots set <ID> --dry-run` writes `--dry-run` as `<CMD>`; `--arg -h` triggers `--help`.
- **Backlog (`backlog`, `pending`, `low`):** `BUG-0111` (empty `xkb_layout` / duplicate `outputs[].connector`), `BUG-0112` (`validate_path_arg` leading `-`).
- **Suggested Phase 4B.1 split:** 3 steps (`network`: `BUG-0101`; `tycho-control`: `BUG-0102`, `BUG-0105`–`BUG-0110`; `tui-suite`: `BUG-0103`–`BUG-0104`), closing `FEAT-0026`, `TASK-0025`, `FEAT-0022`, `TASK-0008`.
- **Decisions for user:** none (all dispositions approved).
