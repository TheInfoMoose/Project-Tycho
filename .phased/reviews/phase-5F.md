# Phase 5F review

- **Range:** `574559e0627f8677b3a4212d2b2992cf551e4e64..eb99b1691108053d82b17b2fff83c5f0d905e008`

## Independent pass

Traced all 27 changed files in full across `components/bar`, `components/launcher`, `components/notifications`, `components/osd` (both `gtk4-ui` and `rust-ui` backends), and `components/power-session`, and ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` across all 5 components (including `--no-default-features`, `--features rust-ui`, and `--all-features` variants where applicable — all passed with 0 warnings/failures). Sensitive-data scan across all diff hunks returned clean.

### Findings

1. **`components/notifications/src/ui.rs:157-205` (and `components/notifications/src/lib.rs:296`) — Missing absolute `image-path` blocks fallback to `app_icon` (`new defect`)**
   - **Trigger:** A notification carries an `image-path` hint pointing to a nonexistent absolute file path (e.g., `file:///tmp/deleted-avatar.png` or `/tmp/missing.png`) alongside a valid `app_icon` (e.g., `"dialog-information"`).
   - **Effect:** `resolve_notification_icon` (`ui.rs:157-168`) falls through to `Some(NotificationIconSource::ThemeName(trimmed))` whenever `path.is_absolute() && !path.is_file()`. Because it returns `Some(...)`, `resolve_notification_icon_for_record` (`ui.rs:194-205`) returns `ThemeName("/tmp/missing.png")` instead of `None` and never falls back to `record.app_icon`, causing GTK to resolve a literal filesystem path as an icon-theme name and display a missing-icon placeholder. Additionally, `parse_image_path_hint` (`lib.rs:296`) and `resolve_notification_icon_for_record` (`ui.rs:197`) only strip `file://` (leaving `localhost/...` on RFC 8089 `file://localhost/path` URIs), and `resolve_notification_icon_for_record` does not percent-decode `file://` URIs when `NotificationRecord.image_path` is constructed directly without `parse_image_path_hint`.

2. **`components/notifications/src/ui.rs:501,545-547` — History drawer fixed default height defeats natural-height shrinking (`new defect`)**
   - **Trigger:** Opening the notification history drawer (`--history-drawer`) when history is empty or contains only 1–2 short items.
   - **Effect:** `history_window.set_default_height(HISTORY_DRAWER_MAX_HEIGHT_PX)` (`480` px) paired with `history_window.set_resizable(false)` pins the layer-shell window to `480` px tall regardless of content, defeating `history_scroll.set_propagate_natural_height(true)` and leaving ~400 px of blank padding beneath `"No notifications in history"`. In addition, both the popup `window` and `history_window` anchor `Edge::Top | Edge::Right` with identical `margin_top_px`/`margin_right_px` on `Layer::Overlay`, so active notification popups and an open history drawer overlap in the same screen corner.

3. **`components/notifications/src/lib.rs:246-259` — `parse_image_data_hint` allocates/copies full `data_arr` before validating length (`new defect`)**
   - **Trigger:** A D-Bus `Notify` client sends an `image-data`/`icon_data` hint whose byte array is shorter than `required_len` or has large trailing padding (or excessive `rowstride`).
   - **Effect:** `Vec::with_capacity(data_arr.len())` allocates and iterates over the entire `zvariant::Array` before checking `data.len() < required_len` at line 257, and never caps extraction to `required_len` or upper-bounds `rowstride`. Bounded by D-Bus message size limits, so low severity, but wastes memory/CPU on malformed or padded payloads.

4. **`components/power-session/src/ui.rs:571-637` — `ActivateFocused` branch in `Bubble`-phase window key controller is effectively unreachable (`new defect`)**
   - **Trigger:** Pressing `Return`, `KP_Enter`, or `Space` while a `gtk4::Button` is focused in `run_power_menu`.
   - **Effect:** `key_controller` is attached to `window` with default `PropagationPhase::Bubble`. Because `gtk4::Button` handles `Return`/`KP_Enter`/`space` in Target phase and stops propagation, `MenuDisposition::ActivateFocused` (`ui.rs:628-633`) is bypassed whenever a button has focus (and is a no-op when no button has focus because `.find(|btn| btn.has_focus())` returns `None`). Activation still works via `GtkButton`'s native binding, so there is no user-visible regression, but the code misleads readers into thinking `key_controller` owns activation.

