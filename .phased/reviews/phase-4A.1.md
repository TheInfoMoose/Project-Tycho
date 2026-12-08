# Phase 4A.1 review

- **Range:** `958221d989bba705c95e9e2763798b963ca4b0e7..94346af15030d0e2e3aedb0e60f8e644a8f16709`
- **Changed code files inspected in full:**
  - `components/network/src/backend.rs`
  - `components/network/src/bin/tycho-network-helper.rs`
  - `components/network/src/lib.rs`
  - `components/network/src/main.rs`
  - `components/network/src/vpn.rs`
  - `components/sharing/src/config.rs`
  - `components/sharing/src/firewall.rs`
  - `components/sharing/src/lib.rs`
  - `components/sharing/src/main.rs`
- **Static & unit verification run:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exited `0` in both `components/network` (14 tests) and `components/sharing` (11 tests). No sensitive data (real IPs, hosts, emails, tokens, or internal paths) was found in the diff.

## Independent pass

### Finding 1 — OpenVPN inline tag parser differential bypasses all blocked directives (`new defect`)
- **Location:** `components/network/src/vpn.rs:614-654` (`validate_openvpn_conf`)
- **Trigger:** An OpenVPN `.ovpn` config using `ignore-unknown-option <` followed by a spaced tag such as `< ca >`, arbitrary blocked directives (`script-security 2`, `up ...`, `plugin ...`, `config ...`), and a real `<ca>...</ca>` block (or similarly, leading non-ASCII whitespace such as `\u{00A0}<ca>` with `ignore-unknown-option \u{00A0}<ca>`).
- **Effect:** Because `validate_openvpn_conf` trims Unicode whitespace (`raw_line.trim()`) and trims/lowercases the interior of `<...>` (`line[1..line.len() - 1].trim().to_ascii_lowercase()`), `< ca >` sets `in_opaque_tag = Some("ca")` and causes the validator to skip all directives until `</ca>`, returning `Ok(())`. Meanwhile, Debian's `/usr/sbin/openvpn` (OpenVPN 2.6.19, verified locally with `--config ... --show-ciphers`, exit `0`) does not treat `< ca >` as an inline block, ignores `<` via `ignore-unknown-option <`, parses `script-security 2` and `up ...` as active top-level root directives, and then consumes the real `<ca>...</ca>` block cleanly. This completely defeats the OpenVPN directive denylist under `openvpn-client@<profile>.service`.

### Finding 2 — OpenVPN denylist omits arbitrary-file-writing directives `genkey`, `memstats`, and `ifconfig-pool-persist` (`new defect`)
- **Location:** `components/network/src/vpn.rs:521-546` (`BLOCKED_OPENVPN_DIRECTIVES`)
- **Trigger:** Importing an OpenVPN `.ovpn` profile containing `remote 192.0.2.1 1194` alongside `genkey secret <target_path>` (or `genkey tls-crypt-v2-client <path>` / `genkey tls-crypt-v2-server <path>`), `memstats <target_path>`, or `ifconfig-pool-persist <target_path>`.
- **Effect:** `validate_openvpn_conf` accepts the profile because `BLOCKED_OPENVPN_DIRECTIVES` blocks `log`, `log-append`, `writepid`, and `status` but omits these sibling file-writing options. Verified locally with Debian's `/usr/sbin/openvpn` (OpenVPN 2.6.19): running `openvpn --config` on a config with `genkey secret /tmp/tycho-ovpn-genkey-test` immediately created/truncated and wrote 636 bytes to the target path. Under root-owned `openvpn-client@<profile>.service`, this allows arbitrary root file creation/overwrite.

### Finding 3 — SMB sensitive directory denylist omits Debian `/var/run` symlink to `/run` (`new defect`)
- **Location:** `components/sharing/src/config.rs:39-43` (`SENSITIVE_SYSTEM_DIRS`)
- **Trigger:** Configuring an SMB share with `path = "/var/run"` or a subpath such as `path = "/var/run/dbus"`.
- **Effect:** `SENSITIVE_SYSTEM_DIRS` blocks `/run` and Debian merged-usr aliases (`/bin`, `/sbin`, `/lib`, `/lib64`), but omits `/var/run` (which is a symlink `/var/run -> /run` on Debian, verified locally via `ls -ld /var/run`). Because `validate_smb_share` checks paths lexically via `normalize_absolute_path`, `/var/run` and `/var/run/*` bypass the `/run` restriction and are rendered into `/etc/samba/tycho-shares.conf`.

