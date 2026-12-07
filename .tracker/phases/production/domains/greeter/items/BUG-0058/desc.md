## Problem Description
Phase 3B review F2 (components/greeter/bin/tycho-greeter-session:149-169,201-205, tycho-greeter-verify.sh:202-211): on default tycho-session wait-ready path, wait-ready connects to a pre-existing live GREETER_SOCK before spawned compositor exits with SocketInUse, sets OWNED_GREETER_SOCK=1, and unlinks the live compositor socket on cleanup. Also stalls full timeout on immediate crash. Pre-probe or bind wait-ready to COMPOSITOR_PID via SO_PEERCRED and test wait-ready path.

## Reproduction Steps
1. Inspect `components/greeter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/greeter`
