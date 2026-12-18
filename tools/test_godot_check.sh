#!/usr/bin/env bash
# Fault-inject the unchanged verifier in a small discovery fixture. No Godot
# install, real client import, or user config is needed.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .agents
workspace=$(pwd -P)
cargo build -p localexception-playtest --bin localexception-check-process --locked
runner="$workspace/target/debug/localexception-check-process"
if [ -f "$runner.exe" ]; then runner="$runner.exe"; fi
fixture=$(mktemp -d "$workspace/.agents/godot-check-fixture-XXXXXX")
fixture=$(cd "$fixture" && pwd -P)
case "$fixture" in
  "$workspace"/.agents/godot-check-fixture-*) ;;
  *) echo "FAIL godot verifier fixture escaped the workspace"; exit 1 ;;
esac
complete=false
cleanup() {
  if "$complete"; then
    rm -rf -- "$fixture"
  else
    echo "Retained godot verifier fixture: $fixture" >&2
    if [ -n "${transcript:-}" ] && [ -f "$transcript" ]; then
      tail -c 12000 "$transcript" >&2
    fi
    if [ -n "${guard_diagnostic:-}" ] && [ -f "$guard_diagnostic" ]; then
      tail -c 12000 "$guard_diagnostic" >&2
    fi
  fi
}
trap cleanup EXIT
mkdir -p "$fixture/tools" "$fixture/client/scripts"
cp tools/godot_check.sh "$fixture/tools/godot_check.sh"
touch "$fixture/client/scripts/ordinary.gd" \
  "$fixture/client/scripts/test_actor_state.gd" \
  "$fixture/client/scripts/test_second.gd"
fake="$fixture/fake-godot"
cat >"$fake" <<'FAKE'
#!/usr/bin/env bash
printf '%s\n' "$*" >> "$CALLS_FILE"
case "$*" in
  *--version*) echo '4.7.2 verifier fixture'; exit 0 ;;
  *--import*)
    case "$CASE" in
      import-exit) exit 7 ;;
      import-error) echo 'ERROR: import fixture'; exit 0 ;;
    esac
    exit 0 ;;
  *--check-only*)
    if [ "$CASE" = ordinary-parse-error ]; then echo 'Parse Error: ordinary fixture'; fi
    exit 0 ;;
esac
name=$(basename "${!#}" .gd)
case "$CASE" in
  harness-parse-error)
    if [ "$name" = test_actor_state ]; then echo 'Parse Error: harness fixture'; exit 0; fi
    ;;
  timeout|pass-then-timeout)
    if [ "$name" = test_actor_state ]; then
      if [ "$CASE" = pass-then-timeout ]; then echo "$name: PASS"; fi
      while :; do :; done
    fi
    ;;
  missing-pass) exit 0 ;;
  quoted-pass) echo "expected $name: PASS"; exit 0 ;;
  partial-pass) echo "$name: PASSING"; exit 0 ;;
  detailed-pass) printf '%s: PASS, checked details\r\n' "$name"; exit 0 ;;
  error-and-pass) echo 'SCRIPT ERROR: fixture' ;;
  debug-socket) echo 'Socket error: 10054.' ;;
  long-error-and-pass|long-pass)
    if [ "$name" = test_actor_state ]; then
      if [ "$CASE" = long-error-and-pass ]; then echo 'SCRIPT ERROR: large fixture'; fi
      if [ "$CASE" = long-pass ]; then echo "$name: PASS"; fi
      # Exceed pipe buffers after an early match, independent of scheduling.
      printf '%01048576d\n' 0
      if [ "$CASE" = long-error-and-pass ]; then echo "$name: PASS"; fi
      exit 0
    fi
    ;;
  verbose-failure)
    case "$*" in *--verbose*) echo 'retained-object-identity-fixture' ;; esac
    echo 'ERROR: exit resource fixture'
    for line in {1..30}; do echo "diagnostic continuation $line"; done
    ;;
