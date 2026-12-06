# Phase 0 review

- **Range:** `8a3e2c76..2a72021d` (`8a3e2c76eb20ff0ca2c1e01900b26188f3d1ca7e..2a72021d399a88f8a4084dd4d1a4c40506b11271`)

## Independent pass

### F1 — `--out docs/baselines/phase0-ram-vram.md` appends captures under Section 4 instead of Section 3 (`new defect`)
- **Location:** `docs/baselines/phase0-ram-vram.md:46-54` and `scripts/measure-baseline.sh:331-332`
- **Trigger:** Operator runs any of the documented capture commands (`scripts/measure-baseline.sh --label <profile> --out docs/baselines/phase0-ram-vram.md`).
- **Effect:** `scripts/measure-baseline.sh:332` unconditionally appends to EOF (`>> "$out_path"`), while `docs/baselines/phase0-ram-vram.md:48` tells the operator that captures append under `## 3. Raw Captures` even though `## 4. Takeaways & Budget Thresholds` follows at line 50. Every captured `### Capture: ...` block lands inside Section 4 instead of Section 3, leaving `## 3. Raw Captures` permanently empty.

### F2 — `Top Compositor/Shell RSS` table column records arbitrary top-RSS user process instead of compositor/shell (`new defect`)
- **Location:** `scripts/measure-baseline.sh:148-153,166-168`
- **Trigger:** Running `scripts/measure-baseline.sh --label <profile>` in any session where a non-compositor process (e.g., `steam`, `steamwebhelper`, browser, editor, or test runner) has higher RSS than the compositor/shell.
- **Effect:** `top_one` is blindly taken as line 1 of all user processes sorted by RSS (`collect_top_processes`), so the `Top Compositor/Shell RSS` column records unrelated processes (e.g., `exe: 114 MiB` on a live check, or `steamwebhelper` during `*-steam-open`), corrupting the comparison metric the column claims to report.

### F3 — Root `nebulous.component.toml` drifted from `.rocket/components/desktop.toml` (`regression`)
- **Location:** `nebulous.component.toml:5,12-15` vs. `.rocket/components/desktop.toml:4,11-15`
- **Trigger:** Comparing `.rocket/components/<id>.toml` against its paired `<relative_path>/nebulous.component.toml` for `id = "desktop"` (`relative_path = "."`).
- **Effect:** `.rocket/components/desktop.toml` was updated to the custom Smithay `tycho-compositor` / GTK 4 / `greetd`+`ReGreet` architecture and added `"docs/DE_ARCHITECTURE.md"` to `files`, whereas `nebulous.component.toml` still carries the retired `"Umbrella TUI desktop architecture ... swappable compositor adapters"` description and omits `"docs/DE_ARCHITECTURE.md"`. All other 21 components match across both manifests.

### F4 — `.rocket/components/*.md` cards left orphaned, missing, and stale after component refactor (`regression`)
- **Location:** `.rocket/components/*.md` (21 files: 5 orphaned, 5 missing, 11 stale)
- **Trigger:** Inspecting `.rocket/components/*.md` alongside `.rocket/components/*.toml`.
- **Effect:**
  - 5 retired components still have orphaned `.md` files (`cosmic-adapter.md`, `osd-notifications.md`, `panel-host.md`, `river-adapter.md`, `system-tray.md`).
  - 5 newly added components have no `.rocket/components/<id>.md` file (`audio-media`, `greeter`, `notifications`, `osd`, `tycho-compositor`).
  - 11 active component `.md` files (`bar.md`, `desktop-compat.md`, `desktop.md`, `display-wallpaper.md`, `input-config.md`, `launcher.md`, `power-session.md`, `removable-media.md`, `session-entry.md`, `tycho-control.md`, `tycho-tiler.md`) still describe the retired `river-adapter`/`cosmic-adapter`/`panel-host`/`Spike S1`/`Spike S4`/`ratatui`-bar/`osd-notifications` design, contradicting their paired `.toml` files.

