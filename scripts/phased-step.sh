#!/usr/bin/env bash
# ==============================================================================
# phased-step.sh — step gate for the phased workflow (Hydrogen orchestrates,
# Neon codes, phase-review reviews per phase). Generic copy shipped with the
# `phased-workflow` AGY skill. Pure bash/awk (zero external script runtimes).
#
#   phased-step.sh pregate   <ID>                 run the step's PRE_GATE (exit = its exit)
#   phased-step.sh start     <ID>                 snapshot before Neon starts
#   phased-step.sh check     <ID> [--no-gate]     verify scope, tracker, amendment, POST_GATE
#   phased-step.sh commit    <ID>                 commit a step whose last check passed
#   phased-step.sh defer     <ID> --reason "<r>"  save attempt, restore tree, park the task
#   phased-step.sh status                         phase log + early-stop verdict (exit 3 = stop)
#   phased-step.sh new-phase                      rotate the phase log, write .orrery/phase.toml (phase-plan, after approval)
#
# Options for every mode: --plan <path> (default $PHASED_PLAN, else
# STEPPED_IMPLEMENTATION_PLAN.md). The plan header must say "**Workflow:** phased"
# and carry "**Base gate:** `...`" and "**Forbidden paths:** `...`" lines.
#
# `check` fails (exit 1) when, compared with the `start` snapshot:
#   - HEAD moved, or the plan file changed;
#   - a path changed outside ALLOWED_FILES (+ Cargo.lock if listed, + amendment
#     extra_files, + .phased/amendments/<ID>.toml), or hit a forbidden glob;
#   - .tracker/ changed other than new items with status "pending" and index
#     files (project.toml, phase.toml, scope.toml, .timer.toml);
#   - the amendment breaks a limit (references/amendments.md) or changed after
#     its first use;
#   - POST_GATE (or the amendment's post_gate) exits non-zero.
# On PASS it stamps the tree; `commit` refuses unless the tree still matches.
#
# `defer` restores only the step's own paths (ALLOWED_FILES, Cargo.lock if
# listed, the amendment's extra_files and the amendment file). Anything else
# that changed since `start` is listed as "not restored" and left as it is.
#
# `new-phase` also writes .orrery/phase.toml (when .orrery/ exists) from the
# plan's "### Up Next" rows, in table order: `**STEP <ID>**` rows become step
# entries (with the open neb task whose source_ref is "STEP <ID>" as `item`),
# `**[USER] <ID>**` rows become user entries titled from the Scope column. No
# rows removes the file, so Orrery falls back to the whole plan.
# State lives in .git/phased/ (never tracked). Exit 2 = usage/setup error.
# ==============================================================================
set -euo pipefail

usage() {
    sed -n '8,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
    exit 2
}