5. **`components/osd/src/rust_ui.rs:1275-1325` — `present()`/`unmap()` can run once after `wayland_state.closed` flips `true` (`new defect`)**
   - **Trigger:** Compositor sends `zwlr_layer_surface_v1.closed` in the same `poll(2)` wakeup that also delivers a wake event on `fds[1]` or expires `hide_deadline_ms`.
   - **Effect:** `dispatch_pending` at line 1279 sets `wayland_state.closed = true`, but lines 1292–1325 do not re-check `wayland_state.closed` before calling `wayland_state.present(&pres)?` or `wayland_state.unmap()` once prior to the `while !wayland_state.closed` loop exit.

### Not checked
- Live Wayland compositor rendering, GTK 4 focus/input routing, layer-shell monitor hot-unplug ordering, and `wl_shm` visual output (`bar`, `launcher`, `notifications`, `osd` GTK4/`rust-ui`, `power-session --menu`), as no live Wayland session is available in this headless sandbox.
- Live session D-Bus activation (`dbus/org.freedesktop.Notifications.service` + `systemd/tycho-notifications.service`), live `systemd --user` startup for `tycho-osd.service`, and live `pkexec` + Polkit authorization of `/usr/libexec/tycho-power-profile-helper`.
- Unchanged components outside `574559e0627f8677b3a4212d2b2992cf551e4e64..eb99b1691108053d82b17b2fff83c5f0d905e008`.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-Step Contract Verification

All 7 Phase 5F steps (`STEP 5AQ`–`STEP 5AW`, commits `53a5d05`..`eb99b16`) completed with zero deferrals (`.phased/deferred/` unchanged), zero amendments, and zero `ALLOWED_FILES` scope violations:

- **STEP 5AQ (`BUG-0214`, `BUG-0215`):** Met. `components/bar/src/ui.rs` tracks `entries` on `MonitorWindowContext`, guards programmatic closes, and quits `main_loop` only when `should_quit_after_bar_window_close(false, list.len())` is `true`. `components/launcher/src/{spotlight.rs,ui.rs}` unify read/write frecency keys via `SpotlightItem::frecency_key()`.
- **STEP 5AR (`TASK-0169`, `BUG-0177`):** Met. Shipped `systemd/tycho-notifications.service` and `dbus/org.freedesktop.Notifications.service`, `parse_image_data_hint`, `parse_image_path_hint`, `replaces_id` history dedup (stripping `image_data` on archived copies), `next_expiry_ms`, `ToggleHistory`/`ClearHistory` IPC, and `--history`/`--history-drawer`/`--clear-history` + leading-hyphen/`--` `--notify-test` CLI handling.
- **STEP 5AS (`BUG-0177`):** Met. Connected `window.connect_destroy`, rendered `RgbaImage`/`FilePath`/`ThemeName` icons in Freedesktop 1.2 precedence, replaced the 250 ms 4 Hz timer with one-shot `timeout_add_local_once` expiry scheduling, diff-gated card rebuilds and `window.present()`, added the zero-animation history drawer (`tycho-notifications-history`), and updated `README.md`.
- **STEP 5AT (`TASK-0170`, `BUG-0178`):** Met. Shipped `systemd/tycho-osd.service` and `config/osd.toml` with `explicit > user > system > default` auto-load, added `OsdEvent::NumLock` + `ModifierLockTracker` (preserving `CapsLockTracker`), wired `main_loop.quit()` on both `close_request` and `destroy`, and replaced the 25 ms 40 Hz timer with event-driven `MainContext::default().invoke` + one-shot hide timer.
- **STEP 5AU (`BUG-0178`):** Met. Added optional `libc` under `rust-ui`, replaced `rx.recv_timeout(25ms)` with `libc::poll` over `[wayland_fd, wake_rx_fd]` using `compute_poll_timeout_ms`, added lowercase `'a'..='z'` 5x7 glyphs, added vector `draw_symbolic_icon` for all categories with 20 px icon column reservation, and updated `README.md`.
- **STEP 5AV (`BUG-0179`, `BUG-0180`):** Met. Switched default `lock_command` to `["tycho-lock"]` (intentional drop per `STEP 5AV`), added `confirm_destructive_actions` / `osd_socket_path` / `platform_profile_helper_command` + `config/power-session.toml` auto-load, added hardened `send_osd_envelope`, added `PowerAction::requires_confirmation`, and shipped `tycho-power-profile-helper` + `polkit/org.tycho.power-profile.policy` with `PermissionDenied` `pkexec` fallback.
- **STEP 5AW (`BUG-0179`, `BUG-0180`, `TASK-0170`):** Met. Added in-popup destructive confirmation (`Cancel` default-focused, `Confirm` `.danger`), wired all `MenuDisposition` arms in `key_controller`, wired live `--key` and `--profile set|cycle` best-effort delivery to `tycho-osd.sock` (`--osd-socket`), switched `main.rs` to `load_effective_power_config`, and updated `README.md`.

