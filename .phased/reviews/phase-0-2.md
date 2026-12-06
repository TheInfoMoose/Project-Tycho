# Phase 0 review (2)

- **Range:** `00db5a0bfd28ccec682b388afa8782e6bb699a6a..d45f3145aef72d1b1217c0504b80a1cf1a38868b` (`00db5a0..d45f314`)
- **Changed non-tracker files reviewed:** `scripts/measure-baseline.sh`, `docs/baselines/phase0-ram-vram.md`, `nebulous.component.toml`

## Independent pass

### Finding 1 — Missing 15-char Linux `comm` truncation for `cosmic-workspaces`
- **Location:** `scripts/measure-baseline.sh:141`
- **Class:** `new defect`
- **Trigger:** Running `scripts/measure-baseline.sh` on a Linux host (where `ps -o comm=` truncates process names to `TASK_COMM_LEN - 1 = 15` bytes) when `cosmic-workspaces` is the highest-RSS compositor/shell process, or passing `--ps-file` containing `143360 cosmic-workspac`.
- **Effect:** `select_top_compositor_shell` lists `cosmic-workspaces` (17 chars) without its 15-char Linux `comm` truncation `cosmic-workspac`, unlike the other three >15-char entries in the same allowlist (`tycho-compositor`/`tycho-composito`, `tycho-notifications`/`tycho-notificat`, `cosmic-notifications`/`cosmic-notifica`). As a result, `cosmic-workspac` is silently ignored and either a lower-RSS shell component (e.g., `cosmic-panel`) or `N/A (see top 10)` is reported in the `Top Compositor/Shell RSS` column. Reproduced directly with a synthetic `--ps-file` containing `143360 cosmic-workspac` and `51200 cosmic-panel`, which reported `cosmic-panel: 50 MiB`.

### Finding 2 — Test 9 only verifies `>>` append on a synthetic fixture, not real report section placement
- **Location:** `scripts/measure-baseline.sh:405-436`
- **Class:** `test defect`
- **Trigger:** Reverting the section reorder in `docs/baselines/phase0-ram-vram.md` (or adding any section after `## 4. Raw Captures`) while running `scripts/measure-baseline.sh --self-test`.
- **Effect:** Test 9 ("Appending via `--out` to a multi-section report places `### Capture:` under `## 4. Raw Captures`") writes its own hardcoded synthetic `multi_report` where `## 4. Raw Captures` is already at EOF, and `main()` unconditionally appends via `>> "$out_path"` (`scripts/measure-baseline.sh:531`). Because Test 9 neither checks the actual `docs/baselines/phase0-ram-vram.md` layout nor exercises heading-aware insertion, it passes even if the real baseline template places another section after `## 4. Raw Captures`.

### Traced and verified clean
- `scripts/measure-baseline.sh`: `bash -n` and `--self-test` (9/9) pass; `head -n 10` was replaced with `awk 'NR <= 10 ...'` avoiding SIGPIPE under `set -euo pipefail`; leading whitespace from `ps -o rss=,comm=`, empty `--ps-file` (`/dev/null`), missing/unreadable `--ps-file` (no `--out` side effect), mixed-case `comm` (`tolower`), and >10-process tables where the compositor is outside the top 10 RSS all work cleanly; Tests 1–4 assertions were preserved intact.
- `docs/baselines/phase0-ram-vram.md`: sections 3 and 4 reordered so `## 4. Raw Captures` is at EOF with a trailing newline; internal cross-references in step 5 match the new numbering; uses placeholder host/user (`test-host`, `testuser`).
- `nebulous.component.toml`: valid TOML; all three paths in `files` (`docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`) exist on disk.
- No sensitive data (real IPs, hostnames, emails, tokens, client names, internal paths) found in any changed file.

### Not checked in independent pass
- Live capture on a stock COSMIC desktop session or a `tycho-compositor` session (host environment here is sandboxed/sway without COSMIC or `tycho-compositor` running).
- Uncommitted working-tree changes under `.rocket/components/` (outside `00db5a0..d45f314`).
- `nebulous.component.toml` semantic alignment with planning docs or `.rocket/` manifests (deferred to post-seal contract pass).

<!-- SEALED: Independent pass locked -->

## Contract pass

- **Steps reviewed:** `STEP 0H` (`TASK-0036`, `d5882ae`, `Advances: BUG-0003`) and `STEP 0I` (`TASK-0037`, `f3b8037`, `Advances: BUG-0001, BUG-0002`) for Phase 0.1 ("Phase 0 Polish").
- **Contract & Behavior / Must still work compliance:**
  - `STEP 0H`: All contract requirements met. Root `nebulous.component.toml` `description` and `files` match `.rocket/components/desktop.toml` verbatim; all other fields and all 21 `components/*/nebulous.component.toml` files remain intact; `rktb --path . audit --strict` exits `0`.
  - `STEP 0I`: All contract requirements met. `docs/baselines/phase0-ram-vram.md` reorders Section 3 (`## 3. Takeaways & Budget Thresholds`) before Section 4 (`## 4. Raw Captures`) at EOF and updates Step 5 cross-references while preserving `## 1. Test Matrix` and all 4 profiles. `scripts/measure-baseline.sh` remains executable, zero-Python, `set -euo pipefail`, adds `--ps-file <path>` with missing/unreadable error handling (no `--out` side effect), scans the full user process table for the plan-specified compositor/shell allowlist, preserves `Top 10 user processes by RSS:`, and passes `--self-test` (9/9).
