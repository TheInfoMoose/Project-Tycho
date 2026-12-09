# Phase 5B.1 review

Range: `b3ec207ed0a05796a575cce6a00056b6d32e2431..ca89c255b26594a163caa5a5bf13de5975ca5699`

## Independent pass

### Findings

1. **`components/greeter/bin/tycho-greeter-verify.sh:247-292` (`old bug`, `test defect`, outside Phase 5B.1 diff — user-reported runtime failure)**
   - **Trigger:** Running `components/greeter/bin/tycho-greeter-verify.sh --self-test` (or `scripts/verify-release.sh --check-scripts`) under normal scheduling variance where `mock_session_cli` completes before the backgrounded `mock_cli_comp` bash process finishes initializing.
   - **Effect:** `components/greeter/bin/tycho-greeter-session:154` spawns `mock_cli_comp` asynchronously (`&`) and immediately invokes `mock_session_cli` (`wait-ready`) at line 163. `mock_session_cli` (`tycho-greeter-verify.sh:260-265`) records `$*` and exits `1` immediately without synchronizing on `$mock_cli_comp_pid_file`. `tycho-greeter-session` exits `1` and its `EXIT` trap (`cleanup()` at lines 71-72) sends `SIGTERM` to `$COMPOSITOR_PID` before `mock_cli_comp` reaches line 252 (`printf '%s\n' "$$" >"$mock_cli_comp_pid_file"`), causing line 289 to fail with `FAIL: mock-cli compositor did not record its PID`. Sibling check at line 495 (`fake_compositor`) is unaffected because `comp_pid_file` is written before `wayland-9` is bound, which gates `tycho-greeter-session` progression.

2. **`components/tui-suite/config/chromium-flags.conf:4` (`old bug`, minor stale comment)**
   - **Trigger:** Inspecting `components/tui-suite/config/chromium-flags.conf` alongside the newly split `components/tui-suite/config/chromium-wayland.sh` and `packaging/novos-manifest.toml:529-537`.
   - **Effect:** Line 4 still reads `# System-wide Debian drop-in: /etc/chromium.d/tycho-wayland (append flags to CHROMIUM_FLAGS)` without referencing `/etc/tycho/chromium-flags.conf` or `config/chromium-wayland.sh`. Comment-only; zero runtime impact.

