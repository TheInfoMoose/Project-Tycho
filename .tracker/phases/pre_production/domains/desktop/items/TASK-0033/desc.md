## Problem Description
STEP 0C spec gap: `[POST_GATE]` invokes `rktb --path /srv/devshare/Project-Tycho audit --strict`, but `rktb` is not installed in the worker container (exit 127: `rktb: command not found`) and `/srv/devshare/Project-Tycho` does not exist inside the container (repo is mounted at `/workspace`; `--path .` is required for container portability; same container gap as `TASK-0032`). Location: `STEPPED_IMPLEMENTATION_PLAN.md:248`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 0C (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
