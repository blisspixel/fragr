#!/usr/bin/env bash
# Headless Godot checks for the client: import, parse production scripts, and
# parse/run every harness in one invocation. Godot can exit 0 with errors, so log lines
# are the verdict. Set GODOT_BIN to a 4.7.2-stable binary, or have `godot` on PATH.
# Shell substitutes can set LOCALEXCEPTION_CHECK_ENGINE_SHELL to their interpreter.
# Build localexception-server --release --locked first; local campaign checks spawn it.
set -uo pipefail
cd "$(dirname "$0")/.."
GODOT="${GODOT_BIN:-godot}"
# Native launch keeps the retained Child handle on the engine or its console
# wrapper. Shell fixtures opt into an interpreter without an emulated exec.
engine=("$GODOT")
if [ -n "${LOCALEXCEPTION_CHECK_ENGINE_SHELL:-}" ]; then
  engine=("$LOCALEXCEPTION_CHECK_ENGINE_SHELL" "$GODOT")
fi
runner="${LOCALEXCEPTION_CHECK_PROCESS_BIN:-$PWD/target/debug/localexception-check-process}"
if [ -z "${LOCALEXCEPTION_CHECK_PROCESS_BIN:-}" ]; then
  cargo build -p localexception-playtest --bin localexception-check-process --locked || exit 1
  if [ -f "$runner.exe" ]; then runner="$runner.exe"; fi
fi
mkdir -p .agents
logs=$(mktemp -d "$PWD/.agents/godot-check-XXXXXX") || exit 1
echo "Godot check logs: $logs"
check_number=0
fail=0

# Godot may print an error and return zero, or fail without a script diagnostic.
# A PASS line cannot cancel an earlier error in the same run.
check() {
  local label="$1" marker="$2" status log
  shift 2
  check_number=$((check_number + 1))
  log="$logs/$check_number.log"
  echo "BEGIN $label ($log)"
  "$runner" --timeout-ms "${LOCALEXCEPTION_CHECK_TIMEOUT_MS:-180000}" --output "$log" -- \
    "${engine[@]}" --headless --path client "$@"
  status=$?
  echo "END  $label (exit $status)"
  # Engine severity labels are uppercase. Verbose socket diagnostics also say
  # "error", including the intentional child crash in test_local_campaign.
  # Read the retained log directly. An unreadable log cannot establish a pass.
  if [ "$status" -ne 0 ] || [ ! -r "$log" ] || grep -qE 'SCRIPT ERROR|Parse Error|(^|[[:space:]])ERROR:' "$log"; then
    echo "FAIL $label (exit $status)"
    cat "$log"
    fail=1
    return 1
  fi
  # A diagnostic quoting a marker, or PASSING, is not a harness result.
  if [ -n "$marker" ] && ! awk -v marker="$marker" '
    index($0, marker) == 1 && substr($0, length(marker)+1) ~ /^($|[[:space:],])/ { seen=1 }
    END { exit !seen }
  ' "$log"; then
    echo "FAIL $label (missing $marker)"
    cat "$log"
    fail=1
    return 1
  fi
  echo "ok   $label"
}

check version "" --version || { echo "godot binary not found or failed (set GODOT_BIN)"; exit 1; }
# Parsing with a failed import only produces secondary missing-resource errors.
check import "" --import || { echo "Godot checks: FAIL (import)"; exit 1; }
for script in client/scripts/*.gd; do
  name=$(basename "$script")
  # The test_*.gd loop below parses and executes these same files. A separate
  # parse-only process adds startup cost without checking another script.
  case "$name" in test_*.gd) continue ;; esac
  check "$name" "" --check-only --script "res://scripts/$name"
done
check "campaign review parser" "" --check-only --script ../tools/review_campaign.gd
check "campaign review behavior" "test_review_campaign: PASS" --verbose --script ../tools/test_review_campaign.gd
check "pot generator parser" "" --check-only --script ../tools/update_pot.gd

for script in client/scripts/test_*.gd; do
  harness=$(basename "$script" .gd)
  # Exit leaks need the retained object/resource identities from this same run.
  check "$harness harness" "$harness: PASS" --verbose --script "res://scripts/$harness.gd"
done

if [ "$fail" -ne 0 ]; then
  echo "Godot checks: FAIL (see diagnostics above)"
else
  echo "Godot checks: PASS"
fi
exit $fail
