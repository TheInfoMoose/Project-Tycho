#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho clipboard integration.

usage() {
    cat <<'EOF'
Usage: tycho-clipboard-verify.sh [--self-test] [--help|-h]

Validates clipboard.conf, tycho-clipboard.service, script syntax/permissions,
tycho-clipboard-daemon dry-run and live SIGTERM child teardown, and
tycho-clipboard-ctl list/pick/copy-id/clear workflows using offline mocks.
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
            echo "tycho-clipboard-verify.sh: unrecognized argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$RUN_SELF_TEST" -ne 1 ]]; then
    echo "tycho-clipboard-verify.sh: pass --self-test to run verification checks" >&2
    exit 2
fi

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
CONF_FILE="$COMP_DIR/config/clipboard.conf"
SERVICE_FILE="$COMP_DIR/systemd/tycho-clipboard.service"
DAEMON_BIN="$SCRIPT_DIR/tycho-clipboard-daemon"
CTL_BIN="$SCRIPT_DIR/tycho-clipboard-ctl"
VERIFY_BIN="$SCRIPT_DIR/tycho-clipboard-verify.sh"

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

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf -- "$TMP_DIR"
}
trap cleanup EXIT

# 1. Validate clipboard.conf
if [[ -f "$CONF_FILE" ]]; then
    assert_grep '/etc/tycho/clipboard\.conf' "$CONF_FILE" "clipboard.conf documents /etc/tycho/clipboard.conf install target"
    assert_grep '^TYCHO_CLIPBOARD_WL_PASTE="wl-paste"$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_WL_PASTE"
    assert_grep '^TYCHO_CLIPBOARD_WL_COPY="wl-copy"$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_WL_COPY"
    assert_grep '^TYCHO_CLIPBOARD_STORE_BIN="cliphist"$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_STORE_BIN"
    assert_grep '^TYCHO_CLIPBOARD_MAX_ITEMS="200"$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_MAX_ITEMS"
    assert_grep '^TYCHO_CLIPBOARD_WATCH_IMAGES="1"$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_WATCH_IMAGES"
    assert_grep '^TYCHO_CLIPBOARD_PICKER_CMD=""$' "$CONF_FILE" "clipboard.conf defines TYCHO_CLIPBOARD_PICKER_CMD"
else
    fail "clipboard.conf exists at $CONF_FILE"
fi

# 2. Validate tycho-clipboard.service
if [[ -f "$SERVICE_FILE" ]]; then
    assert_grep '^Description=Project-Tycho Wayland Clipboard Persistence Daemon$' "$SERVICE_FILE" "service has expected Description"
    assert_grep '^PartOf=tycho-session\.target$' "$SERVICE_FILE" "service binds PartOf=tycho-session.target"
    assert_grep '^After=tycho-session\.target$' "$SERVICE_FILE" "service orders After=tycho-session.target"
    assert_grep '^Type=simple$' "$SERVICE_FILE" "service uses Type=simple"
    assert_grep '^ExecStart=/usr/bin/tycho-clipboard-daemon$' "$SERVICE_FILE" "service ExecStart points to /usr/bin/tycho-clipboard-daemon"
    assert_grep '^Restart=on-failure$' "$SERVICE_FILE" "service sets Restart=on-failure"
    assert_grep '^RestartSec=2$' "$SERVICE_FILE" "service sets RestartSec=2"
    assert_grep '^WantedBy=tycho-session\.target$' "$SERVICE_FILE" "service WantedBy=tycho-session.target"
else
    fail "tycho-clipboard.service exists at $SERVICE_FILE"
fi

# 3. Validate bash -n and executable permissions on all 3 scripts
for script in "$DAEMON_BIN" "$CTL_BIN" "$VERIFY_BIN"; do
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

# 4. Daemon --dry-run and argument/config validation
if env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" "$DAEMON_BIN" --help >/dev/null 2>&1; then
    pass "tycho-clipboard-daemon --help exits 0"
else
    fail "tycho-clipboard-daemon --help exits 0"
fi