### F5 — `scripts/measure-baseline.sh` silently accepts malformed/incomplete `--meminfo` and prints `N/A MiB` (`new defect`)
- **Location:** `scripts/measure-baseline.sh:22-26,133-143,164`
- **Trigger:** (a) Passing an empty or malformed `--meminfo` file or one missing `MemAvailable`; (b) running on a host/fixture where VRAM is unavailable (`N/A`).
- **Effect:** (a) `parse_meminfo_field_kib` returns `0` when a key is absent, so missing `MemAvailable` silently reports 100% RAM used (`MemTotal`) and an empty file silently reports `RAM Used: 0 MiB` with exit code `0`; (b) line 164 emits `- **VRAM Used:** N/A MiB` (unit suffix appended to `N/A`).

### F6 — `collect_top_processes` triggers `SIGPIPE` (`141`) under `pipefail` on large process tables (`new defect`)
- **Location:** `scripts/measure-baseline.sh:100-111,149,329`
- **Trigger:** Running `collect_top_processes` when `ps` outputs more than the pipe buffer (~4000+ lines), e.g., when invoked directly or under `BASHOPTS=inherit_errexit`.
- **Effect:** `sort -k1,1nr | head -n 10` exits with `PIPESTATUS=0 0 141 0 0` under `set -o pipefail`. Today it only avoids aborting because `report="$(capture_report ...)"` (line 329) implicitly clears `errexit` inside Bash command substitutions unless `inherit_errexit` is set; using `awk` to cap at 10 lines or draining stdin avoids the `SIGPIPE` hazard completely.

### F7 — `--self-test` misses append-to-report, meminfo error paths, and `Top Compositor/Shell RSS` semantics (`test defect`)
- **Location:** `scripts/measure-baseline.sh:175-252`
- **Trigger:** Running `scripts/measure-baseline.sh --self-test`.
- **Effect:** `--self-test` checks 4 happy/CLI-error cases (fresh `--out` file math, missing `--vram-file` table row, missing `--label`, unknown flag) and passes even with F1, F2, F5, and F6 present. It never tests appending to an existing multi-section report, unreadable/malformed `--meminfo`, non-numeric `--vram-file`, or multi-GPU/nvidia-smi VRAM aggregation.

### What was traced & what was not checked
- **Traced:** Full diff (`8a3e2c76..2a72021d`) across all 61 non-plan/non-tracker/non-orrery/non-phased files; manifest field parity across all 22 components; `.rocket/project.toml` grid bounds (`8x6`), position collisions, and connection graph integrity; retired-term scan; sensitive-data scan; `rktb audit --strict` (exited `0`, warnings only for unpushed features / unlinked tasks on the 5 new components); `bash -n`, `--self-test`, live host capture, and edge-case probes against `scripts/measure-baseline.sh`.
- **Not checked:** NVIDIA `nvidia-smi` runtime path (no `nvidia-smi` GPU hardware in sandbox); multi-arch (`arm64`) execution; real stock-COSMIC vs. lean-Wayland host RAM/VRAM measurements (operator hardware domain); Rust code compilation/tests (no Rust source files or `Cargo.toml` exist yet in Phase 0).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 0B (`TASK-0028`, commit `67394b9`):** All 15 files in `ALLOWED_FILES` created and match contract (`id`, `name`, `kind`, `component_type`, `relative_path`, non-colliding `[position]`, `tech_stack`, `tags`, `files`, `flags`, `[[features]]` with `pushed = false`, README boundaries). `rktb --path . audit --strict` passes.
- **STEP 0C (`TASK-0029`, commit `d3f9283`):** All 11 files in `ALLOWED_FILES` updated per D1–D6 with existing `[position]` and `[[external_tasks]]` intact. Root `nebulous.component.toml` drifted (F3) because the step plan explicitly restricted `desktop` to `.rocket/components/desktop.toml` only and omitted `nebulous.component.toml` from `ALLOWED_FILES`.
- **STEP 0D (`TASK-0030`, commit `a5a1afb`):** All 11 retained plumbing/session manifests updated, all 5 retired `.rocket/components/*.toml` and `components/*/nebulous.component.toml` (and directories) deleted, and all 44 `.rocket/project.toml` edges match the contract exactly (0 missing, 0 extra). `active_adapters = []` preserved as specified until `[USER] 0F`.
- **STEP 0E (`TASK-0031`, commit `9bd0910`):** Both files in `ALLOWED_FILES` created, executable `100755`, zero Python, `--self-test` passes, `docs/baselines/phase0-ram-vram.md` contains all mandated sections. However, literal adherence to the plan's section order (`## 3. Raw Captures` before `## 4. Takeaways & Budget Thresholds`) combined with EOF `>>` append created F1, and coder implementation introduced F2, F5, F6, and F7 which the `POST_GATE` checks did not catch.
- **Manual Phase 0 steps still open (expected):**
  - **`[USER] 0F`:** Enable `active_adapters = ["nebulous"]`, run `rktb --path /srv/devshare/Project-Tycho push`, and retire obsolete pre-pivot tasks (`TASK-0002`, `TASK-0005`, `TASK-0006`, `TASK-0020`, `TASK-0026`, `TASK-0027`). Per `STEPPED_IMPLEMENTATION_PLAN.md:431`, this may be executed by `phase-review` after operator approval.
  - **`[USER] 0G`:** Operator real-hardware RAM/VRAM baseline capture (`TASK-0022`). Remains `open` pending operator hardware runs.