### Finding 4 — Multi-WLAN fallback in `snapshot()` can select an `iwd`-failing interface over a working disconnected station and does not prioritize `routable` over `carrier` (`new defect`)
- **Location:** `components/network/src/backend.rs:423-449` (`SystemdIwdBackend::snapshot`)
- **Trigger:**
  1. Multi-WLAN host where no interface is currently connected, `wlan_candidates[0]` fails `iwctl station <iface> get-networks` (`CommandFailed`, e.g., virtual/monitor/unmanaged link), and `wlan_candidates[1]` succeeds with `Ok(networks)` (disconnected).
  2. Multi-WLAN host where `wlan0` (`carrier`, no IP) and `wlan1` (`routable`, full connectivity) are both connected.
- **Effect:**
  1. When no WLAN is connected, line 448 falls back to `wlan_candidates.first()` (`wlan0`, which `iwctl` rejected) instead of the first interface where `get_wifi_networks` succeeded (`wlan1`).
  2. Because line 426 partitions `"routable" | "carrier"` into a single bucket in original link order, a `carrier`-only WLAN wins over a `routable` WLAN listed later.

### Finding 5 — `validate_wireguard_endpoint` accepts leading `'+'` in port numbers (`new defect`)
- **Location:** `components/network/src/vpn.rs:224-228` (`validate_wireguard_endpoint`)
- **Trigger:** Providing a manual WireGuard endpoint such as `"vpn.example.com:+51820"`.
- **Effect:** Rust's `u16::from_str` accepts a leading `'+'` sign, so `validate_wireguard_endpoint` emits `Endpoint = vpn.example.com:+51820` without rejecting it, causing a runtime configuration failure in `wg`/`getaddrinfo` (no INI injection or security bypass).

### Not checked in independent pass
- Live host execution of `pkexec` / Polkit authorization (`org.tycho.network.policy`, `org.tycho.sharing.policy`) against `polkitd`, `systemd-networkd`, `iwd`, `bluez`, `systemd-resolved`, `smbd`, `ssh.service`, and `ufw`.
- Root execution of `tycho-network-helper` and `tycho-sharing-helper` against `/etc/wireguard`, `/etc/openvpn/client`, `/etc/samba`, and `/etc/systemd/resolved.conf.d`.
- Components outside the Phase 4A.1 diff.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
All 5 steps of Phase 4A.1 completed with zero deferrals, zero amendments, and zero out-of-scope file mutations:
- **STEP 4F (`TASK-0119`, `Advances: BUG-0085, BUG-0089`):** Implemented every literal item in `Contract & Behavior` (`BLOCKED_OPENVPN_DIRECTIVES` expansion + `management-*`, ASCII `[A-Za-z0-9_-]` directive token validation, opaque inline tag allowlist, `<connection>` validation, `validate_wireguard_endpoint` IPv6 support, README updates, and both tests). However, **Findings 1 and 2** prove that `validate_openvpn_conf` remains bypassable against real Debian OpenVPN 2.6.19 (both root command execution via `< ca >` + `ignore-unknown-option <` and arbitrary root file write via `genkey`), so the underlying security goal of `BUG-0085` is not yet fully closed. `BUG-0089` (IPv6 WireGuard endpoints) is satisfied aside from the minor non-security `+port` edge case in Finding 5.
- **STEP 4G (`TASK-0120`, `Advances: BUG-0086`):** Fully meets contract (`VpnProfileList`, `list_vpn_profiles_from_dirs`, read-only `tycho-network-helper list` emitting stems-only JSON from hardcoded dirs, `resolve_vpn_list` fallback on `PermissionDenied`, `vpn list --dry-run`, README, and both unit tests).
- **STEP 4H (`TASK-0121`, `Advances: BUG-0090`):** Fully meets literal contract (`SystemdIwdBackend::snapshot()` multi-`wlan` iteration, `CommandSpawn | CommandFailed` graceful degradation for `iwctl` and `bluetoothctl`, strict `bluetooth_tui_override` validation, direct command methods preserved, and test). Finding 4 stems from the contract's own bucket/fallback specification (`{"routable", "carrier"}` and `candidates.first()`).
- **STEP 4I (`TASK-0122`, `Advances: BUG-0091`):** Fully meets literal contract (`/bin`, `/sbin`, `/lib`, `/lib64`, `/run` in `SENSITIVE_SYSTEM_DIRS`, `\` rejection in `path`/`comment`, trailing-space share name rejection and trimmed dedup, and test). Finding 3 (`/var/run -> /run`) was omitted from the contract's directory list.
- **STEP 4J (`TASK-0123`, `Advances: BUG-0087, BUG-0088`):** Fully meets contract (`set-mdns <on|off>` CLI + dry-run + docs, `ALLOWED_SHARING_UNITS` + `canonicalize_sharing_unit` mapping `sshd.service` -> `ssh.service`, `SharingManager::snapshot()` querying `ssh.service`, `control_sharing_service()`, CLI `service` canonicalization, and all tests).

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production`: 56/56, `production`: 125/148, `post_production`: 0/0, `backlog`: 43 total / 2 done).
- Matches plan header (`**Nebulous stage:** production`). Per `### Future phases`, `production -> post_production` is scheduled at Phase 5B after Phases 4B–5A reach feature-complete DE milestone; zero git tags exist. **No stage transition proposed.**

