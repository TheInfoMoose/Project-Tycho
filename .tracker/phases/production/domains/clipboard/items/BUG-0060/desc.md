## Problem Description
Phase 3B review F4 (components/clipboard/bin/tycho-clipboard-ctl:263-277): checks empty stdout before picker_rc, so exit 127 (missing binary), 126 (non-executable), 2 (bad flag), or >128 (signal) silently exits 0. Treat only picker_rc 0 or 1 with empty stdout as cancel; propagate picker_rc > 1 and add verifier check.

## Reproduction Steps
1. Inspect `components/clipboard`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/clipboard`