### Unrequested changes, deferrals & amendments
- **Unrequested changes:** None. Every automated step stayed strictly inside `ALLOWED_FILES`.
- **Deferrals (`.phased/deferred/0B.md`, `0C.md`, `0D.md`):** Initial runs of `STEP 0B`/`0C` deferred because `[POST_GATE]` hardcoded `/srv/devshare/Project-Tycho` and `rktb` was absent in the worker container; `STEP 0D` deferred on `PRE_GATE` awaiting `STEP 0B`. All three succeeded after restaging (`Restaged: 1`).
- **Amendment (`d556e09`):** `phase-issue` updated `STEPPED_IMPLEMENTATION_PLAN.md` and `.orrery/skills/repo-rules.md` to container-portable `--path .` / `--root .` and restaged `STEP 0B–0D`. **Recommendation:** **Ratify** `d556e09`.
- **Side-finding tracker items (`TASK-0032`, `TASK-0033`):** Both `pending`/`high` items in `pre_production/desktop` were filed by Neon during the deferred `STEP 0B`/`0C` attempts for the `rktb`/container-path gap resolved by `d556e09` (and `TASK-0033` duplicates `TASK-0032`). Propose closing both upon approval (or keeping one if worker container image provisioning still needs a follow-up).

### Independent findings — origin mapping
| ID | Class | Origin | Summary |
|---|---|---|---|
| **F1** | `new defect` | `plan` | `--out docs/baselines/phase0-ram-vram.md` appends under Section 4 instead of Section 3 (`plan` required Section 3 before Section 4 + EOF `>>` append). |
| **F2** | `new defect` | `coder` | `Top Compositor/Shell RSS` column records #1 arbitrary user process (`top_one`) instead of compositor/shell RSS. |
| **F3** | `regression` | `plan` | Root `nebulous.component.toml` left stale (`STEP 0C` omitted it from `ALLOWED_FILES`). |
| **F4** | `regression` | `plan` | `.rocket/components/*.md` left with 5 orphaned retired files, 5 missing new files, and 11 stale active files (`STEP 0B–0D` omitted `.md` cards from `ALLOWED_FILES`). |
| **F5** | `new defect` | `coder` | `parse_meminfo_field_kib` silently returns `0` on missing/empty meminfo fields; bullet prints `N/A MiB` when VRAM is `N/A`. |
| **F6** | `new defect` | `coder` | `collect_top_processes` `sort \| head -n 10` exits `141` (`SIGPIPE`) under `pipefail` on >4000-line `ps` output (masked today only because Bash disables `errexit` inside `$(...)`). |
| **F7** | `test defect` | `coder` | `--self-test` omits append-to-existing-report, compositor/shell RSS, malformed `--meminfo`, and `N/A` bullet checks. |

*(No independent findings withdrawn or downgraded.)*

## Finding Triage Cards