rc=0
env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" "$DAEMON_BIN" --bogus >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 ]]; then
    pass "tycho-clipboard-daemon rejects unknown flag with exit 2"
else
    fail "tycho-clipboard-daemon rejects unknown flag with exit 2 (got $rc)"
fi

dry_img1="$(env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" TYCHO_CLIPBOARD_WATCH_IMAGES=1 "$DAEMON_BIN" --dry-run)"
if [[ "$dry_img1" == *"text_watch_cmd=wl-paste --type text --watch cliphist -max-items 200 store"* ]] &&
   [[ "$dry_img1" == *"image_watch_cmd=wl-paste --type image --watch cliphist -max-items 200 store"* ]]; then
    pass "tycho-clipboard-daemon --dry-run (WATCH_IMAGES=1) prints text and image watch commands"
else
    fail "tycho-clipboard-daemon --dry-run (WATCH_IMAGES=1) output mismatch: $dry_img1"
fi

dry_img0="$(env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" TYCHO_CLIPBOARD_WATCH_IMAGES=0 "$DAEMON_BIN" --dry-run)"
if [[ "$dry_img0" == *"text_watch_cmd=wl-paste --type text --watch cliphist -max-items 200 store"* ]] &&
   [[ "$dry_img0" != *"image_watch_cmd="* ]]; then
    pass "tycho-clipboard-daemon --dry-run (WATCH_IMAGES=0) prints only text watch command"
else
    fail "tycho-clipboard-daemon --dry-run (WATCH_IMAGES=0) output mismatch: $dry_img0"
fi

rc=0
env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" TYCHO_CLIPBOARD_MAX_ITEMS=0 "$DAEMON_BIN" --dry-run >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 ]]; then
    pass "tycho-clipboard-daemon rejects MAX_ITEMS=0 with exit 2"
else
    fail "tycho-clipboard-daemon rejects MAX_ITEMS=0 with exit 2 (got $rc)"
fi

rc=0
env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" TYCHO_CLIPBOARD_WATCH_IMAGES=2 "$DAEMON_BIN" --dry-run >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 ]]; then
    pass "tycho-clipboard-daemon rejects WATCH_IMAGES=2 with exit 2"
else
    fail "tycho-clipboard-daemon rejects WATCH_IMAGES=2 with exit 2 (got $rc)"
fi

# 5. Live mock watcher spawn + SIGTERM teardown (zero leaked child PIDs)
MOCK_BIN_DIR="$TMP_DIR/mock-bin"
mkdir -p "$MOCK_BIN_DIR"
WATCHER_PIDS_FILE="$TMP_DIR/watcher.pids"
WATCHER_ARGS_FILE="$TMP_DIR/watcher.args"

cat >"$MOCK_BIN_DIR/mock-wl-paste" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$$" >> "$TYCHO_TEST_PIDS_FILE"
printf '%s\n' "$*" >> "$TYCHO_TEST_ARGS_FILE"
exec sleep 60
EOF
chmod +x "$MOCK_BIN_DIR/mock-wl-paste"

: >"$WATCHER_PIDS_FILE"
: >"$WATCHER_ARGS_FILE"

env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_WL_PASTE="$MOCK_BIN_DIR/mock-wl-paste" \
    TYCHO_CLIPBOARD_WATCH_IMAGES=1 \
    TYCHO_TEST_PIDS_FILE="$WATCHER_PIDS_FILE" \
    TYCHO_TEST_ARGS_FILE="$WATCHER_ARGS_FILE" \
    "$DAEMON_BIN" &
DAEMON_PID=$!

waited=0
while (( waited < 60 )); do
    if [[ "$(wc -l < "$WATCHER_PIDS_FILE")" -ge 2 ]]; then
        break
    fi
    sleep 0.05
    waited=$((waited + 1))
done

recorded_count="$(wc -l < "$WATCHER_PIDS_FILE")"
if [[ "$recorded_count" -eq 2 ]]; then
    pass "tycho-clipboard-daemon spawned 2 live watchers (text + image)"
else
    fail "tycho-clipboard-daemon expected 2 live watchers, got $recorded_count"
