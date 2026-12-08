# Phase 4A review

- **Range:** `14b5ac8a06d0f13375b752242f18dbb23b62e371..8be20248ee9251e7608611ec0459c6cbf685c76c`
- **Changed code/config files inspected:** `components/tycho-compositor/src/drm_backend.rs`, `components/tycho-compositor/src/state.rs`, `components/network/{Cargo.toml,README.md,polkit/org.tycho.network.policy,src/lib.rs,src/backend.rs,src/vpn.rs,src/main.rs,src/bin/tycho-network-helper.rs}`, `components/sharing/{Cargo.toml,README.md,config/sharing.toml,polkit/org.tycho.sharing.policy,src/lib.rs,src/config.rs,src/firewall.rs,src/main.rs,src/bin/tycho-sharing-helper.rs}`.
- **Offline gates run:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` passed in `components/network`, `components/sharing`, and `components/tycho-compositor`; `tycho-sharing-ctl validate-config config/sharing.toml` exited `0`; `cargo clippy --features drm-kms --all-targets -- -D warnings` passed in `components/tycho-compositor`.

## Independent pass

### Findings

1. **`components/network/src/vpn.rs:453-524` (`validate_openvpn_conf`) — `new defect`**
   - **Trigger:** Importing an OpenVPN `.ovpn` file containing (a) `config /tmp/evil.ovpn` (includes an external unvalidated config file), (b) quoted or backslash-escaped directive names (`"script-security" 2`, `"up" /tmp/pwn.sh`, `'plugin' /tmp/evil.so`), or (c) omitted privileged execution/file-write directives (`tls-crypt-v2-verify`, `management`, `log`, `log-append`, `writepid`, `status`, `setenv`, `cd`, `chroot`). Conversely, valid `.ovpn` configs that declare `remote` inside an inline `<connection>...</connection>` block skip the block completely.
   - **Effect:** Complete bypass of the Polkit helper's root command-execution defense when `openvpn-client@<profile>.service` runs as root (arbitrary root command execution via `config` or quoted `"up"`/`"script-security"`, or arbitrary root file overwrite via `log`/`writepid`), plus false rejection (`missing a remote directive`) of valid `<connection>`-based `.ovpn` profiles.

2. **`components/network/src/main.rs:850-866`, `components/network/src/vpn.rs:589-593, 679-684` (`vpn list` on `0o700` root dirs) — `new defect`**
   - **Trigger:** Running unprivileged `tycho-network-ctl vpn list` when `/etc/wireguard` or `/etc/openvpn/client` exists with `root:root` mode `0o700` (which `tycho-network-helper install` itself creates at `vpn.rs:592`, and which matches Debian defaults).
   - **Effect:** `list_vpn_profiles_in_dir` calls `fs::read_dir(dir)` unprivileged and only treats `ErrorKind::NotFound` as empty; `PermissionDenied` (`EACCES`) fails `tycho-network-ctl vpn list` at runtime for normal desktop users.

3. **`components/sharing/src/main.rs:15-26` vs `components/sharing/src/bin/tycho-sharing-helper.rs:17-22, 104-115` (Missing `set-mdns` CLI subcommand) — `new defect`**
   - **Trigger:** Attempting to apply or toggle `systemd-resolved` mDNS (`/etc/systemd/resolved.conf.d/60-tycho-mdns.conf` + `systemctl restart systemd-resolved.service`) through `tycho-sharing-ctl`.
   - **Effect:** `tycho-sharing-helper` implements `set-mdns <on|off>`, and `config.rs`/`firewall.rs` implement `render_resolved_mdns_conf` / `install_resolved_mdns_conf_in_dir`, but `tycho-sharing-ctl` exposes no subcommand to invoke `set-mdns`, leaving mDNS enablement unreachable from `tycho-control` and operators.

4. **`components/sharing/src/lib.rs:170`, `components/sharing/src/firewall.rs:21` (`sshd.service` vs Debian `ssh.service`) — `new defect`**
   - **Trigger:** Running `tycho-sharing-ctl service sshd.service enable` or `tycho-sharing-ctl status` on Debian (`openssh-server`), where the real unit file is `ssh.service` and `sshd.service` is only an `Alias=` created once `ssh.service` is enabled.
   - **Effect:** From the safe-off default (SSH disabled), `systemctl enable --now sshd.service` fails on Debian (`Refusing to operate on alias name` / unit not found), and `systemctl is-enabled sshd.service` fails to accurately report SSH enablement.

5. **`components/network/src/backend.rs:327-335`, `components/network/src/main.rs:185` (Wi-Fi passphrase exposed in `iwctl` argv; leading-`-` SSID/path rejection) — `new defect`**
   - **Trigger:** Running `tycho-network-ctl wifi connect <iface> <ssid> --passphrase-stdin`, or passing a valid SSID / file path starting with `-` (e.g. `-FreeWiFi-`).
   - **Effect:** Although `tycho-network-ctl` reads the passphrase over stdin, `SystemdIwdBackend::connect_wifi` passes it in plaintext argv (`iwctl --passphrase <pass> ...`), exposing it in `/proc/<pid>/cmdline` to local processes. Additionally, `main.rs:185` rejects any positional argument starting with `-` as an unknown option with no `--` end-of-options separator, blocking valid leading-`-` SSIDs and filenames.

6. **`components/network/src/vpn.rs:152-168, 175` (`validate_wireguard_field` rejects IPv6 endpoints) — `new defect`**
   - **Trigger:** Submitting a manual WireGuard config (`vpn import-manual wireguard ...`) whose `endpoint` uses bracketed IPv6 syntax such as `[2001:db8::1]:51820`.
   - **Effect:** `validate_wireguard_field` unconditionally rejects `[` and `]` in all fields including `endpoint`, preventing any IPv6 WireGuard endpoint from being configured manually.

7. **`components/network/src/backend.rs:421-445` (`SystemdIwdBackend::snapshot` fails hard on unavailable Wi-Fi/Bluetooth and checks only first `wlan` link) — `new defect`**
   - **Trigger:** Calling `tycho-network-ctl status` when (a) a `wlan` interface exists in `networkctl` while `iwd` is stopped/rfkill-off/unmanaged, (b) `bluetoothctl` is missing or `bluetooth.service` is inactive (returning an error other than `"no default controller"`), or (c) multiple `wlan` links exist and only the second is connected.
   - **Effect:** Cases (a) and (b) abort the entire `NetworkSnapshot` with `CommandFailed`/`CommandSpawn` instead of degrading `active_ssid: None` or offline Bluetooth state, breaking `bar` and `tycho-control` status polling. Case (c) misreports `active_ssid: None` while connected on the secondary Wi-Fi adapter.

8. **`components/sharing/src/config.rs:13-15, 289-371, 427-459` (SMB validation gaps: merged-usr symlinks, `/run`, trailing `\` line continuation, trailing-space share names) — `new defect`**
   - **Trigger:** Defining an SMB share with (a) `path = "/lib"`, `"/bin"`, `"/sbin"`, or `"/run"`, (b) `path` ending in `\` (e.g. `"/srv/public\\"`), or (c) two shares `"Public"` and `"Public "`.
   - **Effect:** (a) On Debian merged-usr, `/bin`, `/sbin`, `/lib`, `/lib64` symlink directly to `/usr/...`, bypassing `SENSITIVE_SYSTEM_DIRS`, and `/run` exposes system runtime sockets; (b) Samba parses trailing `\` as a line continuation, merging `read only = yes` into `path = ...` and corrupting the generated stanza; (c) Samba trims bracketed section headers so `"Public"` and `"Public "` collide despite passing case-insensitive deduplication.

9. **`components/sharing/src/lib.rs:159-173`, `components/sharing/src/main.rs:332` (Hardcoded `wayvnc.service` for custom remote-desktop slots and hard failure on missing `resolvectl`) — `new defect`**
   - **Trigger:** Setting a non-`wayvnc` `remote_desktop.slot_command` in `sharing.toml` or running `tycho-sharing-ctl status` on a system without `resolvectl` installed.
   - **Effect:** `SharingManager::snapshot` (and `status --dry-run`) always queries `systemctl --user is-active wayvnc.service`, misreporting `remote_desktop_active` for swapped slots; missing `resolvectl` returns `CommandSpawn` and fails the entire snapshot instead of reporting `mdns_active: false`.

10. **`components/network/src/lib.rs:85-96`, `components/sharing/src/main.rs:260-296` (Unreaped child and masked stderr on `BrokenPipe` writing to `pkexec` stdin) — `new defect`**
    - **Trigger:** `pkexec` exits early (e.g., Polkit auth cancelled/denied or helper exits immediately on error) before consuming stdin while the caller writes a config payload up to 64 KiB.
    - **Effect:** `write_all(...)?` returns `Err(BrokenPipe)` before `child.wait_with_output()`, leaking an unreaped child process and replacing `pkexec`/helper's actual stderr error with a generic `Broken pipe` I/O error. (`sharing/src/main.rs:266` also inherits parent stdin when `stdin_payload` is `None` instead of `Stdio::null()`.)

11. **`components/sharing/src/firewall.rs:47-50, 109-209` (`DeleteAllow` unused; disabling services leaves `ufw` ports open) — `new defect`**
    - **Trigger:** Enabling a sharing service, applying `firewall apply --confirm`, then disabling the service in `sharing.toml` and re-running `firewall plan` / `firewall apply --confirm`.
    - **Effect:** `build_firewall_plan` only emits `FirewallAction::Allow` rules for currently enabled services and never generates `DeleteAllow` rules for previously enabled services, leaving closed services' ports open in `ufw`.

12. **`components/network/Cargo.toml:22` (Unused `toml` dependency) — `new defect`**
    - **Trigger:** Inspecting `components/network/Cargo.toml` and `components/network/src/`.
    - **Effect:** `toml = "0.8"` (plus transitive `toml_edit`/`toml_datetime`/`toml_write` in `Cargo.lock`) is declared as a dependency but never imported or used anywhere in `components/network/src/`.

13. **`components/sharing/src/main.rs:528-648`, `components/network/src/main.rs:962-1136` (CLI execution paths and unprivileged `vpn list` untested) — `test defect`**
    - **Trigger:** Running `cargo test --workspace` in `components/sharing` and `components/network`.
    - **Effect:** `components/sharing/src/main.rs` only unit-tests `parse_args` (`run_cli` exit-code-2 confirmation refusal, `validate-config config/sharing.toml`, `--dry-run` payloads, and `tycho-sharing-helper::execute_command` are untested). `components/network/src/main.rs` leaves `prepare_vpn_file_config`, `prepare_vpn_manual_config`, `read_passphrase_from_stdin`, and `run_polkit_helper` untested, and `vpn.rs` never tests unprivileged `list_vpn_profiles_in_dir` against a `0o700` root-owned directory.

### Traced Clean
- **`components/tycho-compositor/src/drm_backend.rs` & `components/tycho-compositor/src/state.rs`:** VRR `last_attempted_vrr` latch prevents repeated `use_vrr` retries on failure and resets on `desired_vrr == actual_vrr`, `Ok(())`, VT-switch `reset_swapchain_buffers()`, and `RefreshSurfaceState` `reset_state()`. `poll_ipc()` computes pre- and post-poll `tearing_active`, broadcasts `IpcEvent::OutputsChanged` once on transition when `display_policy_changed` did not already broadcast it, and requests redraw; verified no double-broadcast with `sync_vrr_and_tearing()` and tested end-to-end via real Wayland `wp_tearing_control_v1` commits and IPC socket subscription.
- **Sensitive data scan:** No real IPs, hostnames, emails, credentials, tokens, or personal paths found in changed files (all fixtures use RFC 5737 addresses, loopback/wildcard, locally administered `02:00:00:00:00:xx` MACs, `example.com`, and `testuser`).

### Not Checked
- Live runtime execution on a booted Debian host/VM against real `pkexec`, Polkit agent, `systemd-networkd`/`networkctl`, `iwd`/`iwctl`, `bluez`/`bluetoothctl`, `wg-quick@`, `openvpn-client@`, `systemd-resolved`/`resolvectl`, `wsdd`, `wayvnc`, `ssh`/`sshd`, `smbd`, or `ufw`.
- Live DRM/KMS hardware scanout with `tycho-compositor --features drm-kms` (note: running `cargo test --features drm-kms` inside the sandbox hit a pre-existing/sandbox failure in unrelated test `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags`, while `cargo clippy --features drm-kms --all-targets -- -D warnings` passed and all 59 default-feature tests passed).
- Online crate advisory / vulnerability checks for `Cargo.lock` entries (offline environment).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-Step Compliance (`STEP 4A` – `STEP 4E`)

- **`STEP 4A` (`TASK-0113`, `Advances: BUG-0079, BUG-0080`):** All contract items and both required tests (`should_attempt_vrr_update_latches_failed_attempts_and_resets`, `poll_ipc_broadcasts_outputs_changed_when_tearing_active_transitions`) are implemented and passing. Both `BUG-0079` and `BUG-0080` are satisfied and proposed to close.
- **`STEP 4B` (`TASK-0114`, `components/network` core crate):** All contract structs, `NetworkBackend` trait, `SystemdIwdBackend`, `tycho-network-ctl` CLI subcommands, and required unit tests are present and green.
- **`STEP 4C` (`TASK-0115`, `components/network` VPN & Polkit helper):** All contract symbols, `tycho-network-helper`, `org.tycho.network.policy`, CLI `vpn` subcommands, README, and required unit tests are present and green, but independent review surfaced high-severity security/runtime defects in `validate_openvpn_conf` (Finding #1) and unprivileged `vpn list` against `0o700` dirs (Finding #2), plus IPv6 endpoint rejection (Finding #6).
- **`STEP 4D` (`TASK-0116`, `components/sharing` core crate):** All contract structs, validators, renderers, `SharingManager::snapshot`, `tycho-sharing-ctl`, and required unit tests are present and green.
- **`STEP 4E` (`TASK-0117`, `components/sharing` firewall & Polkit helper):** All contract symbols (`build_firewall_plan`, `apply_firewall_plan`, `ConfirmationRequired` exit-2 gate), `tycho-sharing-helper`, `org.tycho.sharing.policy`, `config/sharing.toml`, README, and required unit tests are present and green, but `tycho-sharing-ctl` lacks a `set-mdns` subcommand (Finding #3) and `sshd.service` fails enablement on Debian where `ssh.service` is the real unit (Finding #4).

### Deferrals, Amendments & Scope Compliance
- **Deferrals / Amendments:** None in Phase 4A (`STEP 4A`..`STEP 4E` all closed cleanly in `.tracker/`).
- **Unrequested changes / Scope:** None; every commit stayed within its step's `ALLOWED_FILES` and preserved non-workspace component isolation (zero root `Cargo.toml`, zero cross-component path deps).

### Nebulous Lifecycle Stage Check
- `.tracker/project.toml` `active_phase = "production"` matches `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`).
- No release tags exist; Phases 4B (shell chrome + dual `tycho-control`) and 5A (`tycho-files`) remain in `production` before the planned Phase 5B `production -> post_production` transition. **No stage transition proposed.**

### Rocket Bench Hierarchy & Audit Check
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`**.
- **Informational note:** `rktb audit --strict` emits 3 expected `[WARN]` lines (`network`, `sharing`, `tycho-files` have `pushed = false` local features and no linked tasks yet; `.tracker/phases/production/domains/` does not yet have `network` or `sharing` scopes — `TASK-0114`..`TASK-0117` were tracked under `desktop`). Creating `network` and `sharing` scopes in `.tracker/` (or running `rktb push` when ready) will keep component-scoped bugs cleanly separated from `desktop`.