### What was traced
- Read full diffs of all 5 non-doc code/config files changed in `b3ec207ed0a05796a575cce6a00056b6d32e2431..ca89c255b26594a163caa5a5bf13de5975ca5699`:
  - `components/tui-suite/config/chromium-wayland.sh` — verified POSIX `sh` (`/bin/dash`) behavior under `sh -eu` with unset, empty (`""`), and pre-existing `CHROMIUM_FLAGS`, export propagation to child shell, and exact flag parity with `chromium-flags.conf`.
  - `components/tui-suite/bin/tycho-tui-suite-verify.sh` — verified new drop-in existence, `sh -n`, `eval`/`python`, hygiene, and POSIX sourcing/export assertions; executed `--self-test` (PASS).
  - `components/tui-suite/README.md` — verified install table matches `packaging/novos-manifest.toml` (`/etc/tycho/chromium-flags.conf`, `/etc/chromium.d/tycho-wayland`, `/etc/chromium/policies/managed/tycho-policy.json`).
  - `packaging/novos-manifest.toml` — checked `[[install_files]]` entries and siblings for target collisions or mismatched `.d/` drop-ins; executed `scripts/verify-release.sh --check-manifest` (PASS).
  - `components/tycho-files/src/ops.rs` — verified `is_virtual_filesystem` additions (`fuse.portal`, `fuse.gvfsd-fuse`, `nfsd`), callers (`prioritize_mounts_for_ui`, `main.rs`, `tui.rs`), case-insensitivity, preservation of `fuse.sshfs`/`nfs`/`nfs4`/`cifs`/`zfs`/`virtiofs`/removable/`/` overlay mounts, absence of sensitive data, and executed `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (12 lib + 1 bin tests PASS).
- Traced user-reported `FAIL: mock-cli compositor did not record its PID` across `components/greeter/bin/tycho-greeter-verify.sh` and `components/greeter/bin/tycho-greeter-session`.

### What was not checked
- `docs/baselines/phase0-ram-vram.md` (excluded during blind pass as documentation; deferred to Contract pass).
- Full `scripts/verify-release.sh --check-scripts` / `--check-rust` across untouched components (the user already ran `cargo test` for `tycho-compositor` and `osd` and reported the `tycho-greeter-verify.sh` failure).
- Live Debian `/usr/bin/chromium` boot test on target hardware/VM.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **`STEP 5O` (`TASK-0159`, `BUG-0159`) — PASS:**
  - `components/tui-suite/config/chromium-wayland.sh` (`0644`, valid POSIX `sh`, `sh -n` and `sh -eu` under `/bin/dash` clean, exports exact 3 flags without clobbering unset/empty/existing `CHROMIUM_FLAGS`, zero bashisms/eval/python/hygiene hits).
  - `packaging/novos-manifest.toml` remaps `chromium-flags.conf -> /etc/tycho/chromium-flags.conf` and adds `chromium-wayland.sh -> /etc/chromium.d/tycho-wayland` (`0644`), zero duplicate targets (`scripts/verify-release.sh --check-manifest` exits `0`).
  - `components/tui-suite/bin/tycho-tui-suite-verify.sh` validates existence, `sh -n`, `eval`/`python`, hygiene, and `sh -eu` sourcing + child export propagation (`--self-test` exits `0`).
  - `components/tui-suite/README.md` documents both files and aligns `chromium-policy.json` to `/etc/chromium/policies/managed/tycho-policy.json`.
  - Scope lock respected (`components/tui-suite/config/chromium-flags.conf` was explicitly in `FORBIDDEN_SCOPE`).
- **`STEP 5P` (`TASK-0160`, `BUG-0160`) — PASS:**
  - `components/tycho-files/src/ops.rs` adds `"fuse.portal"`, `"fuse.gvfsd-fuse"`, and `"nfsd"` to `is_virtual_filesystem` (case-insensitive) while preserving `fuse.sshfs`, `fuseblk`, `cifs`, `nfs`, `nfs4`, `zfs`, `virtiofs`, removable mounts, and `/` `overlay`.
  - `tycho_files_virtual_fs_excludes_portal_gvfs_and_nfsd` verifies direct and end-to-end `parse_proc_mounts` -> `prioritize_mounts_for_ui` filtering; `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exit `0` (12 lib + 1 bin tests).
- **`STEP 5Q` (`TASK-0161`) — PASS:**
  - `docs/baselines/phase0-ram-vram.md` reconciles `## 1. Test Matrix` (`9483/0/856`, `9655/4/1192`, `cosmic-comp: 356 MiB`) and `## 3. Takeaways & Budget Thresholds` (`+208 MiB` / `~2.4x` compositor RSS delta; COSMIC Steam-open `+172 MiB RAM`, `+4 MiB swap`, `+336 MiB VRAM`, `+0 MiB compositor RSS`), removes all `TBD`/`Deferred (COSMIC laptop unavailable)` placeholders, and preserves `## 2. Capture Protocol` and `## 4. Raw Captures` verbatim. `scripts/measure-baseline.sh --self-test` exits `0` (11/11 checks).