### Card F1 — Baseline `--out` appends captures under Section 4 instead of Section 3
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `desktop` — `docs/baselines/phase0-ram-vram.md:46-54`, `scripts/measure-baseline.sh:331-332`
- **Impact:** Concrete runtime/operator workflow defect — every documented `[USER] 0G` capture command appends `### Capture:` blocks inside `## 4. Takeaways & Budget Thresholds`, leaving `## 3. Raw Captures` permanently empty.
- **Fix sketch:** Reorder `docs/baselines/phase0-ram-vram.md` so `## 3. Takeaways & Budget Thresholds` precedes `## 4. Raw Captures` (making Raw Captures the final EOF-appendable section), or insert before `## 4.` in `scripts/measure-baseline.sh`. Blast radius: 1–2 files (`docs/baselines/phase0-ram-vram.md`, optionally `scripts/measure-baseline.sh`).
- **Recommended disposition:** `next-phase` — directly impacts `[USER] 0G` (`TASK-0022`) baseline captures.

### Card F2 — `Top Compositor/Shell RSS` column records arbitrary highest-RSS process
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `desktop` — `scripts/measure-baseline.sh:148-153,166-168`
- **Impact:** Concrete runtime data-accuracy defect — during `*-steam-open` captures (`TASK-0022`), `steam`/`steamwebhelper` (or any browser/editor) overrides the `Top Compositor/Shell RSS` column, invalidating compositor/shell comparison rows.
- **Fix sketch:** Filter compositor/shell process names (`cosmic-comp`, `cosmic-panel`, `tycho-compositor`, `sway`, `river`, `Hyprland`, `waybar`, `mako`, `swaync`) for that cell with `N/A (see top 10)` fallback (or relabel the column to `Top User Process RSS` if generic top-1 is intended). Blast radius: 1–2 files (`scripts/measure-baseline.sh`, `docs/baselines/phase0-ram-vram.md`).
- **Recommended disposition:** `next-phase` — directly impacts `[USER] 0G` (`TASK-0022`) baseline accuracy and pairs cleanly with F1.

### Card F3 — Root `nebulous.component.toml` drifted from `.rocket/components/desktop.toml`
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `desktop` — `nebulous.component.toml:5,12-15`
- **Impact:** Concrete metadata drift — root `desktop` manifest still references retired swappable compositor adapters and omits `docs/DE_ARCHITECTURE.md`, diverging from `.rocket/components/desktop.toml`.
- **Fix sketch:** Update `description` and `files` in root `nebulous.component.toml` to match `.rocket/components/desktop.toml`. Blast radius: 1 file (`nebulous.component.toml`).
- **Recommended disposition:** `next-phase` — 1-file fix to keep `.rocket/` and `nebulous.component.toml` 100% synchronized across all 22 components before Phase 1.

### Card F4 — `.rocket/components/*.md` cards orphaned, missing, and stale
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `desktop` — `.rocket/components/*.md` (5 orphaned, 5 missing, 11 stale)
- **Impact:** Concrete board/documentation drift — Rocket Bench component markdown cards contradict `.rocket/components/*.toml` and still describe retired `river-adapter`, `cosmic-adapter`, `panel-host`, `osd-notifications`, `system-tray`, `Spike S1`, and `Spike S4`; does not break `rktb audit --strict`.
- **Fix sketch:** Delete the 5 orphaned `.md` files, add 5 `.md` cards for `tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`, and update the 11 stale `.md` cards to D1–D6. Blast radius: 21 files under `.rocket/components/*.md`.
- **Recommended disposition:** `backlog` — non-blocking for Phase 1 `tycho-tiler` / `tycho-compositor` implementation (can be promoted to `next-phase` if full `.rocket/` doc hygiene is desired now).

### Card F5 — Silent `0` on missing/empty `--meminfo` fields and `N/A MiB` bullet formatting
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `desktop` — `scripts/measure-baseline.sh:22-26,133-143,164`
- **Impact:** Concrete edge-case defect — malformed or partial `--meminfo` exits `0` with bogus `0 MiB` or `100% RAM Used`; line 164 prints `- **VRAM Used:** N/A MiB` when VRAM is unavailable.
- **Fix sketch:** Validate that `MemTotal` and `MemAvailable` exist and are numeric (exit non-zero otherwise), and omit ` MiB` on line 164 when `vram_used_mib == "N/A"`. Blast radius: 1 file (`scripts/measure-baseline.sh`).
- **Recommended disposition:** `backlog` — low real-host likelihood on Linux `/proc/meminfo` (easy to fold into F1/F2 if desired).