### Origin Assignment (Independent Findings)
- **#1 (`validate_openvpn_conf` bypasses & `<connection>` rejection):** `plan` + `coder` (plan specified only a 12-directive literal token blocklist outside `<...>` blocks; coder did not unquote tokens, block `config`/file-write directives, or parse `<connection>`).
- **#2 (`vpn list` `EACCES` on `0o700` dirs):** `plan` (plan required `0o700` root dir creation in helper while specifying unprivileged `fs::read_dir` in `tycho-network-ctl vpn list`).
- **#3 (Missing `set-mdns` CLI subcommand in `tycho-sharing-ctl`):** `plan` (plan specified `set-mdns` on `tycho-sharing-helper` but omitted it from `tycho-sharing-ctl` subcommands).
- **#4 (`sshd.service` vs Debian `ssh.service`):** `plan` (plan/D8 hardcoded `sshd.service`, which is an alias on Debian that fails `systemctl enable --now` when disabled).
- **#5 (Wi-Fi passphrase in `iwctl` argv; leading-`-` SSID/path rejection):** `plan` (for `iwctl --passphrase` argv invocation) + `coder` (for `main.rs:185` rejecting leading-`-` positionals without `--`).
- **#6 (`validate_wireguard_field` rejects IPv6 endpoints):** `plan` (plan explicitly forbade `[` and `]` across all fields including `endpoint`).
- **#7 (`SystemdIwdBackend::snapshot` hard-fails on unavailable Wi-Fi/BT & checks only first `wlan`):** `plan` + `coder`.
- **#8 (SMB validation gaps: merged-usr symlinks, `/run`, trailing `\`, trailing-space share dedup):** `plan` + `coder`.
- **#9 (Hardcoded `wayvnc.service` for custom slots & missing `resolvectl` spawn failure):** `plan` + `coder`.
- **#10 (Unreaped child / masked stderr on `BrokenPipe` writing stdin to `pkexec`):** `coder`.
- **#11 (`DeleteAllow` unused; disabling services leaves `ufw` ports open):** `plan`.
- **#12 (Unused `toml = "0.8"` dependency in `components/network/Cargo.toml`):** `plan` (explicitly listed in `STEP 4B` contract).
- **#13 (Untested CLI execution paths & unprivileged `vpn list`):** `plan` + `coder`.