- **Unrequested changes:** `scripts/measure-baseline.sh:116` replaced `| head -n 10` with `| awk 'NR <= 10 ...'` in `format_top_processes`. This is a clean incidental improvement that eliminates `SIGPIPE` (exit 141) under `set -euo pipefail` on large process tables (verified with a 10,000-line `--ps-file`), resolving existing backlog item `BUG-0005`.
- **Validator deviations:** None. Both steps stayed strictly within `ALLOWED_FILES` and satisfied `[POST_GATE]`.
- **Deferrals & amendments:** None (`steps_passed_this_run = 2`, `steps_deferred_this_run = 0` in `.orrery/checkpoints/workflow_state.toml`).
- **Independent finding origins:**
  - **Finding 1 (`scripts/measure-baseline.sh:141` — missing `cosmic-workspac` 15-char truncation):** Origin **`plan`**. `STEP 0I` Contract & Behavior item 2 (`STEPPED_IMPLEMENTATION_PLAN.md:532`) explicitly listed `cosmic-workspaces` without its 15-char Linux `comm` truncation `cosmic-workspac` while listing truncated forms for the other three >15-char names (`tycho-composito`, `tycho-notificat`, `cosmic-notifica`). Retained as a genuine `new defect`.
  - **Finding 2 (`scripts/measure-baseline.sh:405-436` — Test 9 synthetic multi-section append check):** Origin **`plan`**. `STEP 0I` Contract & Behavior item 3 (`STEPPED_IMPLEMENTATION_PLAN.md:544`) specified testing `--out` against a synthetic copy matching `docs/baselines/phase0-ram-vram.md`, while `[POST_GATE]` (`STEPPED_IMPLEMENTATION_PLAN.md:559`) asserted the real file's section order. Retained as a `test defect` (`synthetic/test-only`).
- **Duplicate check (`.tracker/` read-only):** No existing `neb` item tracks Finding 1 or Finding 2. Existing backlog items `BUG-0004`, `BUG-0005`, `TASK-0034`, and `TASK-0035` remain in `backlog/desktop` (`BUG-0005` is now resolved by `STEP 0I`).
- **Pre-existing manual steps remaining:** `[USER] 0F` (`rktb push` + obsolete pre-pivot task retirement) and `[USER] 0G` (`TASK-0022` real-hardware captures) are still open for operator execution; uncommitted Rocketboard position/card edits in `.rocket/components/` are untouched.

## Finding Triage Cards

### F1 — `select_top_compositor_shell` omits 15-char Linux `comm` truncation `cosmic-workspac`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `desktop` — `scripts/measure-baseline.sh:141`
- **Impact:** Concrete runtime impact (low): on Linux, `ps -o comm=` truncates `cosmic-workspaces` (17 chars) to `cosmic-workspac`, so `select_top_compositor_shell` silently skips it. Low practical impact on stock COSMIC because `cosmic-comp` normally holds higher RSS than `cosmic-workspaces`, but fails if `cosmic-workspaces` is ever the largest matched shell process.
- **Fix sketch:** Auto-add `substr(names[i], 1, 15)` for every entry with `length(names[i]) > 15` inside the `BEGIN` loop of `select_top_compositor_shell` (or add `cosmic-workspac` to `names`) + add a `--self-test` case. Blast radius: `scripts/measure-baseline.sh` (1 file).
- **Recommended disposition:** **`[backlog]`** — Phase 0.1 is already the Phase 0 polish sub-phase, `cosmic-comp` still dominates stock COSMIC captures, and this low-severity edge case should not block Phase 1 or `[USER] 0G`.

### F2 — `--self-test` Test 9 verifies `>>` append on a synthetic copy rather than the real report template
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `desktop` — `scripts/measure-baseline.sh:405-436`
- **Impact:** `synthetic/test-only` — `docs/baselines/phase0-ram-vram.md` has the correct section order (verified by `[POST_GATE]` and direct inspection); `--self-test` is intentionally standalone/portable so it tests a synthetic fixture rather than coupling to repo paths.
- **Fix sketch:** Either keep `--self-test` standalone as designed, or optionally check `docs/baselines/phase0-ram-vram.md` section ordering when present alongside the script. Blast radius: `scripts/measure-baseline.sh` (1 file).
- **Recommended disposition:** **`[drop]`** — zero runtime impact, real file section order is verified in `[POST_GATE]`, and coupling `--self-test` to repo-relative doc paths adds fragility for negligible gain.

## Handoff

- **Verdict:** PASS — Phase 0.1 (`STEP 0H`, `STEP 0I`) met all contracts; zero regressions, zero deferrals.
- **Closed `neb` items:** `BUG-0001` (`f3b8037`), `BUG-0002` (`f3b8037`), `BUG-0003` (`d5882ae`), and incidental backlog fix `BUG-0005` (`f3b8037`).
- **Next-phase (`pre_production`) items filed:** None (0 pending active-phase bugs remain; ready for Phase 1 planning once operator manual steps complete).
- **Backlog (`backlog`) items filed:**
  - `BUG-0006` (`low`, `backlog/desktop`, `pending`): `scripts/measure-baseline.sh:141` omits 15-char Linux `comm` truncation `cosmic-workspac` for `cosmic-workspaces`.
- **Deferred steps to re-split:** None.
- **Operator manual steps & decisions before Phase 1 `phase-plan`:**
  - Run `[USER] 0F`: enable `active_adapters = ["nebulous"]`, run `rktb push`, retire obsolete pre-pivot tasks (`TASK-0002/0005/0006/0020/0026/0027`), and commit pending `.rocket/components/` edits if desired.
  - Run `[USER] 0G` (`TASK-0022`): capture real-hardware stock COSMIC vs. lean Wayland tiling RAM/VRAM baselines into `docs/baselines/phase0-ram-vram.md`.
  - Resolve Phase 1 Open Questions #1 (`tycho-tiler` ↔ `tycho-compositor` IPC vs. crate boundary) and #4–#6 (`TILER_SPEC.md` §8 tiebreaking/rounding/non-32:9 defaults).