### Rocket Bench hierarchy check
- `.rocket/` was not modified in Phase 4A.1.
- `rktb --path . audit --strict` exited `0` with **0 `[ERROR]`** and **0 `[WARN] HierarchyDrift`** findings (3 expected `[WARN]` notices for unpushed local features on `network`, `sharing`, `tycho-files`).

### Independent finding origins & duplicate check
- Checked read-only against all 48 pending `neb` items (`7` in `production`, `41` in `backlog`): **zero duplicates** with existing backlog items (`BUG-0092`..`BUG-0096`, `TASK-0118`).
- **Finding 1** (`vpn.rs:614-654`): origin **`coder`** (retained Unicode `.trim()` and interior `<...>` `.trim().to_ascii_lowercase()` when tightening inline tag handling).
- **Finding 2** (`vpn.rs:521-546`): origin **`plan`** (contract blocklist omitted `genkey`, `memstats`, and `ifconfig-pool-persist`).
- **Finding 3** (`config.rs:39-43`): origin **`plan`** (contract directory list omitted Debian symlink `/var/run -> /run`).
- **Finding 4** (`backend.rs:423-449`): origin **`plan`** (contract explicitly specified single `{"routable", "carrier"}` bucket and `candidates.first()` fallback).
- **Finding 5** (`vpn.rs:224-228`): origin **`plan`** (contract specified `port` parsing as `u16` with `port > 0`).

---

## Finding Triage Cards (Pre-Filing — Awaiting Operator Approval)

### Card 1 — OpenVPN inline tag parser differential bypasses all blocked directives
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `network` (`components/network/src/vpn.rs:614-654`)
- **Impact:** **High (concrete runtime security bypass)** — verified locally against Debian OpenVPN 2.6.19: `ignore-unknown-option <` + `< ca >` + `script-security 2` + `up ...` + `<ca>...</ca>` passes `validate_openvpn_conf` (`Ok(())`) and executes blocked directives as root under `openvpn-client@<profile>.service` (same parser differential applies to leading non-ASCII whitespace like `\u{00A0}<ca>`).
- **Fix sketch:** Trim only ASCII spaces/tabs/CR (`trim_matches(|c| matches!(c, ' ' | '\t' | '\r'))`), require exact lowercase `<tag>` and `</tag>` with zero interior whitespace (never `.trim()` inside `<...>`), and reject any `<...>` line inside opaque blocks other than the matching closing `</tag>`. Blast radius: `components/network/src/vpn.rs` (+ tests).
- **Recommended disposition:** **`[next-phase]`** (`high` severity in `production`, scope `network`) — complete root command-execution bypass; must be fixed (e.g., as a small Step 1 in Phase 4B) before `tycho-control` exposes OpenVPN config upload.

### Card 2 — OpenVPN denylist omits arbitrary-file-writing directives `genkey`, `memstats`, and `ifconfig-pool-persist`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` (`components/network/src/vpn.rs:521-546`)
- **Impact:** **High (concrete runtime security bypass)** — verified locally against Debian OpenVPN 2.6.19: `genkey secret <path>` in an `.ovpn` config passing `validate_openvpn_conf` immediately creates/truncates and writes 636 bytes to an arbitrary path as root when `openvpn-client@<profile>.service` starts; `memstats` and `ifconfig-pool-persist` are sibling arbitrary-file-writing directives.
- **Fix sketch:** Add `"genkey"`, `"memstats"`, and `"ifconfig-pool-persist"` to `BLOCKED_OPENVPN_DIRECTIVES` and add regression assertions. Blast radius: `components/network/src/vpn.rs` (+ tests).
- **Recommended disposition:** **`[next-phase]`** (`high` severity in `production`, scope `network`) — fold directly with Card 1 into a single 1-file hardening step at the start of Phase 4B.

