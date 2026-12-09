## Problem Description
Phase 4C review F10: components/launcher/src/ui.rs:627,1056. Both run_app_menu and run_spotlight unconditionally pass Icon= values to gtk4::Image::from_icon_name, breaking absolute filesystem icon paths (common for AppImage, Steam, and Electron .desktop files). Dispatch existing absolute file paths to gtk4::Image::from_file.

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
