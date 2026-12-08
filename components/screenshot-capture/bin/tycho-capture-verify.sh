#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho screenshot-capture integration.

usage() {
    cat <<'EOF'
Usage: tycho-capture-verify.sh [--self-test] [--help|-h]

Validates screenshot-capture.conf, README.md, script syntax/permissions,
tycho-capture --dry-run and exit-2 input validation, mock grim/slurp/wl-copy
screenshot + clipboard handoff, selector cancel propagation, and mock
wf-recorder start/status/double-start/stop/stale-PID/symlink lifecycle.
EOF
}

RUN_SELF_TEST=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --self-test)
            RUN_SELF_TEST=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "tycho-capture-verify.sh: unrecognized argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$RUN_SELF_TEST" -ne 1 ]]; then
    echo "tycho-capture-verify.sh: pass --self-test to run verification checks" >&2
    exit 2
fi

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
CONF_FILE="$COMP_DIR/config/screenshot-capture.conf"
README_FILE="$COMP_DIR/README.md"
CAPTURE_BIN="$SCRIPT_DIR/tycho-capture"
VERIFY_BIN="$SCRIPT_DIR/tycho-capture-verify.sh"

FAILURES=0
PASSES=0

pass() {
    PASSES=$((PASSES + 1))
    printf '[PASS] %s\n' "$1"
}

fail() {
    FAILURES=$((FAILURES + 1))
    printf '[FAIL] %s\n' "$1" >&2
}

assert_grep() {
    local pattern="$1"
    local file="$2"
    local desc="$3"
    if grep -qE -- "$pattern" "$file"; then
        pass "$desc"
    else
        fail "$desc (pattern '$pattern' not found in $file)"
    fi
}

assert_exit() {
    local expected="$1"
    local desc="$2"
    shift 2
    local rc=0
    "$@" >/dev/null 2>&1 || rc=$?
    if [[ "$rc" -eq "$expected" ]]; then
        pass "$desc"
    else
        fail "$desc (expected exit $expected, got $rc)"
    fi
}

TMP_DIR="$(mktemp -d)"
RUNTIME_DIR="$TMP_DIR/runtime"
mkdir -p "$RUNTIME_DIR"

cleanup() {
    local pid_file="$RUNTIME_DIR/tycho-capture-record.pid"
    if [[ -f "$pid_file" && ! -L "$pid_file" ]]; then
        local leftover_pid=""
        leftover_pid="$(sed -n 's/^PID=//p' "$pid_file" 2>/dev/null || true)"
        if [[ "$leftover_pid" =~ ^[1-9][0-9]*$ ]] && kill -0 "$leftover_pid" 2>/dev/null; then
            kill -TERM "$leftover_pid" 2>/dev/null || true
        fi
    fi
    rm -rf -- "$TMP_DIR"
}
trap cleanup EXIT

# 1. Validate required files, permissions, and bash -n
if [[ -f "$README_FILE" ]]; then
    pass "README.md exists"
else
    fail "README.md exists at $README_FILE"
fi

for script in "$CAPTURE_BIN" "$VERIFY_BIN"; do
    base="$(basename "$script")"
    if [[ -x "$script" ]]; then
        pass "$base is executable"
    else
        fail "$base is executable"
    fi
    if bash -n "$script"; then
        pass "$base passes bash -n"
    else
        fail "$base passes bash -n"
    fi
done

# 2. Validate zero eval / zero python
if grep -nE '^[[:space:]]*[^#]*((^|[^[:alnum:]_])eval([[:space:]]|$)|python3?)' "$CAPTURE_BIN" "$CONF_FILE" >/dev/null 2>&1; then
    fail "tycho-capture and config contain zero eval/python invocations"
else
    pass "tycho-capture and config contain zero eval/python invocations"
fi