fi

if grep -q -- '--type text --watch cliphist -max-items 200 store' "$WATCHER_ARGS_FILE" &&
   grep -q -- '--type image --watch cliphist -max-items 200 store' "$WATCHER_ARGS_FILE"; then
    pass "tycho-clipboard-daemon passed expected watcher arguments"
else
    fail "tycho-clipboard-daemon watcher arguments mismatch"
fi

kill -TERM "$DAEMON_PID" 2>/dev/null || true
daemon_rc=0
wait "$DAEMON_PID" || daemon_rc=$?
if [[ "$daemon_rc" -eq 0 ]]; then
    pass "tycho-clipboard-daemon exited cleanly on SIGTERM"
else
    fail "tycho-clipboard-daemon SIGTERM exit status expected 0, got $daemon_rc"
fi

leaked=0
while IFS= read -r wpid; do
    [[ -z "$wpid" ]] && continue
    if kill -0 "$wpid" 2>/dev/null; then
        leaked=$((leaked + 1))
        kill -KILL "$wpid" 2>/dev/null || true
    fi
done <"$WATCHER_PIDS_FILE"

if [[ "$leaked" -eq 0 ]]; then
    pass "tycho-clipboard-daemon SIGTERM teardown left zero leaked child watcher PIDs"
else
    fail "tycho-clipboard-daemon SIGTERM teardown leaked $leaked child watcher PID(s)"
fi

# 5b. Live mock watcher unexpected failure exits non-zero and reaps sibling
cat >"$MOCK_BIN_DIR/mock-wl-paste-fail" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$$" >> "$TYCHO_TEST_FAIL_PIDS_FILE"
if [[ "$*" == *"--type image"* ]]; then
    exit 17
fi
exec sleep 60
EOF
chmod +x "$MOCK_BIN_DIR/mock-wl-paste-fail"

FAIL_PIDS_FILE="$TMP_DIR/watcher-fail.pids"
: >"$FAIL_PIDS_FILE"
fail_rc=0
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_WL_PASTE="$MOCK_BIN_DIR/mock-wl-paste-fail" \
    TYCHO_CLIPBOARD_WATCH_IMAGES=1 \
    TYCHO_TEST_FAIL_PIDS_FILE="$FAIL_PIDS_FILE" \
    "$DAEMON_BIN" >/dev/null 2>&1 || fail_rc=$?

if [[ "$fail_rc" -ne 0 ]]; then
    pass "tycho-clipboard-daemon exits non-zero when a watcher fails unexpectedly (exit $fail_rc)"
else
    fail "tycho-clipboard-daemon should exit non-zero on watcher failure"
fi

leaked_fail=0
while IFS= read -r wpid; do
    [[ -z "$wpid" ]] && continue
    if kill -0 "$wpid" 2>/dev/null; then
        leaked_fail=$((leaked_fail + 1))
        kill -KILL "$wpid" 2>/dev/null || true
    fi
done <"$FAIL_PIDS_FILE"
if [[ "$leaked_fail" -eq 0 ]]; then
    pass "tycho-clipboard-daemon reaped sibling watcher after unexpected watcher exit"
else
    fail "tycho-clipboard-daemon leaked $leaked_fail sibling watcher(s) on failure"
fi

# 6. tycho-clipboard-ctl mock end-to-end tests
CLIPBOARD_STATE="$TMP_DIR/clipboard.state"
WIPE_MARKER="$TMP_DIR/store.wiped"
CLEAR_MARKER="$TMP_DIR/clipboard.cleared"

cat >"$MOCK_BIN_DIR/mock-cliphist" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
    list)
        printf '101\talpha entry\n'
        printf '102\tbeta entry\n'
        ;;
    decode)
        line="$(cat)"
        case "$line" in
            101*|"101")
                printf 'DECODED:alpha payload'
                ;;
            102*|"102")
                printf 'DECODED:beta payload'
                ;;
            *)
                printf 'DECODED:%s' "$line"
                ;;
        esac
        ;;
    wipe)
        printf 'wiped\n' > "$TYCHO_TEST_WIPE_MARKER"
        ;;
    *)
        echo "mock-cliphist: unexpected arg: ${1:-}" >&2
        exit 2
        ;;
