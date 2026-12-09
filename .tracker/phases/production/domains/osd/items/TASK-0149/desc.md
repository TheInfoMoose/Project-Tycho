## Problem Description
STEP 5E spec gap: `[POST_GATE]` runs `grep -qE '--benchmark-frames' components/osd/README.md`, which exits 2 (`grep: unrecognized option '--benchmark-frames'`) because the pattern begins with `--` and lacks `--` (or `-e`) to terminate grep option parsing. Location: `STEPPED_IMPLEMENTATION_PLAN.md:7431`.
Lapse: L1 marker grep
Kind: scope-lapse
Found during: STEP 5E (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
