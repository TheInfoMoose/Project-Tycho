#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho tui-suite component.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd -- "$COMP_DIR/../.." && pwd)"

SLOTS_FILE="$COMP_DIR/config/slots.toml"
CHROMIUM_FLAGS_FILE="$COMP_DIR/config/chromium-flags.conf"
CHROMIUM_DROPIN_FILE="$COMP_DIR/config/chromium-wayland.sh"
CHROMIUM_POLICY_FILE="$COMP_DIR/config/chromium-policy.json"
LAUNCH_BIN="$COMP_DIR/bin/tycho-slot-launch"
VERIFY_BIN="$COMP_DIR/bin/tycho-tui-suite-verify.sh"
README_FILE="$COMP_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-tui-suite-verify.sh --self-test | --help

Runs offline validation of the Project-Tycho tui-suite component:
  - Required files, executable bits, sh -n / bash -n, and zero-eval/zero-python/hygiene checks
  - slots.toml canonical 17 defaults (bar, launcher, notifications, osd, display_wallpaper,
    greeter, power_menu, lock, terminal, browser, file_manager, system_monitor, bluetooth,
    mixer, network_tui, git_tui, editor) and tycho-control SlotRegistry TOML compatibility
  - chromium-flags.conf, POSIX sh chromium-wayland.sh drop-in sourcing, and
    chromium-policy.json JSON validity and hardening defaults
  - tycho-slot-launch --dry-run (direct, --in-terminal exec-flag inference/overrides,
    custom --slots-file override, single/multi-line args, [slots.<id>.env], partial XDG
    overlay, user.d/*.toml precedence), real stub execution, and exit 2 on invalid inputs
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
for f in "$SLOTS_FILE" "$CHROMIUM_FLAGS_FILE" "$CHROMIUM_DROPIN_FILE" "$CHROMIUM_POLICY_FILE" "$LAUNCH_BIN" "$VERIFY_BIN" "$README_FILE"; do
    [[ -f "$f" ]] || fail "missing required file: $f"
done
[[ -x "$LAUNCH_BIN" ]] || fail "not executable: $LAUNCH_BIN"
[[ -x "$VERIFY_BIN" ]] || fail "not executable: $VERIFY_BIN"
pass "required files present and scripts executable"

# 2. Syntax and forbidden-construct checks
sh -n "$CHROMIUM_DROPIN_FILE" || fail "sh -n failed on $CHROMIUM_DROPIN_FILE"
bash -n "$LAUNCH_BIN" || fail "bash -n failed on $LAUNCH_BIN"
bash -n "$VERIFY_BIN" || fail "bash -n failed on $VERIFY_BIN"

if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$CHROMIUM_DROPIN_FILE" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $CHROMIUM_DROPIN_FILE"
fi
if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$LAUNCH_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $LAUNCH_BIN"
fi
if grep -nE '(^[[:space:]]*|[;|&(][[:space:]]*)(eval|python3?)([[:space:]]|$)' "$VERIFY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $VERIFY_BIN"
fi

for check_file in "$SLOTS_FILE" "$CHROMIUM_FLAGS_FILE" "$CHROMIUM_DROPIN_FILE" "$CHROMIUM_POLICY_FILE" "$LAUNCH_BIN" "$README_FILE"; do
    if grep -nE '(/home/|\bsway\b|\bCOSMIC\b)' "$check_file" >/dev/null 2>&1; then
        fail "forbidden hardcoded /home/, sway, or COSMIC reference in $check_file"
    fi
done
pass "sh -n, bash -n, and zero-eval/zero-python/hygiene checks"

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

assert_slot_entry "bar" "tycho-bar" "shell"
assert_slot_entry "launcher" "tycho-launcher" "shell"
assert_slot_entry "notifications" "tycho-notifications" "shell"
assert_slot_entry "osd" "tycho-osd" "shell"
assert_slot_entry "display_wallpaper" "tycho-wallpaper-daemon" "shell"
assert_slot_entry "greeter" "regreet" "session"
assert_slot_entry "power_menu" "tycho-power-session" "session"
assert_slot_entry "lock" "tycho-lock" "session"
assert_slot_entry "terminal" "rio" "app"
assert_slot_entry "browser" "chromium" "app"
assert_slot_entry "file_manager" "tycho-files" "app"
assert_slot_entry "system_monitor" "btop" "tui_suite"
assert_slot_entry "bluetooth" "bluetui" "tui_suite"
assert_slot_entry "mixer" "wiremix" "tui_suite"
assert_slot_entry "network_tui" "tycho-control" "tui_suite"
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

# 4. Validate chromium-flags.conf, chromium-wayland.sh, and chromium-policy.json
grep -qxF -- '--ozone-platform-hint=auto' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --ozone-platform-hint=auto"
grep -qxF -- '--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --enable-features=UseOzonePlatform,WebRTCPipeWireCapturer"
grep -qxF -- '--password-store=gnome-libsecret' "$CHROMIUM_FLAGS_FILE" || fail "chromium-flags.conf missing --password-store=gnome-libsecret"

EXPECTED_CHROMIUM_FLAGS='--ozone-platform-hint=auto --enable-features=UseOzonePlatform,WebRTCPipeWireCapturer --password-store=gnome-libsecret'

out_dropin_unset="$(env -i PATH="$PATH" sh -eu -c '. "$1" && sh -c '\''printf "%s" "${CHROMIUM_FLAGS-}"'\''' _ "$CHROMIUM_DROPIN_FILE")"
[[ "$out_dropin_unset" == "$EXPECTED_CHROMIUM_FLAGS" ]] || fail "chromium-wayland.sh unset CHROMIUM_FLAGS mismatch: expected '$EXPECTED_CHROMIUM_FLAGS', got '$out_dropin_unset'"

out_dropin_existing="$(env -i PATH="$PATH" CHROMIUM_FLAGS="--existing-flag" sh -eu -c '. "$1" && sh -c '\''printf "%s" "${CHROMIUM_FLAGS-}"'\''' _ "$CHROMIUM_DROPIN_FILE")"
[[ "$out_dropin_existing" == "--existing-flag $EXPECTED_CHROMIUM_FLAGS" ]] || fail "chromium-wayland.sh existing CHROMIUM_FLAGS mismatch: expected '--existing-flag $EXPECTED_CHROMIUM_FLAGS', got '$out_dropin_existing'"

if command -v jq >/dev/null 2>&1; then
    jq empty "$CHROMIUM_POLICY_FILE" || fail "jq empty failed on $CHROMIUM_POLICY_FILE"
fi
grep -qE '"MetricsReportingEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing MetricsReportingEnabled: false"
grep -qE '"BackgroundModeEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing BackgroundModeEnabled: false"
grep -qE '"PrivacySandboxPromptEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing PrivacySandboxPromptEnabled: false"
grep -qE '"PrivacySandboxAdTopicsEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing PrivacySandboxAdTopicsEnabled: false"
grep -qE '"AutofillCreditCardEnabled"[[:space:]]*:[[:space:]]*false' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing AutofillCreditCardEnabled: false"
grep -qE '"DefaultNotificationsSetting"[[:space:]]*:[[:space:]]*2' "$CHROMIUM_POLICY_FILE" || fail "chromium-policy.json missing DefaultNotificationsSetting: 2"
pass "chromium-flags.conf, chromium-wayland.sh POSIX sourcing, and chromium-policy.json validated"

# 5. Exercise tycho-slot-launch --dry-run (direct, --in-terminal, custom override)
out_launcher="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run launcher)"
[[ "$out_launcher" == "tycho-launcher" ]] || fail "expected 'tycho-launcher' for launcher slot, got '$out_launcher'"

out_power_default="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run power_menu)"
[[ "$out_power_default" == "tycho-power-session --menu" ]] || fail "expected 'tycho-power-session --menu' for power_menu slot, got '$out_power_default'"

out_net_tui="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run network_tui)"
[[ "$out_net_tui" == "tycho-control tui --tab network" ]] || fail "expected 'tycho-control tui --tab network' for network_tui slot, got '$out_net_tui'"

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

# 5b. --in-terminal exec-flag inference and override precedence
EXEC_FLAG_DIR="$TMP_DIR/exec-flag-tests"
mkdir -p "$EXEC_FLAG_DIR"

cat >"$EXEC_FLAG_DIR/wezterm.toml" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "/usr/bin/wezterm"
args = []

[slots.system_monitor]
id = "system_monitor"
category = "tui_suite"
command = "btop"
args = []
EOF

out_wezterm="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/wezterm.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_wezterm" == "/usr/bin/wezterm start -- btop" ]] || fail "expected '/usr/bin/wezterm start -- btop', got '$out_wezterm'"

cat >"$EXEC_FLAG_DIR/gnome-terminal.toml" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "gnome-terminal"
args = []

[slots.system_monitor]
id = "system_monitor"
category = "tui_suite"
command = "btop"
args = []
EOF

out_gnome_term="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/gnome-terminal.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_gnome_term" == "gnome-terminal -- btop" ]] || fail "expected 'gnome-terminal -- btop', got '$out_gnome_term'"

cat >"$EXEC_FLAG_DIR/kgx.toml" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "kgx"
args = []

[slots.system_monitor]
id = "system_monitor"
category = "tui_suite"
command = "btop"
args = []
EOF

out_kgx="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/kgx.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_kgx" == "kgx -- btop" ]] || fail "expected 'kgx -- btop', got '$out_kgx'"

cat >"$EXEC_FLAG_DIR/slot-env-flag.toml" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "custom-term"
args = ["--profile", "tycho"]

[slots.terminal.env]
KEEP_ME = "yes"
TYCHO_TERMINAL_EXEC_FLAG = "run --"

[slots.system_monitor]
id = "system_monitor"
category = "tui_suite"
command = "btop"
args = []
EOF

out_slot_env_flag="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/slot-env-flag.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_slot_env_flag" == "KEEP_ME=yes custom-term --profile tycho run -- btop" ]] || fail "expected [slots.terminal.env] TYCHO_TERMINAL_EXEC_FLAG resolution without leaking into child env, got '$out_slot_env_flag'"

out_proc_env_flag="$(env -i PATH="$PATH" TYCHO_TERMINAL_EXEC_FLAG="--exec" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/slot-env-flag.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_proc_env_flag" == "KEEP_ME=yes custom-term --profile tycho --exec btop" ]] || fail "expected process env TYCHO_TERMINAL_EXEC_FLAG to override slot env, got '$out_proc_env_flag'"

out_proc_env_empty="$(env -i PATH="$PATH" TYCHO_TERMINAL_EXEC_FLAG="" "$LAUNCH_BIN" --slots-file "$EXEC_FLAG_DIR/slot-env-flag.toml" --dry-run --in-terminal system_monitor)"
[[ "$out_proc_env_empty" == "KEEP_ME=yes custom-term --profile tycho btop" ]] || fail "expected empty process env TYCHO_TERMINAL_EXEC_FLAG to omit exec flag, got '$out_proc_env_empty'"

out_cli_empty="$(env -i PATH="$PATH" TYCHO_TERMINAL_EXEC_FLAG="-e" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal --terminal-exec-flag "" system_monitor)"
[[ "$out_cli_empty" == "rio btop" ]] || fail "expected '--terminal-exec-flag \"\"' to override env and omit exec flag, got '$out_cli_empty'"

out_cli_eq="$(env -i PATH="$PATH" TYCHO_TERMINAL_EXEC_FLAG="-e" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal --terminal-exec-flag="start --" system_monitor)"
[[ "$out_cli_eq" == "rio start -- btop" ]] || fail "expected '--terminal-exec-flag=\"start --\"' to split tokens and override env, got '$out_cli_eq'"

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

# 6. Configured args (single-line, multi-line, --in-terminal) and [slots.<id>.env]
ARGS_ENV_SLOTS="$TMP_DIR/args-env-slots.toml"
cat >"$ARGS_ENV_SLOTS" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "rio"
args = ["--title", "TychoTerm"]

[slots.terminal.env]
TERM_ONLY = "1"
SHARED_KEY = "from_terminal"

[slots.power_menu]
id = "power_menu"
category = "session"
command = "tycho-power-session"
args = ["--menu"]

[slots.multi_tui]
id = "multi_tui"
category = "tui_suite"
command = "btop"
args = [
    "--utf-force",
    "--preset",
    "1",
]

[slots.multi_tui.env]
Z_VAR = "last"
SHARED_KEY = "from_slot"
A_VAR = "first"
EOF

out_power="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$ARGS_ENV_SLOTS" --dry-run power_menu)"
[[ "$out_power" == "tycho-power-session --menu" ]] || fail "expected 'tycho-power-session --menu', got '$out_power'"

out_multi="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$ARGS_ENV_SLOTS" --dry-run multi_tui)"
[[ "$out_multi" == "A_VAR=first SHARED_KEY=from_slot Z_VAR=last btop --utf-force --preset 1" ]] || fail "unexpected multi-line args/env dry-run output: '$out_multi'"

out_term_merge="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$ARGS_ENV_SLOTS" --dry-run --in-terminal multi_tui -- --extra)"
[[ "$out_term_merge" == "A_VAR=first SHARED_KEY=from_slot TERM_ONLY=1 Z_VAR=last rio --title TychoTerm -e btop --utf-force --preset 1 --extra" ]] || fail "unexpected --in-terminal merged args/env output: '$out_term_merge'"
pass "configured single/multi-line args, --in-terminal args, and [slots.<id>.env] merging verified"

# 7. Partial XDG overlay and user.d/*.toml precedence
XDG_TEST_DIR="$TMP_DIR/xdg-config"
mkdir -p "$XDG_TEST_DIR/tycho"
cat >"$XDG_TEST_DIR/tycho/slots.toml" <<'EOF'
version = 1

[slots.browser]
id = "browser"
category = "app"
command = "librewolf"
args = ["--new-window"]
EOF

out_xdg_browser="$(env -i PATH="$PATH" XDG_CONFIG_HOME="$XDG_TEST_DIR" "$LAUNCH_BIN" --dry-run browser)"
[[ "$out_xdg_browser" == "librewolf --new-window" ]] || fail "expected partial XDG browser override 'librewolf --new-window', got '$out_xdg_browser'"

out_xdg_btop="$(env -i PATH="$PATH" XDG_CONFIG_HOME="$XDG_TEST_DIR" "$LAUNCH_BIN" --dry-run system_monitor)"
[[ "$out_xdg_btop" == "btop" ]] || fail "expected fallback 'btop' for unoverridden system_monitor, got '$out_xdg_btop'"

out_xdg_term_btop="$(env -i PATH="$PATH" XDG_CONFIG_HOME="$XDG_TEST_DIR" "$LAUNCH_BIN" --dry-run --in-terminal system_monitor)"
[[ "$out_xdg_term_btop" == "rio -e btop" ]] || fail "expected fallback 'rio -e btop' under partial XDG overlay, got '$out_xdg_term_btop'"

mkdir -p "$XDG_TEST_DIR/tycho/user.d"
cat >"$XDG_TEST_DIR/tycho/user.d/10-base.toml" <<'EOF'
version = 1

[slots.browser]
id = "browser"
category = "app"
command = "firefox"
args = ["--profile", "base"]

[slots.editor]
id = "editor"
category = "tui_suite"
command = "hx"
args = []
EOF

cat >"$XDG_TEST_DIR/tycho/user.d/90-override.toml" <<'EOF'
version = 1

[slots.browser]
id = "browser"
category = "app"
command = "ungoogled-chromium"
args = ["--incognito"]
EOF

out_userd_browser="$(env -i PATH="$PATH" XDG_CONFIG_HOME="$XDG_TEST_DIR" "$LAUNCH_BIN" --dry-run browser)"
[[ "$out_userd_browser" == "ungoogled-chromium --incognito" ]] || fail "expected 90-override.toml to win for browser, got '$out_userd_browser'"

out_userd_editor="$(env -i PATH="$PATH" XDG_CONFIG_HOME="$XDG_TEST_DIR" "$LAUNCH_BIN" --dry-run editor)"
[[ "$out_userd_editor" == "hx" ]] || fail "expected 10-base.toml to win for editor, got '$out_userd_editor'"

out_explicit_userd="$(env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$XDG_TEST_DIR/tycho/slots.toml" --dry-run browser)"
[[ "$out_explicit_userd" == "ungoogled-chromium --incognito" ]] || fail "expected explicit slots.toml to honor sibling user.d/*.toml, got '$out_explicit_userd'"
pass "partial XDG overlay and user.d/*.toml lexicographical precedence verified"

# 8. Real execution against a temporary stub script on PATH
STUB_BIN_DIR="$TMP_DIR/stub-bin"
STUB_OUT="$TMP_DIR/stub-out.txt"
mkdir -p "$STUB_BIN_DIR"
cat >"$STUB_BIN_DIR/tycho-stub-app" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'ENV_GREETING=%s\n' "${TYCHO_TEST_GREETING:-}"
printf 'ENV_QUOTED=%s\n' "${TYCHO_TEST_QUOTED:-}"
printf 'ARGC=%s\n' "$#"
idx=1
for a in "$@"; do
    printf 'ARG%s=%s\n' "$idx" "$a"
    idx=$((idx + 1))
done
EOF
chmod 0755 "$STUB_BIN_DIR/tycho-stub-app"

STUB_SLOTS="$TMP_DIR/stub-slots.toml"
cat >"$STUB_SLOTS" <<'EOF'
version = 1

[slots.stub]
id = "stub"
category = "app"
command = "tycho-stub-app"
args = [
    "--title",
    "Power Menu",
    "--flag=a\\b",
]

[slots.stub.env]
TYCHO_TEST_GREETING = "hello world"
TYCHO_TEST_QUOTED = "say \"hi\""
EOF

env -i PATH="$STUB_BIN_DIR:$PATH" "$LAUNCH_BIN" --slots-file "$STUB_SLOTS" stub -- "extra arg" >"$STUB_OUT"
grep -qxF 'ENV_GREETING=hello world' "$STUB_OUT" || fail "stub missing expected TYCHO_TEST_GREETING"
grep -qxF 'ENV_QUOTED=say "hi"' "$STUB_OUT" || fail "stub missing expected TYCHO_TEST_QUOTED"
grep -qxF 'ARGC=4' "$STUB_OUT" || fail "stub received wrong argument count: $(cat "$STUB_OUT")"
grep -qxF 'ARG1=--title' "$STUB_OUT" || fail "stub ARG1 mismatch"
grep -qxF 'ARG2=Power Menu' "$STUB_OUT" || fail "stub ARG2 (with spaces) mismatch"
grep -qxF 'ARG3=--flag=a\b' "$STUB_OUT" || fail "stub ARG3 (escaped backslash) mismatch"
grep -qxF 'ARG4=extra arg' "$STUB_OUT" || fail "stub ARG4 (extra arg with space) mismatch"

# 8b. Real stub execution verifying multi-word --terminal-exec-flag splitting without glob expansion
STUB_TERM_SLOTS="$TMP_DIR/stub-term-slots.toml"
STUB_TERM_OUT="$TMP_DIR/stub-term-out.txt"
cat >"$STUB_TERM_SLOTS" <<'EOF'
version = 1

[slots.terminal]
id = "terminal"
category = "app"
command = "tycho-stub-app"
args = []

[slots.terminal.env]
TYCHO_TERMINAL_EXEC_FLAG = "start --"

[slots.system_monitor]
id = "system_monitor"
category = "tui_suite"
command = "btop"
args = []
EOF

env -i PATH="$STUB_BIN_DIR:$PATH" "$LAUNCH_BIN" --slots-file "$STUB_TERM_SLOTS" --in-terminal system_monitor >"$STUB_TERM_OUT"
grep -qxF 'ARGC=3' "$STUB_TERM_OUT" || fail "stub terminal exec-flag split wrong argc: $(cat "$STUB_TERM_OUT")"
grep -qxF 'ARG1=start' "$STUB_TERM_OUT" || fail "stub terminal ARG1 mismatch"
grep -qxF 'ARG2=--' "$STUB_TERM_OUT" || fail "stub terminal ARG2 mismatch"
grep -qxF 'ARG3=btop' "$STUB_TERM_OUT" || fail "stub terminal ARG3 mismatch"

env -i PATH="$STUB_BIN_DIR:$PATH" "$LAUNCH_BIN" --slots-file "$STUB_TERM_SLOTS" --in-terminal --terminal-exec-flag "start * --" system_monitor >"$STUB_TERM_OUT"
grep -qxF 'ARGC=4' "$STUB_TERM_OUT" || fail "stub terminal noglob check wrong argc: $(cat "$STUB_TERM_OUT")"
grep -qxF 'ARG2=*' "$STUB_TERM_OUT" || fail "stub terminal glob was expanded instead of literal '*'"
pass "real stub execution with spaced args, env, and multi-word exec-flag splitting verified"

# 9. Validation rejection checks (expect exit 2)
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
expect_exit2 "missing --terminal-exec-flag value" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --dry-run --in-terminal system_monitor --terminal-exec-flag
expect_exit2 "unknown flag" env -i PATH="$PATH" "$LAUNCH_BIN" --slots-file "$SLOTS_FILE" --not-a-real-flag terminal
pass "tycho-slot-launch validation rejection checks (exit 2) verified"

echo "ALL CHECKS PASSED: tui-suite"