esac
EOF
chmod +x "$MOCK_BIN_DIR/mock-cliphist"

cat >"$MOCK_BIN_DIR/mock-wl-copy" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "--clear" ]]; then
    : > "$TYCHO_TEST_CLIPBOARD_STATE"
    printf 'cleared\n' > "$TYCHO_TEST_CLEAR_MARKER"
    exit 0
fi
cat > "$TYCHO_TEST_CLIPBOARD_STATE"
EOF
chmod +x "$MOCK_BIN_DIR/mock-wl-copy"

cat >"$MOCK_BIN_DIR/mock-picker-cancel" <<'EOF'
#!/usr/bin/env bash
cat >/dev/null
exit 1
EOF
chmod +x "$MOCK_BIN_DIR/mock-picker-cancel"

cat >"$MOCK_BIN_DIR/mock-picker-fail" <<'EOF'
#!/usr/bin/env bash
cat >/dev/null
exit 2
EOF
chmod +x "$MOCK_BIN_DIR/mock-picker-fail"

cat >"$MOCK_BIN_DIR/mock-picker-select" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
grep '^102'
EOF
chmod +x "$MOCK_BIN_DIR/mock-picker-select"

if env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" "$CTL_BIN" --help >/dev/null 2>&1; then
    pass "tycho-clipboard-ctl --help exits 0"
else
    fail "tycho-clipboard-ctl --help exits 0"
fi

rc=0
env -i PATH="$PATH" TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" "$CTL_BIN" unknown-subcmd >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 ]]; then
    pass "tycho-clipboard-ctl rejects unknown subcommand with exit 2"
else
    fail "tycho-clipboard-ctl rejects unknown subcommand with exit 2 (got $rc)"
fi

# 6a. list
list_out="$(env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    "$CTL_BIN" list)"
if [[ "$list_out" == *$'101\talpha entry'* && "$list_out" == *$'102\tbeta entry'* ]]; then
    pass "tycho-clipboard-ctl list returns history entries from store"
else
    fail "tycho-clipboard-ctl list output mismatch: $list_out"
fi

# 6b. pick with unconfigured picker
rc=0
err_msg="$(env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    "$CTL_BIN" pick 2>&1)" || rc=$?
if [[ "$rc" -eq 1 && "$err_msg" == *"TYCHO_CLIPBOARD_PICKER_CMD"* ]]; then
    pass "tycho-clipboard-ctl pick exits 1 with TYCHO_CLIPBOARD_PICKER_CMD diagnostic when unconfigured"
else
    fail "tycho-clipboard-ctl pick unconfigured check failed (rc=$rc, msg=$err_msg)"
fi

# 6c. pick --dry-run
dry_pick="$(env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_PICKER_CMD="fuzzel --dmenu" \
    "$CTL_BIN" pick --dry-run)"
if [[ "$dry_pick" == "pick_pipeline=cliphist list | fuzzel --dmenu | cliphist decode | wl-copy" ]]; then
    pass "tycho-clipboard-ctl pick --dry-run prints resolved pick_pipeline"
else
    fail "tycho-clipboard-ctl pick --dry-run mismatch: $dry_pick"
fi

# 6d. pick cancelled leaves clipboard untouched
printf 'INITIAL_CLIPBOARD' > "$CLIPBOARD_STATE"
rc=0
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_CLIPBOARD_PICKER_CMD="$MOCK_BIN_DIR/mock-picker-cancel" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    "$CTL_BIN" pick || rc=$?
if [[ "$rc" -eq 0 && "$(cat "$CLIPBOARD_STATE")" == "INITIAL_CLIPBOARD" ]]; then
    pass "tycho-clipboard-ctl pick cancellation exits 0 and leaves clipboard untouched"
else
    fail "tycho-clipboard-ctl pick cancellation failed (rc=$rc, state=$(cat "$CLIPBOARD_STATE"))"
