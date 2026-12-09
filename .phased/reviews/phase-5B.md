# Phase 5B review

**Range:** `74524b1eb69c25ac1cf3ca9298193944c832d748..dfe36e5313ba23c29fee3eba3a954615b81f19d1`

## Independent pass

### Findings

1. **`packaging/novos-manifest.toml:529-532` (`new defect`)** — `chromium-flags.conf` mapped verbatim to Debian's `/etc/chromium.d/tycho-wayland` shell drop-in path.
   - **Trigger:** NovOS installs `components/tui-suite/config/chromium-flags.conf` to `/etc/chromium.d/tycho-wayland` and a user launches Debian's `/usr/bin/chromium` wrapper.
   - **Effect:** Debian's `/usr/bin/chromium` sources `/etc/chromium.d/*` with POSIX `. "$f"` expecting shell statements such as `export CHROMIUM_FLAGS="$CHROMIUM_FLAGS ..."`. `components/tui-suite/config/chromium-flags.conf:9-11` contains raw flag lines (`--ozone-platform-hint=auto`, `--enable-features=...`, `--password-store=gnome-libsecret`), which `/bin/sh` attempts to execute as commands (`--ozone-platform-hint=auto: not found`), dropping the Wayland/PipeWire/keyring flags (and aborting launch under `set -e`).

2. **`components/tycho-files/src/ops.rs:973-981` (`regression`)** — Loosening `prioritize_mounts_for_ui` without adding `fuse.portal` / `fuse.gvfsd-fuse` / `nfsd` to `is_virtual_filesystem` leaks portal and kernel pseudo-mounts into the Mounts UI.
   - **Trigger:** Running `tycho-files` in a Wayland session with `xdg-desktop-portal` active (which Project-Tycho ships via `portals-polkit`), where `/proc/mounts` contains `portal /run/user/<uid>/doc fuse.portal ...` (or `nfsd /proc/fs/nfsd nfsd ...`).
   - **Effect:** At `<base>`, those entries were filtered out because `mount.device` did not start with `/dev/`. Now `!is_virtual_filesystem(&mount.fs_type)` returns `true` for `fuse.portal`, `fuse.gvfsd-fuse`, and `nfsd`, causing non-storage pseudo-mounts like `/run/user/<uid>/doc` to appear as `[fixed]` mounts in the UI.

3. **`scripts/verify-release.sh:26-33,435-436` (`new defect`)** — Relative `--manifest <path>` resolves against `$REPO_ROOT` instead of `$PWD`.
   - **Trigger:** Invoking `scripts/verify-release.sh --manifest ./custom.toml --check-manifest` from any working directory other than `$REPO_ROOT` (e.g., `cd packaging && ../scripts/verify-release.sh --manifest novos-manifest.toml --check-manifest` or from `/tmp`).
   - **Effect:** `resolve_manifest_path` unconditionally prepends `$REPO_ROOT/` to any non-absolute argument, failing with `FAIL: manifest file not found: <REPO_ROOT>/<relative-path>` instead of resolving caller-supplied relative paths against `$PWD` (only the default `packaging/novos-manifest.toml` should anchor to `$REPO_ROOT`).

4. **`scripts/verify-release.sh:70-97,142-156` (`new defect`)** — Manifest TOML path extractors silently ignore single-quoted TOML literal strings (`'...'`).
   - **Trigger:** A manifest uses valid TOML literal string syntax such as `source = '/etc/passwd'` or `manifest_path = '../bad/Cargo.toml'`.
   - **Effect:** `extract_all_path_fields` and `extract_section_field` only match double-quoted `"[^"]*"` values, silently skipping single-quoted path entries instead of rejecting unsafe or missing paths.