- **`[USER] 5R` (`FEAT-0006`, `TASK-0003`) — BLOCKED ON PRE-EXISTING TEST RACE:**
  - Operator confirmed `(cd components/tycho-compositor && cargo test --all-features)` and `(cd components/osd && cargo test --all-features)` passed.
  - Operator hit `FAIL: mock-cli compositor did not record its PID` during `scripts/verify-release.sh --check-scripts` (`components/greeter/bin/tycho-greeter-verify.sh:289`, Independent Pass Finding #1). `v1.0.0-rc1` tag not yet cut (`git tag -l` empty).
- **Deferrals & amendments:** None in Phase 5B.1.

### Nebulous lifecycle stage & Rocket Bench check
- **Nebulous stage (`neb --root . stage --json`):** `active_phase = "post_production"`, matching `**Nebulous stage:** post_production` in `STEPPED_IMPLEMENTATION_PLAN.md` (`pre_production` 56/56, `production` 203/203, `post_production` 18/22, `backlog` 2/73).
- **Stage transition:** None proposed — stay in `post_production` until `[USER] 5R` completes and `v1.0.0-rc1` is tagged (`Phase 6` returns to `production` only after DE v1.0 is established and tagged).
- **Rocket Bench (`rktb --path . audit --strict`):** Exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`; `.rocket/` unchanged in Phase 5B.1).

### Independent finding origin mapping
- **Finding 1** (`components/greeter/bin/tycho-greeter-verify.sh:247-292`): origin = **`pre-existing`** (introduced in `STEP 3O` / `TASK-0086`).
- **Finding 2** (`components/tui-suite/config/chromium-flags.conf:4`): origin = **`plan`** (`STEP 5O` locked `chromium-flags.conf` read-only in `FORBIDDEN_SCOPE`).

## Finding Triage Cards

### Card 1 — `tycho-greeter-verify.sh` `mock_cli_comp` startup/SIGTERM race
- **Class:** `test defect` (`old bug`)
- **Origin:** `pre-existing`
- **Location:** `greeter` — `components/greeter/bin/tycho-greeter-verify.sh:247-292`
- **Impact:** Release-gate blocker (flaky verification failure) — directly failed `scripts/verify-release.sh --check-scripts` during `[USER] 5R` because `mock_session_cli` exits `1` before backgrounded `mock_cli_comp` writes `$mock_cli_comp_pid_file`, causing `tycho-greeter-session`'s `cleanup()` to `SIGTERM` `mock_cli_comp` before line 252 runs.
- **Fix sketch:** In `mock_session_cli` (`components/greeter/bin/tycho-greeter-verify.sh:260-265`), wait in a bounded poll loop (e.g., up to 2s in 10ms increments) until `$mock_cli_comp_pid_file` is non-empty (or the `--pid` process exits) before returning `exit 1`. Blast radius: 1 file (`components/greeter/bin/tycho-greeter-verify.sh`).
- **Recommended disposition:** **`[next-phase]`** (`post_production`, scope `greeter`, severity `medium`) — eliminates the flake blocking `[USER] 5R` before `v1.0.0-rc1`.

### Card 2 — Stale drop-in comment in `chromium-flags.conf`
- **Class:** `old bug`
- **Origin:** `plan`
- **Location:** `tui-suite` — `components/tui-suite/config/chromium-flags.conf:4`
- **Impact:** Comment-only / zero runtime impact (`components/tui-suite/README.md` and `config/chromium-wayland.sh` accurately document `/etc/tycho/chromium-flags.conf` and `/etc/chromium.d/tycho-wayland`).
- **Fix sketch:** Update line 4 comment to reference `/etc/tycho/chromium-flags.conf` and `config/chromium-wayland.sh`. Blast radius: 1 comment line in 1 file.
- **Recommended disposition:** **`[drop]`** — cosmetic comment drift with zero runtime impact; not worth tracker noise before `v1.0.0-rc1`.

## Handoff

- **Verdict:** Phase 5B.1 automated steps (`STEP 5O`, `STEP 5P`, `STEP 5Q`) **PASS**; operator release gate `[USER] 5R` **BLOCKED** on pre-existing `tycho-greeter-verify.sh` PID-recording race (`FAIL: mock-cli compositor did not record its PID`; `tycho-compositor` and `osd` `--all-features` tests passed; `v1.0.0-rc1` not yet tagged).
- **Nebulous stage:** `post_production` (unchanged; remain in `post_production` until `v1.0.0-rc1` is tagged).
- **Closed items:** `BUG-0159` (`STEP 5O`), `BUG-0160` (`STEP 5P`).
- **Open release items:** `FEAT-0006`, `TASK-0003` (`desktop`, carry to `[USER]` release gate after `BUG-0163`).
- **Filed (`next-phase`, `post_production`):**
  - `BUG-0163` (`medium`, `greeter`): `tycho-greeter-verify.sh` `mock_cli_comp` startup/`SIGTERM` race in test 5a (`components/greeter/bin/tycho-greeter-verify.sh:247-292`).
- **Filed (`backlog`):** None.
- **Deferred steps to re-split:** None.
- **Next action:** Plan a 1-step `Phase 5B.2` fixing `BUG-0163` in `components/greeter/bin/tycho-greeter-verify.sh` plus the `[USER]` `v1.0.0-rc1` final release gate (`scripts/verify-release.sh --check-manifest --check-scripts --check-rust`, `NovOS` validation, and `git tag -a v1.0.0-rc1`).