fi

# 6d2. pick with missing picker binary exits 127 and leaves clipboard untouched
printf 'INITIAL_CLIPBOARD' > "$CLIPBOARD_STATE"
rc=0
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_CLIPBOARD_PICKER_CMD="/nonexistent/picker-bin" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    "$CTL_BIN" pick >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 127 && "$(cat "$CLIPBOARD_STATE")" == "INITIAL_CLIPBOARD" ]]; then
    pass "tycho-clipboard-ctl pick propagates exit 127 on missing picker binary without modifying clipboard"
else
    fail "tycho-clipboard-ctl pick missing picker check failed (rc=$rc, state=$(cat "$CLIPBOARD_STATE"))"
fi

# 6d3. pick with failing picker (exit 2, empty stdout) exits 2 and leaves clipboard untouched
printf 'INITIAL_CLIPBOARD' > "$CLIPBOARD_STATE"
rc=0
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_CLIPBOARD_PICKER_CMD="$MOCK_BIN_DIR/mock-picker-fail" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    "$CTL_BIN" pick >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 && "$(cat "$CLIPBOARD_STATE")" == "INITIAL_CLIPBOARD" ]]; then
    pass "tycho-clipboard-ctl pick propagates exit 2 on failing picker without modifying clipboard"
else
    fail "tycho-clipboard-ctl pick failing picker check failed (rc=$rc, state=$(cat "$CLIPBOARD_STATE"))"
fi

# 6e. pick valid selection decodes into wl-copy
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_CLIPBOARD_PICKER_CMD="$MOCK_BIN_DIR/mock-picker-select" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    "$CTL_BIN" pick
if [[ "$(cat "$CLIPBOARD_STATE")" == "DECODED:beta payload" ]]; then
    pass "tycho-clipboard-ctl pick decodes selected entry into wl-copy"
else
    fail "tycho-clipboard-ctl pick decode mismatch: $(cat "$CLIPBOARD_STATE")"
fi

# 6f. copy-id
rc=0
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    "$CTL_BIN" copy-id "" >/dev/null 2>&1 || rc=$?
if [[ "$rc" -eq 2 ]]; then
    pass "tycho-clipboard-ctl copy-id rejects empty argument with exit 2"
else
    fail "tycho-clipboard-ctl copy-id empty argument expected exit 2, got $rc"
fi

env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    "$CTL_BIN" copy-id "101"
if [[ "$(cat "$CLIPBOARD_STATE")" == "DECODED:alpha payload" ]]; then
    pass "tycho-clipboard-ctl copy-id decodes specified ID into wl-copy"
else
    fail "tycho-clipboard-ctl copy-id decode mismatch: $(cat "$CLIPBOARD_STATE")"
fi

# 6g. clear
rm -f "$WIPE_MARKER" "$CLEAR_MARKER"
env -i PATH="$PATH" \
    TYCHO_CLIPBOARD_CONFIG="$CONF_FILE" \
    TYCHO_CLIPBOARD_STORE_BIN="$MOCK_BIN_DIR/mock-cliphist" \
    TYCHO_CLIPBOARD_WL_COPY="$MOCK_BIN_DIR/mock-wl-copy" \
    TYCHO_TEST_CLIPBOARD_STATE="$CLIPBOARD_STATE" \
    TYCHO_TEST_WIPE_MARKER="$WIPE_MARKER" \
    TYCHO_TEST_CLEAR_MARKER="$CLEAR_MARKER" \
    "$CTL_BIN" clear
if [[ -f "$WIPE_MARKER" && -f "$CLEAR_MARKER" && ! -s "$CLIPBOARD_STATE" ]]; then
    pass "tycho-clipboard-ctl clear wipes store and clears Wayland clipboard"
else
    fail "tycho-clipboard-ctl clear did not complete both wipe and --clear"
fi

printf '\nSummary: %d passed, %d failed\n' "$PASSES" "$FAILURES"
if [[ "$FAILURES" -ne 0 ]]; then
    exit 1
fi
exit 0