### Nebulous Lifecycle Stage & Rocket Bench Audit

- **Nebulous stage (`neb --root . stage --json`):** `active_phase = "post_production"` (`87 / 120` completed items in `post_production`), matching `**Nebulous stage:** post_production` and Decision `D16` (remain in `post_production` through Phase `5I` until all 50 RC1 audit items are resolved and `v1.0.0-rc2` is cut). **No stage transition is due.**
- **Rocket Bench (`rktb --path . audit --strict`):** Exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`; `.rocket/` unchanged in Phase 5F).

### Origin Assignment for Independent Findings

1. Finding 1 (`components/notifications/src/ui.rs:157-205`, `lib.rs:296` — missing absolute `image-path` blocks `app_icon` fallback + `file://localhost/`): **origin = `pre-existing` + `coder`** (`resolve_notification_icon` fallthrough to `ThemeName` is already tracked in backlog as `BUG-0138`; `STEP 5AR`/`5AS` extended its blast radius to `image-path` -> `app_icon` fallback and omitted `file://localhost/`).
2. Finding 2 (`components/notifications/src/ui.rs:501,545-547` — history drawer fixed 480 px default height + popup overlap): **origin = `coder` + `plan`** (`set_default_height(480)` on non-resizable window is `coder`; same top-right `Layer::Overlay` anchor as popups was specified in `STEP 5AS`).
3. Finding 3 (`components/notifications/src/lib.rs:246-259` — `parse_image_data_hint` allocates full `data_arr` before length check): **origin = `coder`**.
4. Finding 4 (`components/power-session/src/ui.rs:571-637` — `Bubble`-phase `ActivateFocused` arm unreachable when a button is focused): **origin = `coder` + `plan`**.
5. Finding 5 (`components/osd/src/rust_ui.rs:1275-1325` — one extra `present()`/`unmap()` possible on same-tick `wayland_state.closed`): **origin = `coder`**.

### Proposed `Advances:` Items to Close (Post-Approval)

- `BUG-0214` (`bar` — `STEP 5AQ`)
- `BUG-0215` (`launcher` — `STEP 5AQ`)
- `TASK-0169` (`notifications` — `STEP 5AR`)
- `BUG-0177` (`notifications` — `STEP 5AR`, `STEP 5AS`)
- `TASK-0170` (`osd` — `STEP 5AT`, `STEP 5AW`)
- `BUG-0178` (`osd` — `STEP 5AT`, `STEP 5AU`)
- `BUG-0179` (`power-session` — `STEP 5AV`, `STEP 5AW`)
- `BUG-0180` (`power-session` — `STEP 5AV`, `STEP 5AW`)

*(Paired backlog items `BUG-0069`, `BUG-0131`, `BUG-0141` remain untouched in `backlog`.)*

## Finding Triage Cards (Pending Operator Approval)

### Card 1 — `notifications`: Missing absolute `image-path` blocks `app_icon` fallback (and `file://localhost/` URI)
- **Class:** `new defect` (extends pre-existing `BUG-0138`)
- **Origin:** `pre-existing` + `coder`
- **Location:** `notifications` — `components/notifications/src/ui.rs:157-205`, `components/notifications/src/lib.rs:296`
- **Impact:** Concrete runtime UX defect — when a notification supplies a missing/deleted absolute `image-path` alongside a valid `app_icon`, `resolve_notification_icon` returns `ThemeName("/path/to/missing.png")` instead of `None`, suppressing fallback to `app_icon`. RFC 8089 `file://localhost/...` URIs also leave a leading `localhost`.
- **Fix sketch:** Return `None` for nonexistent absolute paths in `resolve_notification_icon` (so `resolve_notification_icon_for_record` falls through to `app_icon`), strip `file://localhost`, and share percent-decoding across both paths. Blast radius: `components/notifications/src/{lib,ui}.rs`.
- **Recommended disposition:** `[backlog]` — Low/medium edge case (overlaps existing backlog `BUG-0138`); should not block Phase 5G critical/high RC2 fixes (`BUG-0183` etc.).

