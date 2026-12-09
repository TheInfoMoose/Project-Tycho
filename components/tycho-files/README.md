# `tycho-files` — Tycho Files (TUI File Manager)

Custom stripped Yazi-inspired pure-Rust TUI file manager for Project-Tycho (`D10`, `docs/DE_ARCHITECTURE.md`).

- **Isolation:** Standalone component inside `components/tycho-files/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock`; zero Wayland, Smithay, GTK, Lua, or DDS dependencies).
- **Slot Contract:** Fulfills the swappable `tycho-control` `file_manager` slot contract and integrates with `removable-media` via `udisks2` / `/run/media` mount-root contracts.

## Architecture

- `src/fs_core.rs`: Pure-Rust async directory indexer (`index_directory`, `index_miller_columns`, `IndexWorker` with generation-based superseding cancellation).
- `src/ops.rs`: Async file operations (`copy_entries`, `move_entries`, `delete_entries_permanent`, FreeDesktop Trash `trash_entries`/`restore_trashed_item`, conflict-checked `plan_bulk_rename`/`execute_bulk_rename`), safe archive inspection (`.tar`, `.tar.gz`, `.tgz`, `.zip`), and `/proc/mounts` + `udisks2` mount discovery/actions (`discover_mounts`, `MountActionRunner`, `SystemMountRunner`).
- `src/preview.rs`: Kitty Graphics Protocol APC encoder (`encode_kitty_graphics_png` with 4096-byte base64 chunking, `clear_kitty_graphics_sequence`), terminal capability detection (`detect_kitty_graphics_support`), and unified preview classifier (`build_preview` for directories, archives, images with aspect-preserving thumbnail scaling, sanitized UTF-8 text, and binary magic detection).
- `src/tui.rs`: Zero-animation `ratatui` 3-column Miller-column TUI (`FilesApp`, `draw_files_app`, `run_tui`) with responsive width breakpoints (3 columns `>= 90`, 2 columns `64..90`, compact `48..64`, single-column `< 48`), full keyboard and mouse hit-testing parity, and `Mounts` overlay drawer.
- `src/main.rs`: `tycho-files` binary CLI with `--chooser-file`, `--list-json`, `--inspect`, and `--dry-run` modes.

## CLI Usage

```bash
tycho-files [OPTIONS] [PATH]
```

| Flag | Description |
| :--- | :--- |
| `[PATH]` | Optional starting directory (default: `.`) |
| `--config <PATH>` | Load TOML configuration (`FilesConfig`) from `<PATH>` |
| `--mount-root <PATH>` | Override removable media mount root (default: `/run/media`) |
| `--chooser-file <PATH>` | Write newline-separated selected paths to `<PATH>` on exit |
| `--list-json` | Index `[PATH]` and print `DirListing` as JSON |
| `--inspect <ARCHIVE>` | Print `ArchiveSummary` JSON for `.tar`, `.tar.gz`, `.tgz`, or `.zip` |
| `--dry-run` | Print effective config, Kitty Graphics detection, mount count, and initial `DirListing` summary |
| `-h`, `--help` | Print usage text and exit `0` |

Note: `--list-json`, `--inspect`, and `--dry-run` are mutually exclusive.

## Keyboard & Mouse Controls

### Keyboard
- `j` / `Down`, `k` / `Up`: Move selection down / up
- `g` / `G`: Jump to first / last entry
- `h` / `Left`: Navigate to parent directory
- `l` / `Right` / `Enter`: Enter directory, or select/choose file
- `.`: Toggle hidden dotfiles
- `/`: Enter live substring filter mode (`Enter` keeps filter, `Esc` clears)
- `Space`: Toggle mark on current entry
- `y` / `x` / `p`: Yank (copy), Cut (move), Paste clipboard entries into current directory
- `d`: Move marked (or selected) entries to FreeDesktop Trash
- `D`: Permanent delete (requires explicit `y` confirmation)
- `r`: Rename single entry or comma/newline-delimited bulk rename
- `m`: Toggle `Mounts` drawer (`Enter` jumps to mount point, `e` ejects via `MountActionRunner`, `m`/`Esc` closes)
- `s`: Cycle sort key (`name` -> `size` -> `mtime` -> `ext`)
- `q` / `Ctrl+C`: Quit

### Mouse
- **Left-click** in `Current`: Select row (clicking an already-selected directory enters it)
- **Right-click** in `Current`: Toggle mark on clicked row
- **Left-click** in `Parent`: Navigate to clicked sibling directory
- **Left-click** in `Mounts` overlay: Jump to clicked mount point
- **Scroll wheel** (`Up`/`Down`): Move selection inside hovered pane

## Kitty Graphics Protocol & `rio` Integration

`detect_kitty_graphics_support` enables inline Kitty Graphics Protocol previews automatically when `KITTY_WINDOW_ID` is set, `TERM` contains `kitty`/`rio`/`ghostty`, or `TERM_PROGRAM` matches `rio`, `kitty`, `wezterm`, or `ghostty`. Images are scaled with aspect-ratio preservation, PNG-encoded in memory, and streamed outside the `ratatui` cell buffer in `4096`-byte base64 APC chunks (`\x1b_Ga=T,f=100,t=d,...\x1b\\`). In terminals without Kitty Graphics support (e.g., `TERM=dumb` or Linux console), `tycho-files` falls back cleanly to structured text metadata.

## `udisks2` / `removable-media` Workflow

`tycho-files` discovers active mounts from `/proc/mounts`, tagging entries under `mount_root` (`/run/media` by default) as removable. Pressing `m` opens the Mounts drawer to jump directly into removable media or trigger `e` (eject) via `SystemMountRunner` (`tycho-removable-media-ctl`).

## Build & Verification

Run from `components/tycho-files/`:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --quiet -- --dry-run .
```