esac
echo "$name: PASS"
if [ "$CASE" = exit-and-pass ]; then exit 9; fi
FAKE
chmod +x "$fake"
for scenario in pass debug-socket import-exit import-error ordinary-parse-error harness-parse-error missing-pass quoted-pass partial-pass detailed-pass error-and-pass exit-and-pass long-error-and-pass long-pass verbose-failure timeout pass-then-timeout; do
  status=0
  transcript="$fixture/scenario-$scenario.log"
  guard_diagnostic="$fixture/scenario-$scenario.guard.log"
  echo "BEGIN godot verifier scenario: $scenario ($transcript)"
  calls="$fixture/calls-$scenario.log"
  CASE="$scenario" CALLS_FILE="$calls" GODOT_BIN="$fake" LOCALEXCEPTION_CHECK_PROCESS_BIN="$runner" \
    LOCALEXCEPTION_CHECK_ENGINE_SHELL="$BASH" LOCALEXCEPTION_CHECK_TIMEOUT_MS=3000 \
    "$runner" --timeout-ms 30000 --output "$transcript" -- \
    "$BASH" "$fixture/tools/godot_check.sh" 2>"$guard_diagnostic" || status=$?
  echo "END  godot verifier scenario: $scenario (exit $status)"
  # Read a regular file after execution, never a process-substitution pipe
  # that an MSYS descendant could retain after the checker has exited.
  output=$(cat "$transcript")
  if grep -qE 'CHECK TIMEOUT|Check process failed:' "$guard_diagnostic" ||
     grep -qF 'Check process failed:' <<<"$output"; then
    echo "FAIL godot verifier scenario: $scenario (guard infrastructure failure)"
    exit 1
  fi
  if [ "$status" -ne 0 ] && [ "$status" -ne 1 ]; then
    echo "FAIL godot verifier scenario: $scenario (unexpected checker exit $status)"
    exit 1
  fi
  expected_pass=false
  if [ "$scenario" = pass ] || [ "$scenario" = debug-socket ] || [ "$scenario" = long-pass ] || [ "$scenario" = detailed-pass ]; then expected_pass=true; fi
  if { "$expected_pass" && [ "$status" -ne 0 ]; } ||
     { ! "$expected_pass" && [ "$status" -eq 0 ]; }; then
    echo "FAIL godot verifier scenario: $scenario (exit $status)"
    exit 1
  fi
  if [ "$scenario" = verbose-failure ] && ! grep -qF retained-object-identity-fixture <<<"$output"; then
    echo "FAIL godot verifier discarded verbose failure identity"
    exit 1
  fi
  if { [ "$scenario" = timeout ] || [ "$scenario" = pass-then-timeout ]; } &&
     { ! grep -qF 'CHECK TIMEOUT' <<<"$output" ||
       ! grep -qF 'END  test_actor_state harness (exit 124)' <<<"$output" ||
       ! grep -qF 'ok   test_second harness' <<<"$output"; }; then
    echo "FAIL godot verifier lost timeout diagnostics or skipped the next harness"
    exit 1
  fi
  summary=FAIL
  if "$expected_pass"; then summary=PASS; fi
  if ! grep -qF "Godot checks: $summary" <<<"$output"; then
    echo "FAIL godot verifier scenario: $scenario (missing aggregate $summary)"
    exit 1
  fi
  if [ "$scenario" = pass ]; then
    for name in ordinary test_actor_state test_second; do
      if [ "$(grep -cF "res://scripts/$name.gd" "$calls")" -ne 1 ]; then
        echo "FAIL godot verifier did not check $name exactly once"
        exit 1
      fi
    done
    if ! grep -qF -- '--check-only --script res://scripts/ordinary.gd' "$calls" ||
       ! grep -qF -- '--verbose --script res://scripts/test_actor_state.gd' "$calls" ||
       ! grep -qF -- '--verbose --script res://scripts/test_second.gd' "$calls"; then
      echo "FAIL godot verifier lost production parsing or harness execution"
      exit 1
    fi
  fi
  if [ "$scenario" != import-exit ] && [ "$scenario" != import-error ]; then
    if ! grep -qF 'BEGIN ordinary.gd' <<<"$output" ||
       ! grep -qF 'test_actor_state harness' <<<"$output" ||
       ! grep -qF 'test_second harness' <<<"$output"; then
      echo "FAIL godot verifier scenario: $scenario (incomplete script or harness discovery)"
      exit 1
    fi
  fi
  if "$expected_pass" && {
    [ "$(grep -cE '^ok   .*\.gd$' <<<"$output")" -ne 1 ] ||
    [ "$(grep -cE '^ok   .* harness$' <<<"$output")" -ne 2 ];
  }; then
    echo "FAIL godot verifier scenario: $scenario (unexpected discovery count)"
    exit 1
  fi
  echo "ok   godot verifier scenario: $scenario"
done
complete=true