### Card 2 — `notifications`: History drawer pins 480 px height when empty and overlaps active popups
- **Class:** `new defect`
- **Origin:** `coder` + `plan`
- **Location:** `notifications` — `components/notifications/src/ui.rs:500-509,545-550`
- **Impact:** Concrete runtime visual/layout polish issue — `set_default_height(480)` with `set_resizable(false)` defeats `set_propagate_natural_height(true)`, leaving ~400 px of empty drawer when history is empty, and top-right `Layer::Overlay` popups overlap the open drawer.
- **Fix sketch:** Remove `history_window.set_default_height(HISTORY_DRAWER_MAX_HEIGHT_PX)` so natural height shrinks to content up to `max_content_height(420)`, and optionally hide the popup stack while the history drawer is open. Blast radius: `components/notifications/src/ui.rs`.
- **Recommended disposition:** `[backlog]` — Non-blocking UI polish; functional drawer behavior and narrow-width formatting pass cleanly.

### Card 3 — `notifications`: `parse_image_data_hint` allocates full `data_arr` before length check
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `notifications` — `components/notifications/src/lib.rs:246-259`
- **Impact:** Low runtime impact — copies the entire D-Bus byte array before checking `data_arr.len() < required_len` or bounding `rowstride`/truncating to `required_len` (already bounded by D-Bus message limits and `MAX_IMAGE_DATA_DIM = 512`).
- **Fix sketch:** Check `data_arr.len() < required_len` before allocating, cap `rowstride`, and iterate `.take(required_len)`. Blast radius: `components/notifications/src/lib.rs`.
- **Recommended disposition:** `[backlog]` — Low-severity defensive hardening.

### Card 4 — `power-session`: `ActivateFocused` arm in `Bubble`-phase `key_controller` is unreachable when button focused
- **Class:** `new defect`
- **Origin:** `coder` + `plan`
- **Location:** `power-session` — `components/power-session/src/ui.rs:571-637`
- **Impact:** No user-visible runtime impact — `GtkButton` handles `Return`/`KP_Enter`/`Space` natively in Target phase and activates normally, while `Up`/`Down`/`Escape` bubble to `window`'s `key_controller`.
- **Fix sketch:** Either set `PropagationPhase::Capture` on `key_controller` or document that `GtkButton` owns focused activation. Blast radius: `components/power-session/src/ui.rs`.
- **Recommended disposition:** `[drop]` — No runtime bug; keyboard navigation and activation both work.

### Card 5 — `osd`: `rust_ui` can execute one extra `present()`/`unmap()` on same-tick `wayland_state.closed`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `osd` — `components/osd/src/rust_ui.rs:1275-1325`
- **Impact:** Negligible runtime impact — only triggers if compositor closes the layer surface in the exact same `poll(2)` wakeup as an OSD event/expiry, doing at most one extra SHM write/unmap right before loop exit.
- **Fix sketch:** Add `if wayland_state.closed { break; }` after `fds[0]` `dispatch_pending`. Blast radius: `components/osd/src/rust_ui.rs`.
- **Recommended disposition:** `[drop]` — Harmless teardown edge case.

## Handoff

- **Verdict:** Pass with minor findings — all 7 steps (`STEP 5AQ`–`STEP 5AW`) met cleanly inside `ALLOWED_FILES` with zero regressions, zero deferrals, zero `rktb audit --strict` findings, and clean Rust fmt/clippy/test gates across all feature combinations (`bar`, `launcher`, `notifications`, `osd` `gtk4-ui`/`rust-ui`, `power-session`).
- **Nebulous stage:** `post_production` (no stage transition; stay in `post_production` per D16 through Phase `5I` / `v1.0.0-rc2`).
- **Closed `Advances:` items (8):** `BUG-0214`, `BUG-0215`, `TASK-0169`, `BUG-0177`, `TASK-0170`, `BUG-0178`, `BUG-0179`, `BUG-0180`.
- **Filed items (`next-phase`):** none.
- **Filed items (`backlog` — `notifications`):**
  - `BUG-0221` (`medium`): missing absolute `image-path` falls through to `ThemeName` blocking `app_icon` fallback & `file://localhost/` URIs (extends `BUG-0138`).
  - `BUG-0222` (`low`): history drawer fixed 480 px default height defeats natural shrinking and overlaps top-right popups.
  - `BUG-0223` (`low`): `parse_image_data_hint` allocates full `data_arr` before validating `required_len` and `rowstride`.
- **Deferred steps to re-split:** none.
- **Next for `phase-plan`:** Proceed directly to **Phase 5G** (`tycho-control`, `tycho-files`, `network`, `sharing` — `BUG-0183`, `BUG-0184`, `BUG-0181`, `TASK-0171`, `TASK-0172`, `BUG-0182`, `TASK-0173`, `BUG-0185`, `TASK-0174`). No open decisions blocking Phase 5G.