[[ $# -ge 1 ]] || usage
MODE="$1"
shift
STEP_ID=""
case "$MODE" in
    pregate | start | check | commit | defer)
        [[ $# -ge 1 ]] || usage
        STEP_ID="$1"
        shift
        [[ "$STEP_ID" =~ ^[0-9]+[A-Z]*$ ]] || { echo "STEP_ID must look like 13A, 25 or 7AB" >&2; exit 2; }
        ;;
    status | new-phase) ;;
    *) usage ;;
esac
RUN_GATE=1
REASON=""
PLAN="${PHASED_PLAN:-STEPPED_IMPLEMENTATION_PLAN.md}"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-gate) RUN_GATE=0 ;;
        --plan)
            [[ $# -ge 2 ]] || usage
            PLAN="$2"
            shift
            ;;
        --reason)
            [[ $# -ge 2 ]] || usage
            REASON="$2"
            shift
            ;;
        *) usage ;;
    esac
    shift
done

ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" ||
    { echo "not inside a git repo (run from the target repo)" >&2; exit 2; }
cd "$ROOT"
[[ -f "$PLAN" ]] || { echo "missing plan file $PLAN (repo root: $ROOT)" >&2; exit 2; }
grep -qE '^\*\*Workflow:\*\*[[:space:]]+phased\b' "$PLAN" ||
    { echo "$PLAN has no '**Workflow:** phased' header line; this repo isn't on the phased workflow" >&2; exit 2; }

STATE="$(git rev-parse --git-dir)/phased"
LOG="${STATE}/log"
CURRENT="${STATE}/current"
mkdir -p "$STATE"

header_value() { # first `...` on the "**<name>:**" header line
    sed -nE "s/^\*\*$1:\*\*[[:space:]]+\`([^\`]*)\`.*/\1/p" "$PLAN" | head -n1
}
BASE_GATE="$(header_value 'Base gate')"
FORBIDDEN_RAW="$(header_value 'Forbidden paths')"
[[ "$FORBIDDEN_RAW" == "none" || "$FORBIDDEN_RAW" == \<* ]] && FORBIDDEN_RAW=""
[[ -n "${PHASED_FORBIDDEN:-}" ]] && FORBIDDEN_RAW="${FORBIDDEN_RAW:+${FORBIDDEN_RAW}:}${PHASED_FORBIDDEN}"
IFS=':' read -r -a FORBIDDEN <<<"$FORBIDDEN_RAW"

log_line() { printf '%s\t%s\t%s\t%s\t%s\n' "$(date -u +%FT%TZ)" "$1" "$2" "$3" "$4" >>"$LOG"; }

toml_quote() {
    local v="$1"
    v="${v//\\/\\\\}"
    v="${v//\"/\\\"}"
    printf '"%s"' "$v"
}

# Parse [item] metadata from one item.toml -> prints "<id>\t<status>\t<source_ref>\t<scope_ref>"
parse_item_toml() {
    local f="$1"
    [[ -r "$f" ]] || { echo "error reading ${f}: permission denied or missing" >&2; return 1; }
    awk '
        function trim(s) { gsub(/^[[:space:]]+|[[:space:]]+$/, "", s); return s }
        function unq(s,    out, i, n, ch, nxt) {
            s = trim(s)
            if (substr(s, 1, 1) == "\"" && substr(s, length(s), 1) == "\"" && length(s) >= 2) {
                s = substr(s, 2, length(s) - 2)
                out = ""
                n = length(s)
                for (i = 1; i <= n; i++) {
                    ch = substr(s, i, 1)
                    if (ch == "\\" && i < n) {
                        nxt = substr(s, i + 1, 1)
                        if (nxt == "n") out = out "\n"
                        else if (nxt == "t") out = out "\t"
                        else out = out nxt
                        i++
                    } else {
                        out = out ch
                    }
                }
                return out
            }
            if (substr(s, 1, 1) == "'"'"'" && substr(s, length(s), 1) == "'"'"'" && length(s) >= 2) {
                return substr(s, 2, length(s) - 2)
            }
            return s
        }
        BEGIN { in_item = 0; saw_item = 0; id = ""; status = ""; sref = ""; scope = "" }
        /^[[:space:]]*(#|$)/ { next }
        /^[[:space:]]*\[/ {
            sec = trim($0)
            if (sec ~ /^\[item\]([[:space:]]*#.*)?$/) {
                in_item = 1
                saw_item = 1
            } else {
                in_item = 0
            }
            next
        }
        in_item && /^[[:space:]]*[A-Za-z0-9_]+[[:space:]]*=/ {
            eq = index($0, "=")
            k = trim(substr($0, 1, eq - 1))
            v = unq(substr($0, eq + 1))
            if (k == "id") id = v
            else if (k == "status") status = v
            else if (k == "source_ref") sref = v
            else if (k == "scope_ref") scope = v
        }
        END {
            if (!saw_item && NR > 0) exit 1
            printf "%s\t%s\t%s\t%s\n", id, status, sref, scope
        }
    ' "$f" || { echo "error reading ${f}: invalid item.toml" >&2; return 1; }
}

# --- status / new-phase (no step) -------------------------------------------------
if [[ "$MODE" == "status" ]]; then
    STEPS="$(grep -cE '^\|[[:space:]]*[0-9]+[[:space:]]*\|[[:space:]]*\*\*STEP [0-9]+[A-Z]*\*\*' "$PLAN" || true)"
    DEFERRED=0
    [[ -f "$LOG" ]] && DEFERRED="$(awk -F'\t' '$3 == "deferred"' "$LOG" | wc -l)"
    LIMIT=$(((STEPS + 2) / 3))
    ((LIMIT < 2)) && LIMIT=2
    STOP=0
    ((DEFERRED > LIMIT)) && STOP=1
    echo "Phase log (${LOG}):"
    if [[ -s "$LOG" ]]; then column -t -s $'\t' "$LOG" | sed 's/^/  /'; else echo "  (empty)"; fi
    [[ -f "$CURRENT" ]] && echo "In flight: STEP $(cat "$CURRENT")"
    echo "DEFERRED=${DEFERRED} STEPS=${STEPS} LIMIT=${LIMIT} STOP=${STOP}"
    [[ "$STOP" -eq 1 ]] && { echo "Early stop: deferrals exceed the limit; hand the phase to phase-review."; exit 3; }
    exit 0
fi
if [[ "$MODE" == "new-phase" ]]; then
    [[ -f "$CURRENT" ]] && { echo "STEP $(cat "$CURRENT") is still in flight; commit or defer it first" >&2; exit 2; }
    if [[ -s "$LOG" ]]; then
        mv "$LOG" "${LOG}.$(date -u +%Y%m%dT%H%M%SZ)"
        echo "Phase log rotated."
    else
        echo "Phase log already empty."
    fi
    [[ -d .orrery ]] || exit 0

    mapfile -t UP_NEXT_ROWS < <(awk '
        function trim(s) { gsub(/^[[:space:]]+|[[:space:]]+$/, "", s); return s }
        BEGIN { in_up = 0 }
        /^### / {
            if (in_up) exit
            if (trim($0) == "### Up Next") in_up = 1
            next
        }
        !in_up || !/^\|/ { next }
        {
            line = trim($0)
            sub(/^\|/, "", line)
            sub(/\|$/, "", line)
            n = split(line, raw, "|")
            if (n < 2) next
            c0 = trim(raw[1])
            c1 = trim(raw[2])
            c3 = (n >= 4) ? trim(raw[4]) : ""
            if (c0 !~ /^[0-9]+$/) next
            if (c1 ~ /^\*\*STEP [0-9]+[A-Z]*\*\*$/) {
                ident = c1
                sub(/^\*\*STEP /, "", ident)
                sub(/\*\*$/, "", ident)
                printf "step\t%s\t\n", ident
            } else if (c1 ~ /^\*\*\[USER\] [A-Za-z0-9_-]+\*\*$/) {
                ident = c1
                sub(/^\*\*\[USER\] /, "", ident)
                sub(/\*\*$/, "", ident)
                gsub(/`|\*\*/, "", c3)
                printf "user\t%s\t%s\n", ident, c3
            }
        }
    ' "$PLAN")

    OUT_FILE=".orrery/phase.toml"
    if [[ ${#UP_NEXT_ROWS[@]} -eq 0 ]]; then
        if [[ -f "$OUT_FILE" ]]; then
            rm -f "$OUT_FILE"
            echo "Up Next is empty: removed .orrery/phase.toml (Orrery runs the whole plan)."
        else
            echo "Up Next is empty: no .orrery/phase.toml written."
        fi
        exit 0
    fi

    declare -A STEP_TASKS=()
    if [[ -d .tracker ]]; then
        while IFS= read -r item_file; do
            [[ -n "$item_file" ]] || continue
            item_line="$(parse_item_toml "$item_file")" || exit 1
            IFS=$'\t' read -r tid tstatus tsref _ <<<"$item_line"
            if [[ "$tsref" == "STEP "* && "$tstatus" != "closed" && -n "$tid" ]]; then
                step_key="${tsref#STEP }"
                [[ -n "${STEP_TASKS[$step_key]:-}" ]] || STEP_TASKS["$step_key"]="$tid"
            fi
        done < <(find .tracker -name 'item.toml' -type f | LC_ALL=C sort)
    fi

    PHASE_ID="$(sed -nE 's/^\*\*Phase goal \(Phase ([A-Za-z0-9._-]+)\b.*/\1/p' "$PLAN" | head -n1)"
    TMP_PHASE="$(mktemp "${OUT_FILE%/*}/.phase.toml.XXXXXX")"
    cleanup_tmp_phase() { rm -f "$TMP_PHASE"; }
    trap cleanup_tmp_phase EXIT
    {
        echo "# Written by phased-step.sh new-phase from the plan's Up Next table."
        echo "# Regenerated every phase; edits here are lost."
        if [[ -n "$PHASE_ID" ]]; then
            printf 'phase = %s\n' "$(toml_quote "$PHASE_ID")"
        fi
        ROW_IDS=()
        for row in "${UP_NEXT_ROWS[@]}"; do
            IFS=$'\t' read -r rkind rident rtitle <<<"$row"
            ROW_IDS+=("$rident")
            echo
            echo "[[queue]]"
            printf '%s = %s\n' "$rkind" "$(toml_quote "$rident")"
            if [[ "$rkind" == "step" && -n "${STEP_TASKS[$rident]:-}" ]]; then
                printf 'item = %s\n' "$(toml_quote "${STEP_TASKS[$rident]}")"
            fi
            if [[ "$rkind" == "user" && -n "$rtitle" ]]; then
                printf 'title = %s\n' "$(toml_quote "$rtitle")"
            fi
        done
    } >"$TMP_PHASE"
    mv -f "$TMP_PHASE" "$OUT_FILE"
    trap - EXIT

    COUNT=${#UP_NEXT_ROWS[@]}
    NOUN="entries"
    ((COUNT == 1)) && NOUN="entry"
    JOINED_IDS=""
    for row in "${UP_NEXT_ROWS[@]}"; do
        IFS=$'\t' read -r _ rident _ <<<"$row"
        JOINED_IDS="${JOINED_IDS:+${JOINED_IDS}, }${rident}"
    done
    echo "Wrote .orrery/phase.toml: ${COUNT} queue ${NOUN} (${JOINED_IDS}). Commit it with the plan."
    exit 0
fi

SNAP="${STATE}/steps/${STEP_ID}"
AMEND=".phased/amendments/${STEP_ID}.toml"

# --- Step-block extraction (same rules as step-format.md) -------------------------
BLOCK="$(awk -v id="### STEP ${STEP_ID}:" '
    index($0, id) == 1 { f = 1 }
    f { print }
    f && /^\[HALT_INVARIANT\]/ { exit }
' "$PLAN")"
[[ -n "$BLOCK" ]] || { echo "no '### STEP ${STEP_ID}:' block in $PLAN" >&2; exit 2; }
TITLE="$(head -n1 <<<"$BLOCK" | sed -E "s/^### STEP ${STEP_ID}:[[:space:]]*//")"
ALLOWED_SECTION="$(awk '
    /^ALLOWED_FILES:/ { f = 1; next }
    f && /^(READ_ONLY_REFS|FORBIDDEN_SCOPE):|^\[/ { exit }
    f { print }
' <<<"$BLOCK")"
mapfile -t ALLOWED < <(sed -nE 's/^[[:space:]]*-[[:space:]]+`?([^[:space:]`]+)`?.*/\1/p' <<<"$ALLOWED_SECTION")
[[ ${#ALLOWED[@]} -gt 0 ]] || { echo "STEP ${STEP_ID} has no ALLOWED_FILES entries" >&2; exit 2; }
PRE_GATE="$(awk '/^\[PRE_GATE\]/ { getline; print; exit }' <<<"$BLOCK")"
POST_GATE="$(awk '/^\[POST_GATE\]/ { getline; print; exit }' <<<"$BLOCK")"

# --- helpers -----------------------------------------------------------------------
fingerprint() { # "<sha256|DELETED>  <path>" per dirty path
    local entry p
    git status --porcelain=v1 -z --no-renames --untracked-files=all |
        while IFS= read -r -d '' entry; do
            ((${#entry} >= 4)) || continue
            p="${entry:3}"
            [[ -n "$p" ]] || continue
            if [[ -f "$p" ]]; then
                printf '%s  %s\n' "$(sha256sum -- "$p" | cut -d' ' -f1)" "$p"
            else
                printf 'DELETED  %s\n' "$p"
            fi
        done | sort -u
}
matches_any() { # <path> <glob>...
    local p="$1" g
    shift
    for g in "$@"; do
        [[ -n "$g" ]] || continue
        # shellcheck disable=SC2053  # $g is intentionally a glob pattern
        [[ "$p" == $g ]] && return 0
    done
    return 1
}
code_stamp() { # tree fingerprint minus .tracker/ (Hydrogen/Neon may file findings after check)
    fingerprint | grep -v '^[^ ]*  \.tracker/' | sha256sum | cut -d' ' -f1
}
changed_since_snapshot() {
    local line entry snap_hash p
    while IFS= read -r line; do
        [[ -n "$line" ]] || continue
        if [[ "$line" == $'\t'* ]]; then
            entry="${line#$'\t'}"
            printf '%s\n' "${entry#*  }"
        else
            snap_hash="${line%%  *}"
            p="${line#*  }"
            if [[ "$snap_hash" != "DELETED" && -f "$p" ]] &&
                git check-ignore -q -- "$p" &&
                [[ "$(sha256sum -- "$p" | cut -d' ' -f1)" == "$snap_hash" ]]; then
                continue
            fi
            printf '%s\n' "$p"
        fi
    done < <(comm -3 <(sort -u "${SNAP}/tree") <(fingerprint)) | sort -u
}
snap_has_path() { # <path> <tree-file>
    local target="$1" file="$2" line
    while IFS= read -r line; do
        [[ "$line" == *"  "* && "${line#*  }" == "$target" ]] && return 0
    done <"$file"
    return 1
}
# Prints "<TASK-ID>\t<scope>" for the item whose source_ref is "STEP <ID>".
find_task() {
    [[ -d .tracker ]] || return 0
    local want="STEP ${STEP_ID}" item_file item_line tid tstatus tsref tscope
    while IFS= read -r item_file; do
        [[ -n "$item_file" ]] || continue
        item_line="$(parse_item_toml "$item_file")" || exit 1
        IFS=$'\t' read -r tid tstatus tsref tscope <<<"$item_line"
        if [[ "$tsref" == "$want" && "$tstatus" != "closed" ]]; then
            printf '%s\t%s\n' "$tid" "$tscope"
            break
        fi
    done < <(find .tracker -name 'item.toml' -type f | LC_ALL=C sort)
}
tracker_items() { # item IDs that exist now
    [[ -d .tracker ]] || return 0
    find .tracker -path '*/items/*/item.toml' | sed 's#/item\.toml$##; s#.*/##' | sort -u
}

# Pure-bash TOML & grep validation helpers for read_amendment()
trim_ws() {
    local s="$1"
    s="${s#"${s%%[![:space:]]*}"}"
    s="${s%"${s##*[![:space:]]}"}"
    printf '%s' "$s"
}

strip_quoted_bash() {
    local s="$1" out="" i=0 n=${#1} ch
    while (( i < n )); do
        ch="${s:i:1}"
        if [[ "$ch" == "'" ]]; then
            i=$((i + 1))
            while (( i < n )) && [[ "${s:i:1}" != "'" ]]; do
                i=$((i + 1))
            done
            (( i < n )) || return 1
            out+=" "
            i=$((i + 1))
        elif [[ "$ch" == '"' ]]; then
            i=$((i + 1))
            while (( i < n )) && [[ "${s:i:1}" != '"' ]]; do
                if [[ "${s:i:1}" == '\' ]] && (( i + 1 < n )); then
                    i=$((i + 2))
                else
                    i=$((i + 1))
                fi
            done
            (( i < n )) || return 1
            out+=" "
            i=$((i + 1))
        elif [[ "$ch" == '\' ]] && (( i + 1 < n )); then
            out+="${s:i:2}"
            i=$((i + 2))
        else
            out+="$ch"
            i=$((i + 1))
        fi
    done
    printf '%s' "$out"
}

# Extracts normalized grep patterns from a gate string into global GREP_LIST ("0:<pat>" or "1:<pat>").
extract_greps() {
    local line="$1"
    GREP_LIST=()
    local rest="$line"
    local neg pat
    local re='(^|[[:space:]|&;(])(!?[[:space:]]*)grep[[:space:]]+((-[^[:space:]]+[[:space:]]+)*)'
    while [[ "$rest" =~ $re ]]; do
        neg=0
        [[ "${BASH_REMATCH[2]}" == *"!"* ]] && neg=1
        local after_flags="${rest#*"${BASH_REMATCH[0]}"}"
        if [[ "$after_flags" =~ ^\'([^\']*)\'(.*)$ ]]; then
            pat="${BASH_REMATCH[1]}"
            rest="${BASH_REMATCH[2]}"
        elif [[ "$after_flags" =~ ^\"(([^\"\\]|\\.)*)\"(.*)$ ]]; then
            pat="${BASH_REMATCH[1]}"
            rest="${BASH_REMATCH[3]}"
        else
            # Skip non-quoted grep token safely and continue scanning
            rest="${after_flags}"
            continue
        fi
        pat="${pat//\\b/}"
        pat="${pat//\\</}"
        pat="${pat//\\>/}"
        [[ "$pat" == ^* ]] && pat="${pat#^}"
        [[ "$pat" == *'$' ]] && pat="${pat%\$}"
        GREP_LIST+=("${neg}:${pat}")
    done
}

count_substr() {
    local hay="$1" needle="$2" count=0
    while [[ "$hay" == *"$needle"* ]]; do
        count=$((count + 1))
        hay="${hay#*"$needle"}"
    done
    printf '%d' "$count"
}

# Parses a TOML string literal at the start of $1; sets PARSED_STR and PARSED_REST.
parse_toml_string() {
    local s="$1" i=1 n=${#1} quote="${1:0:1}" out="" ch nxt
    if [[ "$quote" == "'" ]]; then
        while (( i < n )); do
            ch="${s:i:1}"
            if [[ "$ch" == "'" ]]; then
                PARSED_STR="$out"
                PARSED_REST="${s:i+1}"
                return 0
            fi
            out+="$ch"
            i=$((i + 1))
        done
        return 1
    elif [[ "$quote" == '"' ]]; then
        while (( i < n )); do
            ch="${s:i:1}"
            if [[ "$ch" == '"' ]]; then
                PARSED_STR="$out"
                PARSED_REST="${s:i+1}"
                return 0
            elif [[ "$ch" == '\' ]]; then
                (( i + 1 < n )) || return 1
                nxt="${s:i+1:1}"
                case "$nxt" in
                    '"') out+='"' ;;
                    '\') out+='\' ;;
                    n) out+=$'\n' ;;
                    r) out+=$'\r' ;;
                    t) out+=$'\t' ;;
                    *) return 1 ;;
                esac
                i=$((i + 2))
            else
                out+="$ch"
                i=$((i + 1))
            fi
        done
        return 1
    fi
    return 1
}

# Strip leading whitespace and TOML comments (# outside strings).
skip_toml_ws_comments() {
    local s="$1"
    while [[ -n "$s" ]]; do
        s="${s#"${s%%[![:space:]]*}"}"
        if [[ "${s:0:1}" == "#" ]]; then
            if [[ "$s" == *$'\n'* ]]; then
                s="${s#*$'\n'}"
            else
                s=""
            fi
        else
            break
        fi
    done
    printf '%s' "$s"
}

# Validates the amendment; prints POST_GATE\t…, EXTRA\t<path>\t<kind>, ERR\t… lines.
read_amendment() {
    local raw
    if ! raw="$(<"$AMEND")"; then
        printf 'ERR\t%s is not valid TOML: cannot read file\n' "$AMEND"
        return 0
    fi

    local -A KV=()
    local -a EXTRA_PATHS_ARR=() EXTRA_KINDS_ARR=() ANCHOR_ARR=()
    local has_post_gate=0 has_extra_files=0 has_anchor_fix=0
    local extra_bad=0 anchor_bad=0
    local err_count=0 gate_err=0
    local cur="$raw" key val_str

    while :; do
        cur="$(skip_toml_ws_comments "$cur")"
        [[ -n "$cur" ]] || break
        if [[ ! "$cur" =~ ^([A-Za-z0-9_-]+)[[:space:]]*=[[:space:]]*(.*)$ ]]; then
            printf 'ERR\t%s is not valid TOML: unexpected syntax\n' "$AMEND"
            return 0
        fi
        key="${BASH_REMATCH[1]}"
        cur="${BASH_REMATCH[2]}"
        case "$key" in
            step | lapse | reason | post_gate | extra_files | anchor_fix) ;;
            *)
                printf "ERR\tunknown key '%s'\n" "$key"
                err_count=$((err_count + 1))
                ;;
        esac
        if [[ -n "${KV[$key]+x}" ]] || { [[ "$key" == "extra_files" ]] && (( has_extra_files )); } || { [[ "$key" == "anchor_fix" ]] && (( has_anchor_fix )); }; then
            printf 'ERR\t%s is not valid TOML: duplicate key %s\n' "$AMEND" "$key"
            return 0
        fi
        cur="$(skip_toml_ws_comments "$cur")"
        if [[ "${cur:0:1}" == '"' || "${cur:0:1}" == "'" ]]; then
            if ! parse_toml_string "$cur"; then
                printf 'ERR\t%s is not valid TOML: unclosed string for %s\n' "$AMEND" "$key"
                return 0
            fi
            val_str="$PARSED_STR"
            cur="$PARSED_REST"
            if [[ "$key" == "extra_files" ]]; then
                extra_bad=1
                has_extra_files=1
            elif [[ "$key" == "anchor_fix" ]]; then
                anchor_bad=1
                has_anchor_fix=1
            else
                KV["$key"]="$val_str"
                [[ "$key" == "post_gate" ]] && has_post_gate=1
            fi
        elif [[ "${cur:0:1}" == "[" ]]; then
            cur="${cur:1}"
            if [[ "$key" == "extra_files" ]]; then
                has_extra_files=1
                while :; do
                    cur="$(skip_toml_ws_comments "$cur")"
                    [[ -n "$cur" ]] || { printf 'ERR\t%s is not valid TOML: unclosed array\n' "$AMEND"; return 0; }
                    if [[ "${cur:0:1}" == "]" ]]; then
                        cur="${cur:1}"
                        break
                    fi
                    if [[ "${cur:0:1}" != "{" ]]; then
                        extra_bad=1
                        printf 'ERR\t%s is not valid TOML: invalid extra_files entry\n' "$AMEND"
                        return 0
                    fi
                    cur="${cur:1}"
                    local tbl_path="" tbl_kind=""
                    while :; do
                        cur="$(skip_toml_ws_comments "$cur")"
                        [[ -n "$cur" ]] || { printf 'ERR\t%s is not valid TOML: unclosed inline table\n' "$AMEND"; return 0; }
                        if [[ "${cur:0:1}" == "}" ]]; then
                            cur="${cur:1}"
                            break
                        fi
                        if [[ ! "$cur" =~ ^([A-Za-z0-9_-]+)[[:space:]]*=[[:space:]]*(.*)$ ]]; then
                            printf 'ERR\t%s is not valid TOML: invalid inline table key\n' "$AMEND"
                            return 0
                        fi
                        local tk="${BASH_REMATCH[1]}"
                        cur="$(skip_toml_ws_comments "${BASH_REMATCH[2]}")"
                        if [[ "${cur:0:1}" != '"' && "${cur:0:1}" != "'" ]] || ! parse_toml_string "$cur"; then
                            printf 'ERR\t%s is not valid TOML: inline table value must be string\n' "$AMEND"
                            return 0
                        fi
                        cur="$(skip_toml_ws_comments "$PARSED_REST")"
                        [[ "$tk" == "path" ]] && tbl_path="$PARSED_STR"
                        [[ "$tk" == "kind" ]] && tbl_kind="$PARSED_STR"
                        if [[ "${cur:0:1}" == "," ]]; then
                            cur="${cur:1}"
                        elif [[ "${cur:0:1}" != "}" ]]; then
                            printf 'ERR\t%s is not valid TOML: expected , or } in inline table\n' "$AMEND"
                            return 0
                        fi
                    done
                    EXTRA_PATHS_ARR+=("$tbl_path")
                    EXTRA_KINDS_ARR+=("$tbl_kind")
                    cur="$(skip_toml_ws_comments "$cur")"
                    if [[ "${cur:0:1}" == "," ]]; then
                        cur="${cur:1}"
                    elif [[ "${cur:0:1}" != "]" ]]; then
                        printf 'ERR\t%s is not valid TOML: expected , or ] in extra_files\n' "$AMEND"
                        return 0
                    fi
                done
            elif [[ "$key" == "anchor_fix" ]]; then
                has_anchor_fix=1
                while :; do
                    cur="$(skip_toml_ws_comments "$cur")"
                    [[ -n "$cur" ]] || { printf 'ERR\t%s is not valid TOML: unclosed array\n' "$AMEND"; return 0; }
                    if [[ "${cur:0:1}" == "]" ]]; then
                        cur="${cur:1}"
                        break
                    fi
                    if [[ "${cur:0:1}" != '"' && "${cur:0:1}" != "'" ]]; then
                        anchor_bad=1
                        # Skip until next comma or ]
                        if [[ "$cur" == *"]"* ]]; then
                            cur="${cur#*"]"}"
                            break
                        fi
                        printf 'ERR\t%s is not valid TOML: unclosed array\n' "$AMEND"
                        return 0
                    fi
                    if ! parse_toml_string "$cur"; then
                        printf 'ERR\t%s is not valid TOML: unclosed string in anchor_fix\n' "$AMEND"
                        return 0
                    fi
                    ANCHOR_ARR+=("$PARSED_STR")
                    cur="$(skip_toml_ws_comments "$PARSED_REST")"
                    if [[ "${cur:0:1}" == "," ]]; then
                        cur="${cur:1}"
                    elif [[ "${cur:0:1}" != "]" ]]; then
                        printf 'ERR\t%s is not valid TOML: expected , or ] in anchor_fix\n' "$AMEND"
                        return 0
                    fi
                done
            else
                printf 'ERR\t%s is not valid TOML: unexpected array for %s\n' "$AMEND" "$key"
                return 0
            fi
        else
            printf 'ERR\t%s is not valid TOML: unsupported value for %s\n' "$AMEND" "$key"
            return 0
        fi
        local rest_of_line
        if [[ "$cur" == *$'\n'* ]]; then
            rest_of_line="${cur%%$'\n'*}"
        else
            rest_of_line="$cur"
        fi
        rest_of_line="${rest_of_line#"${rest_of_line%%[![:blank:]]*}"}"
        if [[ -n "$rest_of_line" && "${rest_of_line:0:1}" != "#" ]]; then
            printf 'ERR\t%s is not valid TOML: trailing tokens after %s\n' "$AMEND" "$key"
            return 0
        fi
    done

    if [[ "${KV[step]:-}" != "$STEP_ID" ]]; then
        printf "ERR\tstep = '%s', expected '%s'\n" "${KV[step]:-}" "$STEP_ID"
        err_count=$((err_count + 1))
    fi
    case "${KV[lapse]:-}" in
        L1 | L2 | L3) ;;
        *)
            printf 'ERR\tlapse must be L1, L2 or L3 (L4 lapses are deferred, not amended)\n'
            err_count=$((err_count + 1))
            ;;
    esac
    local rtrim
    rtrim="$(trim_ws "${KV[reason]:-}")"
    if [[ -z "$rtrim" ]]; then
        printf 'ERR\treason is empty\n'
        err_count=$((err_count + 1))
    fi

    local gate=""
    if (( has_post_gate )); then
        gate="${KV[post_gate]}"
        if [[ "$gate" == *$'\n'* || "$gate" == *$'\r'* ]]; then
            printf 'ERR\tpost_gate must be one line\n'
            gate_err=1
            err_count=$((err_count + 1))
        fi
        if [[ -z "$BASE_GATE" ]]; then
            printf "ERR\tplan header has no **Base gate:** line; post_gate can't be checked\n"
            gate_err=1
            err_count=$((err_count + 1))
        elif [[ "$gate" != *"$BASE_GATE"* ]]; then
            printf "ERR\tpost_gate must contain the plan's Base gate verbatim\n"
            gate_err=1
            err_count=$((err_count + 1))
        fi
        local unquoted=""
        if ! unquoted="$(strip_quoted_bash "$gate")"; then
            printf 'ERR\tpost_gate has an unclosed quote\n'
            gate_err=1
            err_count=$((err_count + 1))
        else
            if [[ "$unquoted" == *"||"* ]]; then
                printf "ERR\tpost_gate may not contain '||' outside quoted literals\n"
                gate_err=1
                err_count=$((err_count + 1))
            fi
            if [[ "$unquoted" == *";"* ]]; then
                printf "ERR\tpost_gate may not contain ';' outside quoted literals\n"
                gate_err=1
                err_count=$((err_count + 1))
            fi
            # Single '&' not preceded by &,<,> and not followed by &,>
            local idx=0 ulen=${#unquoted} prev="" next=""
            while (( idx < ulen )); do
                if [[ "${unquoted:idx:1}" == "&" ]]; then
                    prev=""
                    next=""
                    (( idx > 0 )) && prev="${unquoted:idx-1:1}"
                    (( idx + 1 < ulen )) && next="${unquoted:idx+1:1}"
                    if [[ "$prev" != "&" && "$prev" != "<" && "$prev" != ">" && "$next" != "&" && "$next" != ">" ]]; then
                        printf "ERR\tpost_gate may not contain background '&' outside quoted literals\n"
                        gate_err=1
                        err_count=$((err_count + 1))
                        break
                    fi
                fi
                idx=$((idx + 1))
            done
            if [[ "$unquoted" =~ (^|[^A-Za-z0-9_])set[[:space:]]+([^[:space:]\&\|]+[[:space:]]+)*\+[A-Za-z]*e([^A-Za-z0-9_]|$) ]] ||
               [[ "$unquoted" =~ (^|[^A-Za-z0-9_])set[[:space:]]+[^\&\|]*\+o[[:space:]]+errexit([^A-Za-z0-9_]|$) ]]; then
                printf "ERR\tpost_gate may not contain 'set +e' outside quoted literals\n"
                gate_err=1
                err_count=$((err_count + 1))
            fi
        fi

        extract_greps "$POST_GATE"
        local -a ORIG_GREPS=("${GREP_LIST[@]}")
        extract_greps "$gate"
        local -a NEW_GREPS=("${GREP_LIST[@]}")
        local og ng found_g og_neg og_pat
        for og in "${ORIG_GREPS[@]}"; do
            found_g=0
            for ng in "${NEW_GREPS[@]}"; do
                if [[ "$og" == "$ng" ]]; then
                    found_g=1
                    break
                fi
            done
            if (( ! found_g )); then
                og_neg="${og%%:*}"
                og_pat="${og#*:}"
                if [[ "$og_neg" == "1" ]]; then
                    printf "ERR\tpost_gate drops the spec's ! grep for '%s'\n" "$og_pat"
                else
                    printf "ERR\tpost_gate drops the spec's grep for '%s'\n" "$og_pat"
                fi
                gate_err=1
                err_count=$((err_count + 1))
            fi
        done
        if (( $(count_substr "$gate" "grep") < $(count_substr "$POST_GATE" "grep") )); then
            printf "ERR\tpost_gate has fewer greps than the spec's POST_GATE\n"
            gate_err=1
            err_count=$((err_count + 1))
        fi
    fi

    if (( has_extra_files )); then
        if (( extra_bad )); then
            printf 'ERR\textra_files must be an array of tables\n'
            err_count=$((err_count + 1))
        else
            local elen=${#EXTRA_PATHS_ARR[@]}
            if (( elen > 2 )); then
                printf 'ERR\textra_files has %d entries; the limit is 2\n' "$elen"
                err_count=$((err_count + 1))
            fi
            local ei ep ek max_e=$elen
            (( max_e > 2 )) && max_e=2
            for (( ei = 0; ei < max_e; ei++ )); do
                ep="${EXTRA_PATHS_ARR[$ei]}"
                ek="${EXTRA_KINDS_ARR[$ei]}"
                if [[ -z "$ep" || "$ep" == *'*'* || "$ep" == *'?'* || "$ep" == *'['* || "$ep" == *'{'* ]]; then
                    printf "ERR\textra_files path '%s' must be one literal path\n" "$ep"
                    err_count=$((err_count + 1))
                    continue
                fi
                case "$ek" in
                    mod | use | reexport | callsite) ;;
                    *)
                        printf 'ERR\t%s: kind must be mod, use, reexport or callsite\n' "$ep"
                        err_count=$((err_count + 1))
                        continue
                        ;;
                esac
                if [[ "$ep" == "$PLAN" || "$ep" == .tracker/* || "$ep" == .phased/* || "$ep" == .git/* ]]; then
                    printf 'ERR\t%s: not allowed as an extra file\n' "$ep"
                    err_count=$((err_count + 1))
                    continue
                fi
                if matches_any "$ep" "${FORBIDDEN[@]}"; then
                    printf 'ERR\t%s: matches a forbidden path\n' "$ep"
                    err_count=$((err_count + 1))
                    continue
                fi
                printf 'EXTRA\t%s\t%s\n' "$ep" "$ek"
            done
        fi
    fi

    if (( has_anchor_fix && anchor_bad )); then
        printf 'ERR\tanchor_fix must be an array of strings\n'
        err_count=$((err_count + 1))
    fi

    if (( has_post_gate && gate_err == 0 && err_count == 0 )); then
        printf 'POST_GATE\t%s\n' "$gate"
    fi
}

# --- pregate -----------------------------------------------------------------------
if [[ "$MODE" == "pregate" ]]; then
    [[ -n "$PRE_GATE" ]] || { echo "STEP ${STEP_ID} has no PRE_GATE line" >&2; exit 2; }
    if bash -c "$PRE_GATE"; then
        echo "STEP ${STEP_ID}: PRE_GATE exit 0"
        exit 0
    else
        rc=$?
        echo "STEP ${STEP_ID}: PRE_GATE exit ${rc}"
        exit 1
    fi
fi

# --- start -------------------------------------------------------------------------
if [[ "$MODE" == "start" ]]; then
    if [[ -f "$CURRENT" && "$(cat "$CURRENT")" != "$STEP_ID" ]]; then
        echo "STEP $(cat "$CURRENT") is still in flight; commit or defer it first" >&2
        exit 2
    fi
    if [[ -f "${SNAP}/head" && "$(cat "${SNAP}/head")" == "$(git rev-parse HEAD)" ]]; then
        echo "STEP ${STEP_ID}: keeping the existing snapshot at HEAD $(cut -c1-12 "${SNAP}/head") (resume/retry)."
        echo "$STEP_ID" >"$CURRENT"
        exit 0
    fi
    DIRTY_ALLOWED=()
    while IFS= read -r line; do
        p="${line#*  }"
        matches_any "$p" "${ALLOWED[@]}" && DIRTY_ALLOWED+=("$p")
    done < <(fingerprint)
    if [[ ${#DIRTY_ALLOWED[@]} -gt 0 ]]; then
        echo "STEP ${STEP_ID}: these ALLOWED_FILES are already dirty; commit or restore them first so defer can restore the step safely:" >&2
        printf '  %s\n' "${DIRTY_ALLOWED[@]}" >&2
        exit 2
    fi
    [[ -e "$AMEND" ]] && { echo "STEP ${STEP_ID}: ${AMEND} already exists; remove it or let phase-review ratify it first" >&2; exit 2; }
    rm -rf "$SNAP"
    mkdir -p "$SNAP"
    git rev-parse HEAD >"${SNAP}/head"
    sha256sum -- "$PLAN" | cut -d' ' -f1 >"${SNAP}/plan"
    fingerprint >"${SNAP}/tree"
    tracker_items >"${SNAP}/items"
    echo "$STEP_ID" >"$CURRENT"
    echo "STEP ${STEP_ID}: snapshot taken (HEAD $(cut -c1-12 "${SNAP}/head"), $(wc -l <"${SNAP}/tree") pre-existing dirty paths)."
    echo "Allowed files:"
    printf '  %s\n' "${ALLOWED[@]}"
    exit 0
fi

# --- defer without a snapshot (PRE_GATE skip) ---------------------------------------
TASK_LINE="$(find_task)"
TASK_ID="${TASK_LINE%%$'\t'*}"
TASK_SCOPE="${TASK_LINE#*$'\t'}"
[[ -z "$TASK_LINE" ]] && TASK_SCOPE=""
prefix() { if [[ -n "$TASK_ID" ]]; then printf '[%s](%s) ' "$TASK_ID" "$TASK_SCOPE"; fi; }

write_defer_note_and_park() { # <patch-path or -> <restored list> <manual list> [<other list>]
    mkdir -p .phased/deferred
    {
        echo "# STEP ${STEP_ID} deferred"
        echo
        echo "- Title: ${TITLE}"
        echo "- Task: ${TASK_ID:-none}"
        echo "- Date: $(date -u +%FT%TZ)"
        echo "- Reason: ${REASON}"
        echo "- Attempt patch (local only): ${1}"
        [[ -n "$2" ]] && echo "- Restored: ${2}"
        [[ -n "$3" ]] && echo "- NOT restored (dirty before start; needs a human): ${3}"
        [[ -n "${4:-}" ]] && echo "- Left as they are (changed outside the step's files, not in the patch): ${4}"
    } >".phased/deferred/${STEP_ID}.md"
    if [[ -n "$TASK_ID" ]]; then
        neb status "$TASK_ID" pending >/dev/null
    fi
    git add -A -- ".phased/deferred/${STEP_ID}.md"
    [[ -d .tracker ]] && git add -A -- .tracker
    git commit -q -m "$(prefix)tracker: defer STEP ${STEP_ID}" -m "Reason: ${REASON}"
    log_line "$STEP_ID" deferred "$(git rev-parse --short HEAD)" "$REASON"
    rm -f "$CURRENT"
}

if [[ "$MODE" == "defer" ]]; then
    [[ -n "$REASON" ]] || { echo "defer needs --reason \"<why>\"" >&2; exit 2; }
    git diff --cached --quiet || { echo "the index has staged changes; defer only commits its own files" >&2; exit 2; }
    if [[ ! -d "$SNAP" ]]; then
        write_defer_note_and_park "- (step never started)" "" ""
        echo "STEP ${STEP_ID}: deferred without running (${REASON})."
        exit 0
    fi
    mkdir -p "${STATE}/deferred"
    PATCH="${STATE}/deferred/${STEP_ID}.patch"
    : >"$PATCH"
    RESTORED=()
    MANUAL=()
    OTHER=()
    OWNED=("${ALLOWED[@]}" "$AMEND")
    if [[ -f "$AMEND" ]]; then
        AMEND_OUT="$(read_amendment || true)"
        while IFS=$'\t' read -r kind a _; do
            [[ "$kind" == EXTRA ]] && OWNED+=("$a")
        done <<<"$AMEND_OUT"
    fi
    mapfile -t CHANGED < <(changed_since_snapshot)
    for p in "${CHANGED[@]}"; do
        [[ -n "$p" ]] || continue
        [[ "$p" == .tracker/* || "$p" == "$PLAN" ]] && continue
        if ! matches_any "$p" "${OWNED[@]}"; then
            OTHER+=("$p")
            continue
        fi
        if snap_has_path "$p" "${SNAP}/tree"; then
            MANUAL+=("$p")
            continue
        fi
        if git cat-file -e "HEAD:${p}" 2>/dev/null; then
            git diff --binary HEAD -- "$p" >>"$PATCH"
            git restore --source=HEAD --staged --worktree -- "$p"
        else
            diff_rc=0
            git diff --no-index --binary /dev/null "$p" >>"$PATCH" || diff_rc=$?
            if (( diff_rc > 1 )); then
                echo "defer: git diff --no-index failed on ${p} (exit ${diff_rc})" >&2
                exit "$diff_rc"
            fi
            rm -f -- "$p"
        fi
        RESTORED+=("$p")
    done
    write_defer_note_and_park "$PATCH" "${RESTORED[*]:-}" "${MANUAL[*]:-}" "${OTHER[*]:-}"
    echo "STEP ${STEP_ID}: deferred. Attempt saved to ${PATCH}; restored ${#RESTORED[@]} path(s)."
    if [[ ${#OTHER[@]} -gt 0 ]]; then
        echo "Changed outside the step's files; left as they are (not in the patch):"
        printf '  %s\n' "${OTHER[@]}"
    fi
    if [[ ${#MANUAL[@]} -gt 0 ]]; then
        echo "These were dirty before start and changed again; not restored, tell the user:"
        printf '  %s\n' "${MANUAL[@]}"
        exit 1
    fi
    exit 0
fi

# --- check / commit need the snapshot ----------------------------------------------
[[ -d "$SNAP" ]] || { echo "no snapshot for STEP ${STEP_ID}; run: $0 start ${STEP_ID}" >&2; exit 2; }

EFFECTIVE_GATE="$POST_GATE"
EXTRA_PATHS=()
AMENDED=0
AMEND_ERR=0
AMEND_GATE=""
FAIL=0
fail() { echo "FAIL: $*"; FAIL=1; }

if [[ -f "$AMEND" ]]; then
    AMENDED=1
    AHASH="$(sha256sum -- "$AMEND" | cut -d' ' -f1)"
    if [[ -f "${SNAP}/amend_hash" && "$(cat "${SNAP}/amend_hash")" != "$AHASH" ]]; then
        fail "${AMEND} changed after its first use; one amendment per step"
        AMEND_ERR=1
    fi
    [[ -f "${SNAP}/amend_hash" ]] || echo "$AHASH" >"${SNAP}/amend_hash"
    if AMEND_OUT="$(read_amendment)"; then
        while IFS=$'\t' read -r kind a b; do
            case "$kind" in
                ERR)
                    fail "amendment: ${a}"
                    AMEND_ERR=1
                    ;;
                POST_GATE) AMEND_GATE="$a" ;;
                EXTRA) EXTRA_PATHS+=("$a") ;;
            esac
        done <<<"$AMEND_OUT"
        if [[ "$AMEND_ERR" -eq 0 && -n "$AMEND_GATE" ]]; then
            EFFECTIVE_GATE="$AMEND_GATE"
        fi
    else
        fail "amendment: read_amendment failed (exit $?)"
        AMEND_ERR=1
    fi
fi

# 1. No commits. 2. Plan untouched.
[[ "$(git rev-parse HEAD)" == "$(cat "${SNAP}/head")" ]] ||
    fail "HEAD moved since start ($(cut -c1-12 "${SNAP}/head") -> $(git rev-parse --short=12 HEAD)); nothing may commit mid-step"
[[ "$(sha256sum -- "$PLAN" | cut -d' ' -f1)" == "$(cat "${SNAP}/plan")" ]] ||
    fail "$PLAN changed since start; only planners edit the plan between phases or on issue restage"

# 3. Scope + tracker guard.
mapfile -t CHANGED < <(changed_since_snapshot)
INDEX_FILES=(project.toml phase.toml scope.toml .timer.toml)
OUT_OF_SCOPE=()
HIT_FORBIDDEN=()
BAD_TRACKER=()
STEP_PATHS=()
for p in "${CHANGED[@]}"; do
    [[ -n "$p" ]] || continue
    [[ "$p" == "$PLAN" ]] && continue
    if [[ "$p" == .tracker/* ]]; then
        if [[ "$p" =~ /items/([^/]+)/ ]]; then
            id="${BASH_REMATCH[1]}"
            if grep -qxF "$id" "${SNAP}/items"; then
                BAD_TRACKER+=("$p (existing item ${id} changed)")
            elif [[ -f "$p" && "$p" == */item.toml ]] &&
                ! grep -qE '^status = "pending"' "$p"; then
                BAD_TRACKER+=("$p (new item ${id} isn't pending)")
            fi
        elif ! matches_any "$(basename "$p")" "${INDEX_FILES[@]}"; then
            BAD_TRACKER+=("$p (not an item or index file)")
        fi
        continue
    fi
    matches_any "$p" "${FORBIDDEN[@]}" && HIT_FORBIDDEN+=("$p")
    if matches_any "$p" "${ALLOWED[@]}" "${EXTRA_PATHS[@]}" "$AMEND"; then
        STEP_PATHS+=("$p")
    else
        OUT_OF_SCOPE+=("$p")
    fi
done
if [[ ${#OUT_OF_SCOPE[@]} -gt 0 ]]; then
    fail "changed outside ALLOWED_FILES (scope lapse? see the amendment limits):"
    printf '        %s\n' "${OUT_OF_SCOPE[@]}"
fi
if [[ ${#HIT_FORBIDDEN[@]} -gt 0 ]]; then
    fail "changed a forbidden path:"
    printf '        %s\n' "${HIT_FORBIDDEN[@]}"
fi
if [[ ${#BAD_TRACKER[@]} -gt 0 ]]; then
    fail ".tracker/ may only gain new pending items:"
    printf '        %s\n' "${BAD_TRACKER[@]}"
fi
# 3b. Amendment extra files: existing files, at most 3 changed lines each.
for p in "${EXTRA_PATHS[@]}"; do
    if ! git cat-file -e "HEAD:${p}" 2>/dev/null; then
        fail "amendment extra file ${p} must already exist (new files need a re-split)"
        continue
    fi
    read -r add del _ < <(git diff --numstat HEAD -- "$p" || true) || true
    [[ "${add:-0}" == "-" ]] && { fail "amendment extra file ${p} is binary"; continue; }
    if (( ${add:-0} + ${del:-0} > 3 )); then
        fail "amendment extra file ${p} changed $(( ${add:-0} + ${del:-0} )) lines; the limit is 3"
    fi
done

echo "Changed since start (${#CHANGED[@]}):"
[[ ${#CHANGED[@]} -gt 0 && -n "${CHANGED[0]}" ]] && printf '  %s\n' "${CHANGED[@]}"

if [[ "$MODE" == "commit" ]]; then
    [[ -f "${SNAP}/pass" ]] || { echo "STEP ${STEP_ID}: no passing check recorded; run check first" >&2; exit 1; }
    [[ "$(code_stamp)" == "$(cat "${SNAP}/pass")" ]] ||
        { echo "STEP ${STEP_ID}: the tree changed since the passing check; run check again" >&2; exit 1; }
    [[ "$FAIL" -eq 0 ]] || { echo "STEP ${STEP_ID}: scope check fails now; not committing" >&2; exit 1; }
    git diff --cached --quiet || { echo "the index has staged changes; commit stages only the step's files" >&2; exit 2; }
    if [[ ${#STEP_PATHS[@]} -eq 0 ]]; then
        # BUG-0021: a rerun after a pass (e.g. orrery reset) has nothing new to commit.
        # Success when the step's commit already exists; a real no-op step still fails.
        PREV="$(git log --format='%h%x09%s' HEAD | awk -F'\t' -v pat="STEP ${STEP_ID}: " '!found && index($2, pat) > 0 { print $1; found = 1 }')"
        if [[ -n "$PREV" ]]; then
            echo "STEP ${STEP_ID}: already committed ${PREV}; nothing new to commit."
            log_line "$STEP_ID" committed-earlier "$PREV" "rerun, no new changes"
            rm -f "$CURRENT"
            exit 0
        fi
        echo "STEP ${STEP_ID}: no step files changed; nothing to commit" >&2
        exit 1
    fi
    git add -A -- "${STEP_PATHS[@]}"
    BODY="Phased workflow: committed by Hydrogen after phased-step.sh check PASS."
    [[ "$AMENDED" -eq 1 ]] && BODY+=$'\n'"Amended: ${AMEND} (pending phase-review)."
    git commit -q -m "$(prefix)STEP ${STEP_ID}: ${TITLE}" -m "$BODY"
    SHA="$(git rev-parse --short HEAD)"
    if [[ -n "$TASK_ID" ]]; then
        neb close "$TASK_ID" --commit "$SHA" -m "STEP ${STEP_ID}: ${TITLE} (phased check PASS)" >/dev/null
        git add -A -- .tracker
        git diff --cached --quiet || git commit -q -m "$(prefix)tracker: close STEP ${STEP_ID}"
    elif [[ -d .tracker ]]; then
        git add -A -- .tracker
        git diff --cached --quiet || git commit -q -m "STEP ${STEP_ID}: tracker (pending items filed during the step)"
    fi
    OUTCOME=committed
    [[ "$AMENDED" -eq 1 ]] && OUTCOME=committed+amended
    log_line "$STEP_ID" "$OUTCOME" "$SHA" "${TASK_ID:-no task}"
    rm -f "$CURRENT"
    echo "STEP ${STEP_ID}: committed ${SHA}${TASK_ID:+, closed ${TASK_ID}}."
    exit 0
fi

# 4. POST_GATE (check mode).
rm -f "${SNAP}/pass"
if [[ "$RUN_GATE" -eq 1 ]]; then
    if [[ "$AMEND_ERR" -ne 0 ]]; then
        echo "POST_GATE: skipped (invalid or tampered amendment)"
    elif [[ -z "$EFFECTIVE_GATE" ]]; then
        fail "STEP ${STEP_ID} has no POST_GATE line"
    else
        GLOG="${SNAP}/post_gate.log"
        [[ "$AMENDED" -eq 1 && "$EFFECTIVE_GATE" != "$POST_GATE" ]] && echo "Using the amendment's post_gate."
        echo "Running POST_GATE (log: ${GLOG})"
        if bash -c "$EFFECTIVE_GATE" >"$GLOG" 2>&1; then
            echo "POST_GATE: exit 0"
        else
            rc=$?
            fail "POST_GATE exited ${rc}; last 30 lines:"
            tail -n 30 "$GLOG" | sed 's/^/        /'
        fi
    fi
else
    echo "POST_GATE: skipped (--no-gate); commit stays locked"
fi

if [[ "$FAIL" -eq 0 && "$RUN_GATE" -eq 1 ]]; then
    code_stamp >"${SNAP}/pass"
    echo "STEP ${STEP_ID}: PASS"
elif [[ "$FAIL" -eq 0 ]]; then
    echo "STEP ${STEP_ID}: PASS (scope only)"
else
    echo "STEP ${STEP_ID}: FAIL"
fi
exit "$FAIL"
