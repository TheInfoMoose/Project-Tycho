#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho tui-suite component.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd -- "$COMP_DIR/../.." && pwd)"

SLOTS_FILE="$COMP_DIR/config/slots.toml"
CHROMIUM_FLAGS_FILE="$COMP_DIR/config/chromium-flags.conf"
CHROMIUM_POLICY_FILE="$COMP_DIR/config/chromium-policy.json"
LAUNCH_BIN="$COMP_DIR/bin/tycho-slot-launch"
VERIFY_BIN="$COMP_DIR/bin/tycho-tui-suite-verify.sh"
README_FILE="$COMP_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-tui-suite-verify.sh --self-test | --help

Runs offline validation of the Project-Tycho tui-suite component:
  - Required files, executable bits, bash -n, and zero-eval/zero-python/hygiene checks
  - slots.toml pinned Phase 4 defaults (rio, chromium, yazi, btop, bluetui, wiremix,
    lazygit, nvim) and tycho-control SlotRegistry TOML compatibility
  - chromium-flags.conf Wayland/PipeWire/keyring flags and chromium-policy.json
    JSON validity and hardening defaults
  - tycho-slot-launch --dry-run (direct, --in-terminal, custom --slots-file override)
    and exit 2 on invalid/unknown slot IDs and unrecognized flags
EOF
}

SELF_TEST=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        --self-test)
            SELF_TEST=1
            shift
            ;;
        *)
            echo "tycho-tui-suite-verify.sh: unrecognized argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$SELF_TEST" -ne 1 ]]; then
    usage >&2
    exit 2
fi

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

pass() {
    echo "PASS: $*"
}

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

# 1. Required files and executable permissions
for f in "$SLOTS_FILE" "$CHROMIUM_FLAGS_FILE" "$CHROMIUM_POLICY_FILE" "$LAUNCH_BIN" "$VERIFY_BIN" "$README_FILE"; do
    [[ -f "$f" ]] || fail "missing required file: $f"
done
[[ -x "$LAUNCH_BIN" ]] || fail "not executable: $LAUNCH_BIN"
[[ -x "$VERIFY_BIN" ]] || fail "not executable: $VERIFY_BIN"
pass "required files present and scripts executable"

# 2. Syntax and forbidden-construct checks
bash -n "$LAUNCH_BIN" || fail "bash -n failed on $LAUNCH_BIN"
bash -n "$VERIFY_BIN" || fail "bash -n failed on $VERIFY_BIN"

if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$LAUNCH_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $LAUNCH_BIN"
fi
if grep -nE '(^[[:space:]]*|[;|&(][[:space:]]*)(eval|python3?)([[:space:]]|$)' "$VERIFY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $VERIFY_BIN"
fi

for check_file in "$SLOTS_FILE" "$CHROMIUM_FLAGS_FILE" "$CHROMIUM_POLICY_FILE" "$LAUNCH_BIN" "$README_FILE"; do
    if grep -nE '(/home/|\bsway\b|\bCOSMIC\b)' "$check_file" >/dev/null 2>&1; then
        fail "forbidden hardcoded /home/, sway, or COSMIC reference in $check_file"
    fi
done
pass "bash -n and zero-eval/zero-python/hygiene checks"

# 3. Validate slots.toml pinned Phase 4 defaults and tycho-control compatibility
grep -qE '^version[[:space:]]*=[[:space:]]*1$' "$SLOTS_FILE" || fail "slots.toml missing version = 1"

