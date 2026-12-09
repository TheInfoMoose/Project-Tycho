## Problem Description
scripts/verify-release.sh:70-97 extract_section_field and extract_all_path_fields only match double-quoted TOML strings, silently skipping single-quoted TOML literal strings in source/manifest_path fields. Extend awk patterns to parse single-quoted TOML literal strings as well.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