# 3. Validate screenshot-capture.conf defaults
if [[ -f "$CONF_FILE" ]]; then
    assert_grep '/etc/tycho/screenshot-capture\.conf' "$CONF_FILE" "config documents /etc/tycho/screenshot-capture.conf"
    assert_grep '^TYCHO_SCREENSHOT_BIN="grim"$' "$CONF_FILE" "config defines TYCHO_SCREENSHOT_BIN=grim"
    assert_grep '^TYCHO_REGION_SELECTOR_BIN="slurp"$' "$CONF_FILE" "config defines TYCHO_REGION_SELECTOR_BIN=slurp"
    assert_grep '^TYCHO_WL_COPY_BIN="wl-copy"$' "$CONF_FILE" "config defines TYCHO_WL_COPY_BIN=wl-copy"
    assert_grep '^TYCHO_RECORDER_BIN="wf-recorder"$' "$CONF_FILE" "config defines TYCHO_RECORDER_BIN=wf-recorder"
    assert_grep '^TYCHO_SCREENSHOT_DIR=""$' "$CONF_FILE" "config defines TYCHO_SCREENSHOT_DIR"
    assert_grep '^TYCHO_RECORDING_DIR=""$' "$CONF_FILE" "config defines TYCHO_RECORDING_DIR"
    assert_grep '^TYCHO_CAPTURE_FORMAT="png"$' "$CONF_FILE" "config defines TYCHO_CAPTURE_FORMAT=png"
    assert_grep '^TYCHO_CAPTURE_COPY_CLIPBOARD="1"$' "$CONF_FILE" "config defines TYCHO_CAPTURE_COPY_CLIPBOARD=1"
    assert_grep '^TYCHO_RECORD_AUDIO="0"$' "$CONF_FILE" "config defines TYCHO_RECORD_AUDIO=0"
    assert_grep '^TYCHO_RECORD_AUDIO_DEVICE=""$' "$CONF_FILE" "config defines TYCHO_RECORD_AUDIO_DEVICE"
    assert_grep '^TYCHO_RECORD_FORMAT="mp4"$' "$CONF_FILE" "config defines TYCHO_RECORD_FORMAT=mp4"
else
    fail "screenshot-capture.conf exists at $CONF_FILE"
fi

# 4. Dry-run checks for screenshot (full, region --geometry, output, window) and record (start, stop)
DRY_DIR="$TMP_DIR/dry-should-not-exist"

dry_full="$(TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot full --output "$DRY_DIR/full.png" --dry-run)"
if printf '%s\n' "$dry_full" | grep -qE '^screenshot_cmd=grim -t png .*/full\.png$' \
    && printf '%s\n' "$dry_full" | grep -qE '^clipboard=1$' \
    && printf '%s\n' "$dry_full" | grep -qE '^output_path=.*/full\.png$' \
    && [[ ! -e "$DRY_DIR" ]]; then
    pass "screenshot full --dry-run prints deterministic command and creates no files"
else
    fail "screenshot full --dry-run output mismatch: $dry_full"
fi

dry_region="$(TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot region --geometry "10,20 300x200" --save --output "$DRY_DIR/region.png" --dry-run)"
if printf '%s\n' "$dry_region" | grep -qE '^screenshot_cmd=grim -t png -g "10,20 300x200" .*/region\.png$' \
    && printf '%s\n' "$dry_region" | grep -qE '^clipboard=0$'; then
    pass "screenshot region --geometry --save --dry-run prints expected command"
else
    fail "screenshot region --dry-run output mismatch: $dry_region"
fi

dry_output="$(TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot output DP-1 --format jpeg --clipboard --dry-run)"
if printf '%s\n' "$dry_output" | grep -qE '^screenshot_cmd=grim -t jpeg -o DP-1 -$' \
    && printf '%s\n' "$dry_output" | grep -qE '^clipboard=1$' \
    && printf '%s\n' "$dry_output" | grep -qE '^output_path=$'; then
    pass "screenshot output DP-1 --format jpeg --clipboard --dry-run prints expected command"
else
    fail "screenshot output --dry-run output mismatch: $dry_output"
fi

dry_window="$(TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot window --output "$DRY_DIR/win.png" --dry-run)"
if printf '%s\n' "$dry_window" | grep -qE '^screenshot_cmd=grim -t png -g <slurp> .*/win\.png$'; then
    pass "screenshot window --dry-run prints expected command without spawning selector"
else
    fail "screenshot window --dry-run output mismatch: $dry_window"
fi