assert_slot_entry() {
    local slot_id="$1"
    local expected_cmd="$2"
    local expected_cat="$3"
    local block
    block="$(awk -v id="$slot_id" '
        /^[[:space:]]*\[/ {
            line = $0
            sub(/^[[:space:]]+/, "", line)
            sub(/[[:space:]]*(#.*)?$/, "", line)
            in_sec = (line == "[slots." id "]")
            next
        }
        in_sec { print }
    ' "$SLOTS_FILE")"
    [[ -n "$block" ]] || fail "slots.toml missing [slots.$slot_id]"
    grep -qE "^id[[:space:]]*=[[:space:]]*\"${slot_id}\"$" <<<"$block" || fail "slots.$slot_id id mismatch"
    grep -qE "^category[[:space:]]*=[[:space:]]*\"${expected_cat}\"$" <<<"$block" || fail "slots.$slot_id category mismatch"
    grep -qE "^command[[:space:]]*=[[:space:]]*\"${expected_cmd}\"$" <<<"$block" || fail "slots.$slot_id command mismatch"
}

assert_slot_entry "terminal" "rio" "app"
assert_slot_entry "browser" "chromium" "app"
assert_slot_entry "file_manager" "yazi" "app"
assert_slot_entry "system_monitor" "btop" "tui_suite"
assert_slot_entry "bluetooth" "bluetui" "tui_suite"
assert_slot_entry "mixer" "wiremix" "tui_suite"
assert_slot_entry "git_tui" "lazygit" "tui_suite"
assert_slot_entry "editor" "nvim" "tui_suite"

# Validate slots.toml against tycho-control SlotRegistry when available
TYCHO_CFG_TMP="$TMP_DIR/tycho-cfg"
mkdir -p "$TYCHO_CFG_TMP"
cp "$SLOTS_FILE" "$TYCHO_CFG_TMP/slots.toml"

if command -v tycho-control >/dev/null 2>&1; then
    tycho-control slots list --config-dir "$TYCHO_CFG_TMP" >/dev/null || fail "tycho-control rejected slots.toml"
elif [[ -x "$REPO_ROOT/components/tycho-control/target/debug/tycho-control" ]]; then
    "$REPO_ROOT/components/tycho-control/target/debug/tycho-control" slots list --config-dir "$TYCHO_CFG_TMP" >/dev/null || fail "tycho-control debug binary rejected slots.toml"
elif command -v cargo >/dev/null 2>&1 && [[ -f "$REPO_ROOT/components/tycho-control/Cargo.toml" ]]; then
    (cd "$REPO_ROOT/components/tycho-control" && CARGO_NET_OFFLINE=true cargo run --quiet --bin tycho-control -- slots list --config-dir "$TYCHO_CFG_TMP" >/dev/null) || fail "cargo run tycho-control rejected slots.toml"
fi
pass "slots.toml pinned Phase 4 defaults and tycho-control compatibility validated"

# 4. Validate chromium-flags.conf and chromium-policy.json
grep -qxF -- '--ozone-platform-hint=auto' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --ozone-platform-hint=auto"
grep -qxF -- '--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --enable-features=UseOzonePlatform,WebRTCPipeWireCapturer"
grep -qxF -- '--password-store=gnome-libsecret' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --password-store=gnome-libsecret"

if command -v jq >/dev/null 2>&1; then
    jq empty "$CHROMIUM_POLICY_FILE" || fail "jq empty failed on $CHROMIUM_POLICY_FILE"
fi
grep -qE '"MetricsReportingEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing MetricsReportingEnabled: false"
grep -qE '"BackgroundModeEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing BackgroundModeEnabled: false"
grep -qE '"PrivacySandboxPromptEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing PrivacySandboxPromptEnabled: false"
grep -qE '"PrivacySandboxAdTopicsEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing PrivacySandboxAdTopicsEnabled: false"
grep -qE '"AutofillCreditCardEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing AutofillCreditCardEnabled: false"
grep -qE '"DefaultNotificationsSetting"[[:space:]]*:[[:space:]]*2' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing DefaultNotificationsSetting: 2"
pass "chromium-flags.conf and chromium-policy.json validated"

# 5. Exercise tycho-slot-launch --dry-run (direct, --in-terminal, custom override)
out_term="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run terminal)"
[[ "$out_term" == "rio" ]] || fail "expected 'rio' for terminal slot, got '$out_term'"

out_browser="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run browser)"
[[ "$out_browser" == "chromium" ]] || fail "expected 'chromium' for browser slot, got '$out_browser'"

out_btop="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal system_monitor)"
[[ "$out_btop" == "rio -e btop" ]] || fail "expected 'rio -e btop' for --in-terminal system_monitor, got '$out_btop'"

out_bt="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal bluetooth)"
[[ "$out_bt" == "rio -e bluetui" ]] || fail "expected 'rio -e bluetui' for --in-terminal bluetooth, got '$out_bt'"

out_extra="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal system_monitor -- --utf-force)"
[[ "$out_extra" == "rio -e btop --utf-force" ]] || fail "expected 'rio -e btop --utf-force' with extra args, got '$out_extra'"

CUSTOM_SLOTS="$TMP_DIR/custom-slots.toml"
cat >"$CUSTOM_SLOTS" <<'EOF'
version = 1

[slots.browser]
id = "browser"
category = "app"
command = "ungoogled-chromium"
args = []
description = "NovOS browser slot override"
EOF

out_override="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$CUSTOM_SLOTS" --dry-run browser)"
[[ "$out_override" == "ungoogled-chromium" ]] || fail "expected 'ungoogled-chromium' from custom --slots-file override, got '$out_override'"
pass "tycho-slot-launch --dry-run direct, --in-terminal, and custom override verified"

# 6. Validation rejection checks (expect exit 2)
expect_exit2() {
    local desc="$1"
    shift
    local rc=0
    "$@" >/dev/null 2>&1 || rc=$?
    [[ "$rc" -eq 2 ]] || fail "$desc: expected exit 2, got $rc"
}

expect_exit2 "unknown slot ID" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run nonexistent_slot
expect_exit2 "leading dash slot ID" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run -bad
expect_exit2 "uppercase slot ID" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run UpperCase
expect_exit2 "path traversal slot ID" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run ../escape
expect_exit2 "missing slot ID" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run
expect_exit2 "unknown flag" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --not-a-real-flag terminal
pass "tycho-slot-launch validation rejection checks (exit 2) verified"

echo "ALL CHECKS PASSED: tui-suite"