### What was traced and verified
- Read full diffs of all 7 changed code/packaging/script/doc files in `<base>..HEAD`: `components/tycho-files/src/fs_core.rs`, `components/tycho-files/src/ops.rs`, `components/tycho-files/src/tui.rs`, `packaging/novos-manifest.toml`, `scripts/measure-baseline.sh`, `scripts/verify-release.sh`, and `README.md`.
- Verified `tycho-files` preview-error reindex termination path (`index_miller_columns` -> `apply_snapshot` -> `refresh_preview` -> `take_needs_reindex`), including narrow-width error rendering and Unix `0o000` test coverage; ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` in `components/tycho-files` (all 12 tests passed).
- Verified `scripts/measure-baseline.sh` meminfo validation (`parse_meminfo_required_kib`, octal-safe `10#` guard, `--out` untouched on failure) and ran `bash -n` + `scripts/measure-baseline.sh --self-test` (11/11 passed).
- Verified `packaging/novos-manifest.toml` parses cleanly as TOML, matches all 13 `components/*/Cargo.toml` package names, binary targets, and feature flags, covers all 52 component assets and 12 component `*-verify.sh` scripts with zero duplicate targets, and passed `scripts/verify-release.sh --self-test` (6/6 passed).
- Checked diffs for sensitive data (internal paths, real IPs, usernames, credentials): none found (hardcoded `/srv/devshare/Project-Tycho` in `README.md` was replaced with `.`, and `ops.rs` tests use RFC 5737 `192.0.2.10` and `testuser@example.com`).

### What was not checked
- Did not run `scripts/verify-release.sh --check-rust` across the 12 unmodified Rust crates (only ran Rust gates on `components/tycho-files`).
- Did not build `tycho-compositor` with `release_features = ["drm-kms", "xwayland"]` or cross-compile for `arm64`, and did not install `packaging/novos-manifest.toml` into a live Debian/NovOS rootfs or VM.
- Did not inspect uncommitted working-tree edits in `.rocket/`, `.tracker/`, or `docs/baselines/phase0-ram-vram.md` (deferred to post-seal contract pass).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract check
- **STEP 5J (`TASK-0155`, advances `BUG-0154`, `BUG-0155`):** All `Contract & Behavior`, `Must still work`, and `Tests` requirements met (`MillerSnapshot.preview_error`, `FilesApp::refresh_preview`, `prioritize_mounts_for_ui`, both unit tests green). However, loosening `prioritize_mounts_for_ui` as specified in Contract item 3 without expanding `is_virtual_filesystem()` introduced **Finding #2** (`fuse.portal`/`fuse.gvfsd-fuse`/`nfsd` regression in live Wayland sessions).
- **STEP 5K (`TASK-0156`, advances `TASK-0034`):** All 5 retired `.md` files removed, all 8 empty active `.md` cards populated, all 17 existing active `.md` cards updated (`25` `.toml` = `25` non-empty `.md`), all contain `## Scope` and `## Connections`, zero retired/placeholder tokens, zero sensitive data.
- **STEP 5L (`TASK-0157`, advances `TASK-0035`, `TASK-0045`, `TASK-0023`, `TASK-0024`):** `scripts/measure-baseline.sh` rejects missing/malformed `--meminfo` without touching `--out` and passes 11/11 `--self-test` checks; `README.md` removes `/srv/devshare/Project-Tycho`, documents all 24 active components + `packaging/novos-manifest.toml`, and adds `## Resolved Architecture Research` (`TASK-0023`, `TASK-0024`).
- **STEP 5M (`TASK-0158`, advances `FEAT-0006`, `TASK-0003`):** `packaging/novos-manifest.toml` covers all 13 Rust crates (14 binaries), 52 install files, and 13 verify scripts, and `scripts/verify-release.sh` passes `--self-test` (6/6) with zero Python / zero `eval`. However, **Finding #1** (verbatim `chromium-flags.conf` -> `/etc/chromium.d/tycho-wayland`), **Finding #3** (relative `--manifest` resolution), and **Finding #4** (single-quoted TOML literal string gap) were missed by the validator.
- **`[USER] 5N` (uncommitted working-tree state):**
  - `rktb --path . push` was run in the working tree, creating `FEAT-0029` (`network`), `FEAT-0030` (`sharing`), and `FEAT-0031` (`tycho-files`) in `.tracker/phases/post_production/` and updating `.rocket/components/{network,sharing,tycho-files}.toml`.
  - Raw COSMIC captures (`cosmic-steam-closed`, `cosmic-steam-open`) were appended to `docs/baselines/phase0-ram-vram.md` (uncommitted); `## 1. Test Matrix` and `## 3. Takeaways & Budget Thresholds` still read `TBD / Deferred`.
  - `v1.0.0-rc1` tag has not yet been created (`git tag -l` is empty).
