## Problem Description
scripts/verify-release.sh:26-33 resolve_manifest_path unconditionally prepends REPO_ROOT to any non-absolute path, causing explicit relative --manifest arguments invoked outside REPO_ROOT to fail with file not found. Anchor only the default packaging/novos-manifest.toml to REPO_ROOT and resolve explicit relative paths against PWD.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
