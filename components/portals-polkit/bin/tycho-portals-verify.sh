#!/usr/bin/env bash
set -euo pipefail

# Project-Tycho portals-polkit configuration & Polkit agent launcher self-test verifier.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COMPONENT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

PORTALS_CONF="$COMPONENT_DIR/config/tycho-portals.conf"
WLR_CONF="$COMPONENT_DIR/config/xdg-desktop-portal-wlr.conf"
POLKIT_UNIT="$COMPONENT_DIR/systemd/tycho-polkit-agent.service"
AGENT_BIN="$COMPONENT_DIR/bin/tycho-polkit-agent"
VERIFY_BIN="$COMPONENT_DIR/bin/tycho-portals-verify.sh"
README_FILE="$COMPONENT_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-portals-verify.sh --self-test | --help

Validates XDG Desktop Portal configs, systemd Polkit agent unit, script syntax,
dry-run resolution, missing-agent error handling, unknown-flag exit status,
and end-to-end mock Polkit agent exec invocation.
EOF
}

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

require_file() {
    local path="$1"
    [[ -f "$path" ]] || fail "missing required file: $path"
}

require_pattern() {
    local file="$1"
    local pattern="$2"
    local desc="$3"
    grep -Eq -- "$pattern" "$file" || fail "$file missing $desc (pattern: $pattern)"
}