dry_rec_start="$(TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" TYCHO_RECORD_AUDIO_DEVICE="alsa_input.test" "$CAPTURE_BIN" record start --output-name HDMI-A-1 --audio --output "$DRY_DIR/rec.mp4" --dry-run)"
if printf '%s\n' "$dry_rec_start" | grep -qE '^record_cmd=wf-recorder -f .*/rec\.mp4 -o HDMI-A-1 --audio=alsa_input\.test$' \
    && printf '%s\n' "$dry_rec_start" | grep -qE '^output_path=.*/rec\.mp4$' \
    && [[ ! -e "$DRY_DIR" ]]; then
    pass "record start --dry-run prints expected command with audio device and creates no files"
else
    fail "record start --dry-run output mismatch: $dry_rec_start"
fi

dry_rec_stop="$(XDG_RUNTIME_DIR="$RUNTIME_DIR" TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" record stop --dry-run)"
if printf '%s\n' "$dry_rec_stop" | grep -qE '^signal=SIGINT$'; then
    pass "record stop --dry-run prints expected SIGINT dry-run output"
else
    fail "record stop --dry-run output mismatch: $dry_rec_stop"
fi

# 5. Exit-2 validation checks
assert_exit 2 "missing subcommand exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN"
assert_exit 2 "unknown subcommand exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" bogus
assert_exit 2 "unknown screenshot flag exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot full --nope
assert_exit 2 "invalid capture format exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot full --format bmp --dry-run
assert_exit 2 "invalid record format exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" TYCHO_RECORD_FORMAT=avi "$CAPTURE_BIN" record status
assert_exit 2 "invalid boolean TYCHO_CAPTURE_COPY_CLIPBOARD exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" TYCHO_CAPTURE_COPY_CLIPBOARD=yes "$CAPTURE_BIN" record status
assert_exit 2 "invalid boolean TYCHO_RECORD_AUDIO exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" TYCHO_RECORD_AUDIO=2 "$CAPTURE_BIN" record status
assert_exit 2 "invalid geometry string exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot region --geometry "bad-geom" --dry-run
assert_exit 2 "zero-width geometry exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot region --geometry "10,20 0x100" --dry-run
assert_exit 2 "empty output name exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" screenshot output "" --dry-run
assert_exit 2 "empty record --output-name exits 2" env TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" record start --output-name "" --dry-run

# 6. Mock live grim + slurp + wl-copy screenshot with --both
MOCK_BIN_DIR="$TMP_DIR/mock-bin"
mkdir -p "$MOCK_BIN_DIR"
MOCK_LOG="$TMP_DIR/mock.log"
CLIP_CAPTURED="$TMP_DIR/wl-copy-stdin.bin"
CLIP_ARGS="$TMP_DIR/wl-copy-args.txt"
PAYLOAD_BYTES="TYCHO-MOCK-PNG-BYTES-0123456789"

cat >"$MOCK_BIN_DIR/mock-grim" <<EOF
#!/usr/bin/env bash
set -euo pipefail
printf 'grim %s\n' "\$*" >>"$MOCK_LOG"
last_arg="\${@: -1}"
if [[ "\$last_arg" == "-" ]]; then
    printf '%s' "$PAYLOAD_BYTES"
else
    printf '%s' "$PAYLOAD_BYTES" >"\$last_arg"
fi
EOF

cat >"$MOCK_BIN_DIR/mock-slurp" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${MOCK_SLURP_FAIL:-0}" == "1" ]]; then
    exit 1
fi
printf '100,200 640x480\n'
EOF

cat >"$MOCK_BIN_DIR/mock-wl-copy" <<EOF
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "\$*" >"$CLIP_ARGS"
cat >"$CLIP_CAPTURED"
EOF

chmod 0755 "$MOCK_BIN_DIR/mock-grim" "$MOCK_BIN_DIR/mock-slurp" "$MOCK_BIN_DIR/mock-wl-copy"

SHOT_OUT="$TMP_DIR/shots/region-both.png"
printed_path="$(
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    TYCHO_SCREENSHOT_BIN="$MOCK_BIN_DIR/mock-grim" \
    TYCHO_REGION_SELECTOR_BIN="$MOCK_BIN_DIR/mock-slurp" \
    TYCHO_WL_COPY_BIN="$MOCK_BIN_DIR/mock-wl-copy" \
    "$CAPTURE_BIN" screenshot region --both --output "$SHOT_OUT"
)"

