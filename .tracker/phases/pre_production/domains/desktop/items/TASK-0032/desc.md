## Problem Description
STEP 0B spec gap: `[POST_GATE]` invokes `rktb --path /srv/devshare/Project-Tycho audit --strict`, but `rktb` is not installed in the worker container (exit 127: `rktb: command not found`) and `/srv/devshare/Project-Tycho` does not exist inside the container (repo is mounted at `/workspace`; `--path .` is required for container portability). Location: `STEPPED_IMPLEMENTATION_PLAN.md:115`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 0B (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