---

## Finding Triage Cards (Pre-Filing — Zero `neb` Mutations Yet)

### F1 — OpenVPN validator blocklist bypass (`config`, quoted directives, file-write directives) & `<connection>` rejection
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `network` — `components/network/src/vpn.rs:453-524`
- **Impact:** **High (Security / Runtime)** — Arbitrary root command execution (`config /tmp/evil.ovpn` or `"script-security" 2` + `"up" /tmp/pwn.sh`) and arbitrary root file overwrite (`log`/`writepid`) through the Polkit helper; also falsely rejects valid `<connection>`-based `.ovpn` files.
- **Fix sketch:** Unquote/unescape directive tokens (or reject quotes/backslashes on directive tokens), expand blocklist to reject `config`, `tls-crypt-v2-verify`, `management`, `log`, `log-append`, `writepid`, `status`, `setenv`, `setenv-safe`, `cd`, `chroot`, `tmp-dir`, and allow/validate directives inside `<connection>...</connection>` while restricting inline blocks to known safe PEM/key tags. Blast radius: `components/network/src/vpn.rs` (+ tests).
- **Recommended disposition:** `[next-phase]` — Must close root privilege-escalation bypass in Polkit helper before Phase 4B `tycho-control` exposes VPN upload UI.

### F2 — Unprivileged `tycho-network-ctl vpn list` fails with `PermissionDenied` on `0o700` VPN dirs
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` — `components/network/src/main.rs:850-866`, `components/network/src/vpn.rs:589-593, 679-684`
- **Impact:** **High (Runtime)** — `tycho-network-helper install` creates `/etc/wireguard` and `/etc/openvpn/client` with `0o700 root:root` (matching Debian defaults), causing unprivileged `tycho-network-ctl vpn list` to fail with `EACCES` for desktop users.
- **Fix sketch:** Add a read-only `list` subcommand to `tycho-network-helper` (or dedicated read-only Polkit action / graceful handling + helper fallback) so `tycho-network-ctl vpn list` returns profile names safely without weakening `0o700` directory permissions or exposing secret contents. Blast radius: `components/network/src/{bin/tycho-network-helper.rs,main.rs,vpn.rs}` + `polkit/org.tycho.network.policy` + `README.md`.
- **Recommended disposition:** `[next-phase]` — Phase 4B `tycho-control` VPN view depends directly on `vpn list`.

### F3 — `tycho-sharing-ctl` exposes no subcommand for `tycho-sharing-helper set-mdns`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `sharing` — `components/sharing/src/main.rs:15-26`, `components/sharing/src/bin/tycho-sharing-helper.rs:17-22, 104-115`
- **Impact:** **Medium-High (Runtime / Contract Gap)** — `tycho-control` and operators have no CLI path to toggle `systemd-resolved` mDNS even though `tycho-sharing-helper` and `firewall.rs` already implement `set-mdns <on|off>`.
- **Fix sketch:** Add `mdns <on|off>` (or `set-mdns <on|off>`) subcommand to `tycho-sharing-ctl` honoring `--dry-run` and delegating to `pkexec /usr/libexec/tycho-sharing-helper set-mdns <on|off>`. Blast radius: `components/sharing/src/main.rs`, `components/sharing/README.md`.
- **Recommended disposition:** `[next-phase]` — Phase 4B `tycho-control` sharing UI needs this subcommand to toggle LAN mDNS.

### F4 — `sshd.service` fails `systemctl enable --now` on Debian (where `ssh.service` is the real unit)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `sharing` — `components/sharing/src/lib.rs:170`, `components/sharing/src/firewall.rs:21`
- **Impact:** **Medium-High (Runtime)** — On Debian (`openssh-server`), `sshd.service` is an alias of `ssh.service`; enabling or querying `sshd.service` from the safe-off disabled state fails (`Refusing to operate on alias name`).
- **Fix sketch:** Add `ssh.service` to `ALLOWED_SHARING_UNITS` (preferring/canonicalizing `ssh.service` on Debian while accepting `sshd.service` as an alias mapped to `ssh.service`, or resolving whichever real unit exists) and update `SharingManager::snapshot()` + `status --dry-run`. Blast radius: `components/sharing/src/{lib.rs,firewall.rs,main.rs}`, `components/sharing/README.md`.
- **Recommended disposition:** `[next-phase]` — Directly breaks SSH toggle on the target Debian OS.

### F5 — Wi-Fi passphrase exposed in `iwctl --passphrase` argv; CLI rejects leading-`-` SSIDs/paths
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `network` — `components/network/src/backend.rs:327-335`, `components/network/src/main.rs:174-190`
- **Impact:** **Medium (Security / Runtime)** — Local processes can read plaintext Wi-Fi passphrases from `/proc/<pid>/cmdline` while `iwctl` runs; valid SSIDs or file paths starting with `-` fail argument parsing with no `--` separator.
- **Fix sketch:** Support `--` end-of-options in `tycho-network-ctl` `parse_args`, and migrate `SystemdIwdBackend::connect_wifi` from `iwctl --passphrase` CLI argv to `net.connman.iwd` D-Bus (or `iwd` agent/credential channel) so secrets never enter argv. Blast radius: `components/network/src/{backend.rs,main.rs}` (+ potential `zbus`/D-Bus backend wiring).
- **Recommended disposition:** `[backlog]` — Avoiding `iwctl --passphrase` argv requires a D-Bus client/agent migration beyond a small patch; safe to track in backlog unless operator wants `--` separator split out now.

### F6 — `render_wireguard_manual_config` rejects valid IPv6 endpoints (`[addr]:port`)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` — `components/network/src/vpn.rs:152-168, 175`
- **Impact:** **Medium (Runtime)** — Any IPv6 WireGuard endpoint (e.g. `[2001:db8::1]:51820`) fails validation because `validate_wireguard_field` rejects `[` and `]` for all fields.
- **Fix sketch:** Add a dedicated `validate_wireguard_endpoint` validator (parsing `SocketAddr` or `host:port` / `[ipv6]:port` without control chars/newlines) instead of rejecting brackets on `endpoint`. Blast radius: `components/network/src/vpn.rs`.
- **Recommended disposition:** `[next-phase]` — Small, isolated fix alongside F1 in `components/network/src/vpn.rs`.