if [[ "$printed_path" == "$SHOT_OUT" ]] \
    && [[ -f "$SHOT_OUT" ]] \
    && [[ "$(cat "$SHOT_OUT")" == "$PAYLOAD_BYTES" ]] \
    && [[ "$(cat "$CLIP_CAPTURED")" == "$PAYLOAD_BYTES" ]] \
    && [[ "$(cat "$CLIP_ARGS")" == "--type image/png" ]] \
    && grep -qF -- "-g 100,200 640x480" "$MOCK_LOG"; then
    pass "mock grim+slurp+wl-copy --both saves PNG and pipes exact bytes to wl-copy --type image/png"
else
    fail "mock grim+slurp+wl-copy --both failed (printed='$printed_path', clip_args='$(cat "$CLIP_ARGS" 2>/dev/null || true)')"
fi

# 7. Mock slurp failure exit propagation without creating output file or invoking grim
: >"$MOCK_LOG"
FAIL_SHOT_OUT="$TMP_DIR/shots-fail/never-created.png"
slurp_fail_rc=0
MOCK_SLURP_FAIL=1 \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    TYCHO_SCREENSHOT_BIN="$MOCK_BIN_DIR/mock-grim" \
    TYCHO_REGION_SELECTOR_BIN="$MOCK_BIN_DIR/mock-slurp" \
    TYCHO_WL_COPY_BIN="$MOCK_BIN_DIR/mock-wl-copy" \
    "$CAPTURE_BIN" screenshot region --both --output "$FAIL_SHOT_OUT" >/dev/null 2>&1 || slurp_fail_rc=$?

if [[ "$slurp_fail_rc" -ne 0 && ! -e "$FAIL_SHOT_OUT" && ! -s "$MOCK_LOG" ]]; then
    pass "mock slurp failure propagates non-zero exit without creating output file or invoking grim"
else
    fail "mock slurp failure check failed (rc=$slurp_fail_rc, file_exists=$([[ -e "$FAIL_SHOT_OUT" ]] && echo 1 || echo 0))"
fi

# 8. Mock live wf-recorder lifecycle: start -> status -> double-start -> stop -> status
REC_SIGINT_MARKER="$TMP_DIR/recorder-sigint.txt"
cat >"$MOCK_BIN_DIR/mock-wf-recorder" <<EOF
#!/usr/bin/env bash
set -euo pipefail
on_int() {
    printf 'SIGINT\n' >"$REC_SIGINT_MARKER"
    exit 0
}
trap on_int INT
while true; do
    sleep 0.1
done
EOF
chmod 0755 "$MOCK_BIN_DIR/mock-wf-recorder"

REC_OUT="$TMP_DIR/recordings/session.mp4"
start_out="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    TYCHO_RECORDER_BIN="$MOCK_BIN_DIR/mock-wf-recorder" \
    "$CAPTURE_BIN" record start --output "$REC_OUT"
)"

if printf '%s\n' "$start_out" | grep -qE "^recording=1 pid=[1-9][0-9]* output=${REC_OUT}$"; then
    pass "mock wf-recorder record start launches and prints recording=1 pid=... output=..."
else
    fail "mock wf-recorder record start output mismatch: $start_out"
fi

status_active="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record status
)"
if [[ "$status_active" == "$start_out" ]]; then
    pass "record status reports active recording matching start output"
else
    fail "record status active mismatch: '$status_active' vs '$start_out'"
fi

assert_exit 1 "double record start is rejected with exit 1" \
    env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    TYCHO_RECORDER_BIN="$MOCK_BIN_DIR/mock-wf-recorder" \
    "$CAPTURE_BIN" record start --output "$REC_OUT"

stop_out="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record stop
)"
if [[ "$stop_out" == "stopped=1 output=${REC_OUT}" ]] \
    && [[ -f "$REC_SIGINT_MARKER" ]] \
    && [[ ! -e "$RUNTIME_DIR/tycho-capture-record.pid" ]]; then
    pass "record stop sends SIGINT, removes PID file, and prints stopped=1 output=..."
else
    fail "record stop check failed (out='$stop_out')"
fi

status_idle="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record status
)"
if [[ "$status_idle" == "recording=0" ]]; then
    pass "record status reports recording=0 after stop"
else
    fail "record status idle mismatch: '$status_idle'"
fi

# 8b. Mock stubborn wf-recorder ignoring SIGINT: record stop must exit 1 and preserve PID file
cat >"$MOCK_BIN_DIR/mock-wf-recorder-stubborn" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
trap '' INT
while true; do
    sleep 0.1