### Card 3 — SMB sensitive directory denylist omits Debian `/var/run` symlink to `/run`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `sharing` (`components/sharing/src/config.rs:39-43`)
- **Impact:** **Medium (concrete runtime validation gap)** — on Debian `/var/run` is a symlink to `/run`; lexical validation blocks `/run` and `/run/dbus` but allows `/var/run` and `/var/run/dbus` to be exported via Samba.
- **Fix sketch:** Add `"/var/run"` (and `"/var/lock"`) to `SENSITIVE_SYSTEM_DIRS` and add test cases. Blast radius: `components/sharing/src/config.rs` (1-line constant + test).
- **Recommended disposition:** **`[backlog]`** (`medium` severity in `backlog`, scope `sharing`) — Phase 4A.1 already served as the 1 fix sub-phase; alternatively easy to bundle with Cards 1–2 if promoted to `[next-phase]`.

### Card 4 — Multi-WLAN disconnected fallback in `snapshot()` can pick an `iwd`-failing interface and does not prefer `routable` over `carrier`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` (`components/network/src/backend.rs:423-449`)
- **Impact:** **Low (concrete runtime edge case on multi-WLAN hosts)** — when no WLAN is connected, `snapshot()` falls back to `wlan_candidates[0]` even if `iwctl` failed on it and succeeded on `wlan_candidates[1]`; when both a `carrier` and `routable` WLAN are connected, `carrier` can beat `routable`.
- **Fix sketch:** Track `first_valid_iwd_iface` when `get_wifi_networks` returns `Ok(_)` for the disconnected fallback, and order `routable` before `carrier` before other states. Blast radius: `components/network/src/backend.rs`.
- **Recommended disposition:** **`[backlog]`** (`low` severity in `backlog`, scope `network`) — edge-case multi-adapter polish, non-blocking for Phase 4B.

### Card 5 — `validate_wireguard_endpoint` accepts leading `'+'` in port numbers
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `network` (`components/network/src/vpn.rs:224-228`)
- **Impact:** **Low (concrete runtime input-validation edge case, non-security)** — `"vpn.example.com:+51820"` passes `u16::from_str` and renders an invalid `Endpoint` for `wg`/`getaddrinfo` (no INI injection or privilege impact).
- **Fix sketch:** Require `!port_str.is_empty() && port_str.bytes().all(|b| b.is_ascii_digit())` before `port_str.parse::<u16>()`. Blast radius: `components/network/src/vpn.rs`.
- **Recommended disposition:** **`[backlog]`** (`low` severity in `backlog`, scope `network`) — tiny non-security edge case (also safe to fold opportunistically if `vpn.rs` is edited for Cards 1–2, or `[drop]`).

## Handoff
- **Verdict:** Conditional pass — all 5 Phase 4A.1 steps (`4F`–`4J`) met literal contracts and unit/clippy/fmt/rktb gates; 2 verified OpenVPN 2.6.19 security bypasses remain in `components/network/src/vpn.rs`.
- **Nebulous stage:** `production` (no transition executed; `production -> post_production` remains scheduled for Phase 5B).
- **Closed `Advances:` items:** `BUG-0085` (superseded by `BUG-0097`), `BUG-0086`, `BUG-0087`, `BUG-0088`, `BUG-0089`, `BUG-0090`, `BUG-0091`.
- **Next-phase items (`production`, pending):**
  - `BUG-0097` (`high`, `network`): Fix OpenVPN `< ca >` / `\u{00A0}<ca>` inline-tag parser differential (`validate_openvpn_conf`) and block `genkey`, `memstats`, `ifconfig-pool-persist` (`BLOCKED_OPENVPN_DIRECTIVES`) in `components/network/src/vpn.rs`. Fold as Step 1 of **Phase 4B** before `tycho-control` wires OpenVPN upload UI.
- **Backlog items (`backlog`, pending):**
  - `BUG-0098` (`medium`, `sharing`): Add Debian `/var/run` (and `/var/lock`) to `SENSITIVE_SYSTEM_DIRS` in `components/sharing/src/config.rs`.
  - `BUG-0099` (`low`, `network`): Prefer `iwctl`-responsive interface in disconnected multi-WLAN fallback and rank `routable` ahead of `carrier` in `components/network/src/backend.rs`.
  - `BUG-0100` (`low`, `network`): Reject leading `'+'` in `validate_wireguard_endpoint` port parsing (`components/network/src/vpn.rs`).
- **Deferred steps to re-split:** None.
- **Decisions for next `phase-plan`:** None open — proceed to **Phase 4B** (lead with 1-file `BUG-0097` OpenVPN hardening step, then `tycho-control`, `bar`, `launcher`, `notifications`/`osd`, and pinned app slots).