### F7 — `SystemdIwdBackend::snapshot` hard-fails when Wi-Fi/Bluetooth unavailable and checks only first `wlan` link
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `network` — `components/network/src/backend.rs:365-445`
- **Impact:** **Medium (Runtime)** — When `iwd` is stopped/rfkill-blocked or `bluetoothctl`/`bluetoothd` is absent/inactive (returning a message other than `"no default controller"`), `tycho-network-ctl status` fails completely instead of degrading gracefully, breaking `bar` and `tycho-control` status polling; secondary USB Wi-Fi adapters are also ignored.
- **Fix sketch:** In `snapshot()`, iterate all `wlan` links (preferring routable/carrier or first connected SSID) and degrade `get_wifi_networks` / `bluetooth_status` non-fatal errors (e.g., `NotFound`/service inactive) to `active_ssid: None` / offline `BluetoothStatus`. Blast radius: `components/network/src/backend.rs`.
- **Recommended disposition:** `[next-phase]` — Phase 4B `bar` and `tycho-control` poll `tycho-network-ctl status` continuously.

### F8 — SMB share validation bypasses (merged-usr symlinks, `/run`, trailing `\` continuation, trailing-space dedup)
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `sharing` — `components/sharing/src/config.rs:13-15, 248-386, 427-459`
- **Impact:** **Medium (Security / Correctness)** — On Debian merged-usr, `/bin`, `/sbin`, `/lib`, `/lib64` symlink to `/usr` (bypassing `SENSITIVE_SYSTEM_DIRS`), `/run` exposes system sockets, trailing `\` in `path` triggers Samba line continuation eating `read only = yes`, and `"Public"` vs `"Public "` collide in Samba after header trimming.
- **Fix sketch:** Add `/bin`, `/sbin`, `/lib`, `/lib64`, `/run` to `SENSITIVE_SYSTEM_DIRS`; reject trailing `\` (or any `\`/control) in `path`/`comment`; reject leading/trailing whitespace in share names (or normalize trimmed names for deduplication and rendering). Blast radius: `components/sharing/src/config.rs`.
- **Recommended disposition:** `[next-phase]` — Small security/correctness hardening in privileged Samba generator before Phase 4B UI writes `sharing.toml`.

### F9 — `SharingManager::snapshot` hardcodes `wayvnc.service` for custom remote-desktop slots and fails hard if `resolvectl` is absent
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `sharing` — `components/sharing/src/lib.rs:159-173`, `components/sharing/src/main.rs:332`
- **Impact:** **Low-Medium (Runtime)** — Misreports `remote_desktop_active` when `slot_command` is customized away from `wayvnc`, and crashes `status` with `CommandSpawn` if `resolvectl` is not installed.
- **Fix sketch:** Degrade `ErrorKind::NotFound` on `resolvectl` to `mdns_active: false`, and allow optional `service_unit` on `RemoteDesktopSlot` (defaulting to `wayvnc.service` only for `wayvnc`). Blast radius: `components/sharing/src/{config.rs,lib.rs,main.rs}`.
- **Recommended disposition:** `[backlog]` — Default slot is `wayvnc` on Debian with `systemd-resolved`.

### F10 — Early `pkexec` exit with large stdin payload leaves unreaped child and masks stderr with `BrokenPipe`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `network` & `sharing` — `components/network/src/lib.rs:85-96`, `components/sharing/src/main.rs:260-296`
- **Impact:** **Low-Medium (Runtime)** — Cancelling Polkit auth or hitting immediate helper rejection can return `I/O error: Broken pipe` instead of `pkexec`/helper stderr and leak a zombie child; `sharing/src/main.rs:266` also inherits stdin when `stdin_payload` is `None`.
- **Fix sketch:** Set `Stdio::null()` when `stdin_payload` is `None`; ignore `ErrorKind::BrokenPipe` on `stdin.write_all` (dropping stdin before unconditionally calling `child.wait_with_output()`) so the child is always reaped and real exit code/stderr are reported. Blast radius: `components/network/src/lib.rs`, `components/sharing/src/main.rs`.
- **Recommended disposition:** `[backlog]` — Small polish fix; easy to bundle or defer.

### F11 — `FirewallAction::DeleteAllow` is never emitted; disabling sharing services leaves `ufw` rules open
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `sharing` — `components/sharing/src/firewall.rs:47-50, 109-209`
- **Impact:** **Low-Medium (Security / UX)** — Disabling a previously enabled sharing service in `sharing.toml` does not generate `ufw --force delete allow ...` rules, leaving ports open until manually removed.
- **Fix sketch:** Add stateful/diff-based planning (comparing `SharingConfig` against current `ufw` rules or a persisted applied-rule state) to emit `DeleteAllow` entries for disabled services. Blast radius: `components/sharing/src/{firewall.rs,main.rs,bin/tycho-sharing-helper.rs}`.
- **Recommended disposition:** `[backlog]` — Requires stateful rule-diff design beyond Phase 4A's stateless planner.

### F12 — Unused `toml = "0.8"` dependency in `components/network/Cargo.toml`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` — `components/network/Cargo.toml:22`, `components/network/Cargo.lock`
- **Impact:** **Low (Hygiene)** — Pulls unused `toml`/`toml_edit` crates into `components/network` build and lockfile.
- **Fix sketch:** Remove `toml = "0.8"` from `components/network/Cargo.toml` and regenerate `components/network/Cargo.lock` offline. Blast radius: `components/network/{Cargo.toml,Cargo.lock}`.
- **Recommended disposition:** `[backlog]` — Non-functional hygiene cleanup.

