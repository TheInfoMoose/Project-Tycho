## Problem Description
Imported from roadmap step `STEP 4AA`: Harden components/launcher: sync list_box row selection with AppMenuState/Spotlight index & auto-scroll viewport on Up/Down (BUG-0122), let focused category/footer gtk4::Button handle Return in App Menu (BUG-0123), and load absolute file-path .desktop Icon= via from_file (BUG-0124) (closes FEAT-0011, TASK-0004)
- Step ID: `STEP 4AA`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/launcher/src/ui.rs`

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