- **Deferrals & Amendments:** None during Phase 5B.

### Nebulous lifecycle stage check
- Active stage in `.tracker/project.toml`: `post_production` (matches `**Nebulous stage:** post_production` in `STEPPED_IMPLEMENTATION_PLAN.md`).
- Stage counts: `pre_production` (`56` closed), `production` (`203` closed), `post_production` (`4` closed, `8` open, `5` pending), `backlog` (`69` pending, `2` closed).
- `### Future phases` specifies re-opening `production` (Phase 6) only **after** Phase 5B DE v1.0 is established, tagged, and stable. **Recommendation: stay in `post_production`** (no stage transition proposed).

### Rocket Bench hierarchy check
- Ran `rktb --path . audit --strict`: exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Finding origins
- **Finding #1** (`packaging/novos-manifest.toml:529-532`): **`coder`** — `components/tui-suite/config/chromium-flags.conf:4` explicitly noted `/etc/chromium.d/tycho-wayland (append flags to CHROMIUM_FLAGS)`, not verbatim bare CLI lines.
- **Finding #2** (`components/tycho-files/src/ops.rs:973-981`): **`plan`** — STEP 5J Contract item 3 specified `!is_virtual_filesystem(&mount.fs_type)` without adding `fuse.portal`/`fuse.gvfsd-fuse`/`nfsd` to `is_virtual_filesystem()`.
- **Finding #3** (`scripts/verify-release.sh:26-33,435-436`): **`coder`**.
- **Finding #4** (`scripts/verify-release.sh:70-97,142-156`): **`coder`**.

## Finding Triage Cards (Pre-filing — zero `neb` mutations applied)

### Card 1 — Debian `/etc/chromium.d/tycho-wayland` mapped verbatim to bare-flag `chromium-flags.conf`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tui-suite` / `desktop` (`packaging/novos-manifest.toml:529-532`, `components/tui-suite/config/chromium-flags.conf:1-11`)
- **Impact:** Concrete runtime defect — Debian's `/usr/bin/chromium` sources `/etc/chromium.d/*` with POSIX `.`, so raw `--ozone-platform-hint=auto` lines fail as shell commands, dropping Wayland/PipeWire/keyring flags (or aborting browser startup under `set -e`).
- **Fix sketch:** Ship a shell drop-in (`export CHROMIUM_FLAGS="${CHROMIUM_FLAGS:-} ..."`) for `/etc/chromium.d/tycho-wayland` (or remap `chromium-flags.conf` to `/etc/tycho/chromium-flags.conf` and add a separate `/etc/chromium.d/tycho-wayland` drop-in); blast radius: 2–3 files (`components/tui-suite/config/`, `components/tui-suite/bin/tycho-tui-suite-verify.sh`, `packaging/novos-manifest.toml`).
- **Recommended disposition:** `[next-phase]` (`post_production`, scope `tui-suite`, severity `medium`) — breaks v1.0 `NovOS` Debian Chromium integration ahead of `v1.0.0-rc1`.