done
EOF
chmod 0755 "$MOCK_BIN_DIR/mock-wf-recorder-stubborn"

STUBBORN_OUT="$TMP_DIR/recordings/stubborn.mp4"
stubborn_start_out="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    TYCHO_RECORDER_BIN="$MOCK_BIN_DIR/mock-wf-recorder-stubborn" \
    "$CAPTURE_BIN" record start --output "$STUBBORN_OUT"
)"
stubborn_pid=""
if [[ "$stubborn_start_out" =~ ^recording=1[[:space:]]pid=([1-9][0-9]*)[[:space:]]output= ]]; then
    stubborn_pid="${BASH_REMATCH[1]}"
fi

stubborn_stop_rc=0
stubborn_stop_stdout="$TMP_DIR/stubborn-stop.stdout"
stubborn_stop_stderr="$TMP_DIR/stubborn-stop.stderr"
XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record stop >"$stubborn_stop_stdout" 2>"$stubborn_stop_stderr" || stubborn_stop_rc=$?

stubborn_status_after="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record status
)"

if [[ "$stubborn_stop_rc" -eq 1 ]] \
    && [[ ! -s "$stubborn_stop_stdout" ]] \
    && grep -qF "did not exit after SIGINT" "$stubborn_stop_stderr" \
    && [[ -f "$RUNTIME_DIR/tycho-capture-record.pid" ]] \
    && [[ "$stubborn_status_after" == "$stubborn_start_out" ]]; then
    pass "record stop exits 1, preserves PID file, and keeps recording=1 when recorder ignores SIGINT"
else
    fail "stubborn recorder stop check failed (rc=$stubborn_stop_rc, pid_file=$([[ -f "$RUNTIME_DIR/tycho-capture-record.pid" ]] && echo 1 || echo 0), status='$stubborn_status_after', stderr='$(cat "$stubborn_stop_stderr")')"
fi

if [[ -n "$stubborn_pid" ]]; then
    kill -TERM "$stubborn_pid" 2>/dev/null || true
    kill -KILL "$stubborn_pid" 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        if ! kill -0 "$stubborn_pid" 2>/dev/null; then
            break
        fi
        sleep 0.05
    done
fi
rm -f "$RUNTIME_DIR/tycho-capture-record.pid"

# 9. Stale PID recovery
printf 'PID=999999\nOUTPUT=%s\n' "$REC_OUT" >"$RUNTIME_DIR/tycho-capture-record.pid"
stale_status="$(
    XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" \
    "$CAPTURE_BIN" record status
)"
if [[ "$stale_status" == "recording=0" && ! -e "$RUNTIME_DIR/tycho-capture-record.pid" ]]; then
    pass "stale PID file is removed by record status and reports recording=0"
else
    fail "stale PID recovery failed (out='$stale_status')"
fi

# 10. Symlink refusal at PID path
SYMLINK_TARGET="$TMP_DIR/do-not-touch.txt"
printf 'intact\n' >"$SYMLINK_TARGET"
ln -s "$SYMLINK_TARGET" "$RUNTIME_DIR/tycho-capture-record.pid"

assert_exit 1 "record status refuses symlink at PID path" \
    env XDG_RUNTIME_DIR="$RUNTIME_DIR" TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" record status
assert_exit 1 "record start refuses symlink at PID path" \
    env XDG_RUNTIME_DIR="$RUNTIME_DIR" TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" TYCHO_RECORDER_BIN="$MOCK_BIN_DIR/mock-wf-recorder" "$CAPTURE_BIN" record start --output "$REC_OUT"
assert_exit 1 "record stop refuses symlink at PID path" \
    env XDG_RUNTIME_DIR="$RUNTIME_DIR" TYCHO_SCREENSHOT_CONFIG="$CONF_FILE" "$CAPTURE_BIN" record stop

if [[ "$(cat "$SYMLINK_TARGET")" == "intact" ]]; then
    pass "symlink target at PID path remained untouched"
else
    fail "symlink target at PID path was modified"
fi
rm -f "$RUNTIME_DIR/tycho-capture-record.pid"

printf '\nSummary: %d passed, %d failed\n' "$PASSES" "$FAILURES"
if [[ "$FAILURES" -ne 0 ]]; then
    exit 1
fi
exit 0