### F13 — CLI execution paths (`run_cli` / `execute_command`) and unprivileged `vpn list` are untested
- **Class:** `test defect`
- **Origin:** `plan` + `coder`
- **Location:** `sharing` & `network` — `components/sharing/src/main.rs:528-648`, `components/network/src/main.rs:962-1136`
- **Impact:** **Low-Medium (`synthetic/test-only`)** — Only argument parsing (and network dry-run builder) are covered in binary unit tests; `sharing`'s exit-code-2 confirmation refusal in `main.rs`, `validate-config config/sharing.toml`, and `tycho-sharing-helper::execute_command` lack automated tests.
- **Fix sketch:** Add binary integration/unit tests exercising `run_cli` (including exit-2 confirmation refusal and `--dry-run` JSON), `prepare_vpn_*`, and helper `execute_command` with mock runners. Blast radius: `components/sharing/src/{main.rs,bin/tycho-sharing-helper.rs}`, `components/network/src/{main.rs,bin/tycho-network-helper.rs}`.
- **Recommended disposition:** `[backlog]` — Regression tests for F1–F4/F6–F8 will be added with their fixes; broader CLI test coverage fits backlog.

## Handoff

- **Verdict:** Conditional pass — `STEP 4A` (`tycho-compositor`) clean; `components/network` and `components/sharing` need a bounded fix sub-phase before Phase 4B `tycho-control`/`bar` bind to them.
- **Nebulous stage:** `production` (no transition executed; Phase 4B & 5A stay in `production`).
- **Closed (`Advances:`):** `BUG-0079`, `BUG-0080`.
- **Next-phase (`production`, pending — fix before Phase 4B UI):**
  - **High (`network`):** `BUG-0085` (OpenVPN validator bypasses: `config`, quoted directives, `log`/`writepid`/etc., `<connection>` rejection), `BUG-0086` (unprivileged `vpn list` `EACCES` on `0o700` dirs).
  - **Medium (`sharing`):** `BUG-0087` (wire `mdns`/`set-mdns` in `tycho-sharing-ctl`), `BUG-0088` (Debian `ssh.service` vs `sshd.service` alias), `BUG-0091` (SMB merged-usr `/bin`/`/sbin`/`/lib`/`/lib64`, `/run`, trailing `\`, trailing-space dedup).
  - **Medium (`network`):** `BUG-0089` (IPv6 `[addr]:port` WireGuard endpoints), `BUG-0090` (`snapshot()` graceful Wi-Fi/BT degradation & multi-`wlan` scan).
- **Backlog (`backlog`, pending):**
  - **Medium (`network`):** `BUG-0092` (`iwctl --passphrase` argv / `--` CLI separator).
  - **Low (`network`/`sharing`):** `BUG-0093` (custom remote-desktop unit + missing `resolvectl`), `BUG-0094` (`pkexec` stdin `BrokenPipe` zombie/stderr), `BUG-0095` (stateful `ufw` `DeleteAllow`), `BUG-0096` (unused `toml` dep in `network`), `TASK-0118` (CLI/helper test coverage).
- **Deferred steps:** None.
- **Decisions for user:** None blocking (`network` and `sharing` scopes created; `rktb pull` synced cleanly with zero `HierarchyDrift`).