### Card F6 — `collect_top_processes` `sort | head` triggers `SIGPIPE` (`141`) under `pipefail`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `desktop` — `scripts/measure-baseline.sh:100-111,149,329`
- **Impact:** Latent runtime hazard (`141`) on >~4000-line `ps` output when `inherit_errexit` is active (masked today only because Bash clears `errexit` inside `report="$(capture_report ...)"`).
- **Fix sketch:** Replace `| head -n 10 | awk '{ ... }'` with `| awk 'NR <= 10 { ... }'` so `awk` drains stdin without sending `SIGPIPE` to `sort`. Blast radius: 1 file (`scripts/measure-baseline.sh`).
- **Recommended disposition:** `backlog` — latent/synthetic at typical desktop process counts (trivial 1-line fix if folded into F1/F2).

### Card F7 — `--self-test` misses append-to-report, compositor RSS, and meminfo error coverage
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `desktop` — `scripts/measure-baseline.sh:175-252`
- **Impact:** `synthetic/test-only` — current 4 checks pass even with F1, F2, F5, and F6 present.
- **Fix sketch:** Add self-test assertions for appending into a multi-section Markdown file, compositor/shell RSS selection, malformed `--meminfo` non-zero exit, and `N/A` bullet formatting. Blast radius: 1 file (`scripts/measure-baseline.sh`).
- **Recommended disposition:** `backlog` — test hardening (naturally folds into F1/F2 if those are scheduled in `next-phase`).

## Handoff

- **Verdict:** PASS WITH FINDINGS (Phase 0 `8a3e2c76..2a72021d`; `STEP 0B–0E` complete; ratify `d556e09`).
- **Next-phase (`pre_production/desktop`, `pending` — 3 items):**
  - `BUG-0001` (`medium`, F1): Fix `docs/baselines/phase0-ram-vram.md` / `scripts/measure-baseline.sh` `--out` appending under Section 4 instead of Section 3.
  - `BUG-0002` (`medium`, F2): Fix `Top Compositor/Shell RSS` column recording arbitrary top-RSS user process instead of compositor/shell RSS.
  - `BUG-0003` (`medium`, F3): Sync root `nebulous.component.toml` (`description`, `files`) to `.rocket/components/desktop.toml`.
- **Backlog (`backlog/desktop`, `pending` — 4 items):**
  - `TASK-0034` (`low`, F4): Reconcile `.rocket/components/*.md` cards (5 orphaned, 5 missing, 11 stale).
  - `BUG-0004` (`low`, F5): Validate missing `MemTotal`/`MemAvailable` and omit ` MiB` on `N/A` VRAM bullet.
  - `BUG-0005` (`low`, F6): Avoid `sort | head` `SIGPIPE` (`141`) in `collect_top_processes` under `pipefail`.
  - `TASK-0035` (`low`, F7): Extend `scripts/measure-baseline.sh --self-test` coverage.
- **Closed during review:** `TASK-0032`, `TASK-0033` (resolved by `d556e09`).
- **Deferred steps to re-split:** None (`STEP 0B–0D` succeeded after `d556e09` restage).
- **Operator actions & decisions before Phase 1:**
  - Execute `[USER] 0F` (`active_adapters = ["nebulous"]`, `rktb push`, retire `TASK-0002/0005/0006/0020/0026/0027`).
  - Execute `[USER] 0G` (`TASK-0022` real-hardware COSMIC vs. lean Wayland captures after `BUG-0001`/`BUG-0002`).
  - Resolve Phase 1 Open Questions #1 (`tycho-tiler` ↔ `tycho-compositor` IPC vs. crate boundary) and #4–#6 (`TILER_SPEC.md` §8 tiebreaking/rounding/non-32:9 defaults).