### Card 2 — `tycho-files` `prioritize_mounts_for_ui` leaks `fuse.portal`, `fuse.gvfsd-fuse`, and `nfsd` pseudo-mounts
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `tycho-files` (`components/tycho-files/src/ops.rs:942-981`)
- **Impact:** Concrete runtime impact — every live Project-Tycho Wayland session runs `xdg-desktop-portal` (`portals-polkit`), mounting `portal /run/user/<uid>/doc fuse.portal`, which now leaks into the Mounts UI as a `[fixed]` mount (previously excluded).
- **Fix sketch:** Add `"fuse.portal" | "fuse.gvfsd-fuse" | "nfsd"` to `is_virtual_filesystem()` and extend the unit test in `components/tycho-files/src/ops.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (`post_production`, scope `tycho-files`, severity `medium`) — live-session regression from Phase 5B; trivial 1-file fix alongside Card 1.

### Card 3 — `scripts/verify-release.sh` anchors explicit relative `--manifest` paths to `$REPO_ROOT` instead of `$PWD`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `desktop` (`scripts/verify-release.sh:26-33,380,435-436`)
- **Impact:** Concrete CLI defect when invoking `--manifest <relative-path>` from a directory other than `$REPO_ROOT`; default invocation and absolute paths work.
- **Fix sketch:** Track `manifest_explicit=1` in arg parsing and anchor only the default `packaging/novos-manifest.toml` to `$REPO_ROOT` (1 file).
- **Recommended disposition:** `[backlog]` (`backlog`, scope `desktop`, severity `low`) — low-severity non-regression.

### Card 4 — `scripts/verify-release.sh` TOML path extractors ignore single-quoted literal strings
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `desktop` (`scripts/verify-release.sh:70-97,142-156`)
- **Impact:** Low / synthetic edge case — `packaging/novos-manifest.toml` uses double quotes throughout, so live manifest validation is unaffected, but a hand-edited manifest using single-quoted TOML literal strings (`'...'`) bypasses path safety checks.
- **Fix sketch:** Accept both `"[^"]*"` and `'[^']*'` in `extract_section_field` and `extract_all_path_fields` (1 file).
- **Recommended disposition:** `[backlog]` (`backlog`, scope `desktop`, severity `low`) — low-severity non-regression.

## Handoff

- **Verdict:** PASS WITH 2 PRE-RELEASE DEFECTS (`STEP 5J`–`5M` green; `rktb audit --strict` clean; zero deferrals/amendments).
- **Nebulous stage:** `post_production` (no stage transition — stay in `post_production` until `v1.0.0-rc1` is tagged and stable).
- **Filed `next-phase` (`post_production`, `pending`):**
  - `BUG-0159` (`tui-suite`, `medium`): `packaging/novos-manifest.toml:529-532` maps bare-flag `chromium-flags.conf` verbatim to Debian's `/etc/chromium.d/tycho-wayland` shell drop-in; ship a shell `CHROMIUM_FLAGS` drop-in (and remap `chromium-flags.conf`).
  - `BUG-0160` (`tycho-files`, `medium`): `prioritize_mounts_for_ui` regression leaks `fuse.portal` (`/run/user/<uid>/doc`), `fuse.gvfsd-fuse`, and `nfsd` into the Mounts UI; add them to `is_virtual_filesystem()`.
- **Filed `backlog` (`backlog`, `pending`):**
  - `BUG-0161` (`desktop`, `low`): `scripts/verify-release.sh` anchors explicit relative `--manifest` paths to `$REPO_ROOT` instead of `$PWD`.
  - `BUG-0162` (`desktop`, `low`): `scripts/verify-release.sh` TOML path extractors ignore single-quoted literal strings (`'...'`).
- **Closed in `post_production`:** `BUG-0154`, `BUG-0155`, `TASK-0034`, `TASK-0035`, `TASK-0045`, `TASK-0023`, `TASK-0024`, `TASK-0022` (raw COSMIC captures committed), `FEAT-0029`, `FEAT-0030`, `FEAT-0031`.
- **Held open in `post_production`:** `FEAT-0006`, `TASK-0003` (close after `Phase 5B.1` resolves `BUG-0159`/`BUG-0160` and operator cuts `v1.0.0-rc1`).
- **Deferred steps to re-split:** None.
- **Next `phase-plan` focus (`Phase 5B.1`):** 1–2 small steps to fix `BUG-0159` and `BUG-0160` (optionally updating `docs/baselines/phase0-ram-vram.md` matrix/takeaways from the committed COSMIC raw captures), then operator full `--check-rust` + `v1.0.0-rc1` tag.