run_self_test() {
    echo "[1/6] Checking required files and config/unit patterns..."
    require_file "$PORTALS_CONF"
    require_file "$WLR_CONF"
    require_file "$POLKIT_UNIT"
    require_file "$AGENT_BIN"
    require_file "$VERIFY_BIN"
    require_file "$README_FILE"
    [[ -x "$AGENT_BIN" ]] || fail "$AGENT_BIN is not executable"
    [[ -x "$VERIFY_BIN" ]] || fail "$VERIFY_BIN is not executable"

    # Validate tycho-portals.conf
    require_pattern "$PORTALS_CONF" '^\[preferred\]$' '[preferred] section'
    require_pattern "$PORTALS_CONF" '^default=gtk$' 'default=gtk'
    require_pattern "$PORTALS_CONF" '^org\.freedesktop\.impl\.portal\.ScreenCast=wlr$' 'ScreenCast=wlr'
    require_pattern "$PORTALS_CONF" '^org\.freedesktop\.impl\.portal\.Screenshot=wlr$' 'Screenshot=wlr'
    require_pattern "$PORTALS_CONF" '^org\.freedesktop\.impl\.portal\.Settings=gtk$' 'Settings=gtk'
    require_pattern "$PORTALS_CONF" '^org\.freedesktop\.impl\.portal\.Secret=gnome-keyring;oo7-portal$' 'Secret=gnome-keyring;oo7-portal'

    # Validate xdg-desktop-portal-wlr.conf
    require_pattern "$WLR_CONF" '^\[screencast\]$' '[screencast] section'
    require_pattern "$WLR_CONF" '^max_fps=60$' 'max_fps=60'
    require_pattern "$WLR_CONF" '^chooser_type=simple$' 'chooser_type=simple'
    require_pattern "$WLR_CONF" '^chooser_cmd=slurp -f %o -or$' 'chooser_cmd=slurp -f %o -or'

    # Validate tycho-polkit-agent.service
    require_pattern "$POLKIT_UNIT" '^\[Unit\]$' '[Unit] section'
    require_pattern "$POLKIT_UNIT" '^Description=Project-Tycho Polkit Authentication Agent$' 'Description'
    require_pattern "$POLKIT_UNIT" '^PartOf=tycho-session\.target$' 'PartOf=tycho-session.target'
    require_pattern "$POLKIT_UNIT" '^After=tycho-session\.target$' 'After=tycho-session.target'
    require_pattern "$POLKIT_UNIT" '^\[Service\]$' '[Service] section'
    require_pattern "$POLKIT_UNIT" '^Type=simple$' 'Type=simple'
    require_pattern "$POLKIT_UNIT" '^ExecStart=/usr/bin/tycho-polkit-agent$' 'ExecStart=/usr/bin/tycho-polkit-agent'
    require_pattern "$POLKIT_UNIT" '^Restart=on-failure$' 'Restart=on-failure'
    require_pattern "$POLKIT_UNIT" '^RestartSec=2$' 'RestartSec=2'
    require_pattern "$POLKIT_UNIT" '^\[Install\]$' '[Install] section'
    require_pattern "$POLKIT_UNIT" '^WantedBy=tycho-session\.target$' 'WantedBy=tycho-session.target'

    echo "[2/6] Checking bash syntax..."
    bash -n "$AGENT_BIN"
    bash -n "$VERIFY_BIN"

    TEST_TMP="$(mktemp -d "${TMPDIR:-/tmp}/tycho-portals-verify.XXXXXX")"
    cleanup_verify_tmp() {
        if [[ -n "${TEST_TMP:-}" ]]; then
            rm -rf -- "$TEST_TMP"
        fi
    }
    trap 'cleanup_verify_tmp' EXIT

    local mock_agent="$TEST_TMP/mock-polkit-agent"
    local marker_file="$TEST_TMP/invoked.marker"
    cat >"$mock_agent" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'invoked:%s\n' "$$" >"${TYCHO_MOCK_MARKER:?missing TYCHO_MOCK_MARKER}"
EOF
    chmod 0755 "$mock_agent"

    echo "[3/6] Verifying tycho-polkit-agent --dry-run with mock TYCHO_POLKIT_AGENT..."
    local dry_out
    dry_out="$(TYCHO_POLKIT_AGENT="$mock_agent" TYCHO_MOCK_MARKER="$marker_file" "$AGENT_BIN" --dry-run)"
    [[ "$dry_out" == "agent_cmd=$mock_agent" ]] \
        || fail "unexpected --dry-run output: got '$dry_out', expected 'agent_cmd=$mock_agent'"
    [[ ! -e "$marker_file" ]] \
        || fail "--dry-run must not execute the resolved agent"

    echo "[4/6] Verifying missing TYCHO_POLKIT_AGENT fails non-zero without silent fallback..."
    local missing_rc=0
    local missing_err=""
    missing_err="$(TYCHO_POLKIT_AGENT="$TEST_TMP/does-not-exist-agent" "$AGENT_BIN" --dry-run 2>&1 >/dev/null)" || missing_rc=$?
    [[ "$missing_rc" -eq 1 ]] \
        || fail "expected exit 1 for nonexistent TYCHO_POLKIT_AGENT, got $missing_rc"
    [[ -n "$missing_err" ]] \
        || fail "expected actionable stderr for nonexistent TYCHO_POLKIT_AGENT"

    local nonexec_agent="$TEST_TMP/nonexec-agent"
    printf '#!/usr/bin/env bash\nexit 0\n' >"$nonexec_agent"
    chmod 0644 "$nonexec_agent"
    local nonexec_rc=0
    TYCHO_POLKIT_AGENT="$nonexec_agent" "$AGENT_BIN" --dry-run >/dev/null 2>&1 || nonexec_rc=$?
    [[ "$nonexec_rc" -eq 1 ]] \
        || fail "expected exit 1 for non-executable TYCHO_POLKIT_AGENT, got $nonexec_rc"

    echo "[5/6] Verifying --help and unknown-flag exit code 2..."
    "$AGENT_BIN" --help >/dev/null
    "$AGENT_BIN" -h >/dev/null
    local bad_flag_rc=0
    "$AGENT_BIN" --unknown-flag >/dev/null 2>&1 || bad_flag_rc=$?
    [[ "$bad_flag_rc" -eq 2 ]] \
        || fail "expected exit 2 for unknown flag, got $bad_flag_rc"

    echo "[6/6] Verifying live exec invocation of mock Polkit agent..."
    TYCHO_POLKIT_AGENT="$mock_agent" TYCHO_MOCK_MARKER="$marker_file" "$AGENT_BIN"
    [[ -f "$marker_file" ]] \
        || fail "live exec did not invoke mock agent (missing marker: $marker_file)"
    grep -Eq '^invoked:[0-9]+$' "$marker_file" \
        || fail "unexpected marker contents: $(cat "$marker_file")"

    echo "PASS: portals-polkit self-test completed."
}

if [[ $# -eq 0 ]]; then
    usage >&2
    exit 2
fi

case "$1" in
    --self-test)
        shift
        if [[ $# -ne 0 ]]; then
            echo "tycho-portals-verify.sh: unexpected extra arguments: $*" >&2
            usage >&2
            exit 2
        fi
        run_self_test
        ;;
    -h|--help)
        usage
        exit 0
        ;;
    *)
        echo "tycho-portals-verify.sh: unrecognized argument: $1" >&2
        usage >&2
        exit 2
        ;;
esac
