#!/usr/bin/env bash
# Visual QA tour: boot a server with bots, walk every player-facing state,
# save a still and a measurement for each, and build a contact sheet.
#
# Needs a real framebuffer. On Windows run it from Git Bash and it uses the
# console binary directly. On Linux bare --headless has no framebuffer and
# every still comes back empty, so the client gets an X display: on a Wayland
# desktop the tour starts its own rootful Xwayland, rendered on the GPU, with a
# free display number so parallel tours never collide; elsewhere it starts
# Xvfb, rendered in software. LOCALEXCEPTION_QA_DISPLAY names an existing X display
# instead. A tiling compositor may resize the nested window; stills and frame
# timing read Godot's own viewport at the manifest size, not the screen.
#
# LOCALEXCEPTION_QA_SCRIPT names a review script that extends the tour (for example
# res://qa/m06_combat_review.gd); the default is res://scripts/qa_tour.gd.
#
# LOCALEXCEPTION_QA_QUALITY=potato|low|medium|high|ultra runs the whole tour on that
# graphics tier; a state's own "graphics" options still win for that state.
#
# The tour renders what players get (#537): Forward+ (client/project.godot),
# on Vulkan under Linux and the platform's default driver elsewhere.
# LOCALEXCEPTION_QA_RENDERER=compatibility runs the Compatibility (OpenGL) fallback
# instead, as its own labelled check; LOCALEXCEPTION_RENDER_DRIVER still names a
# driver outright. Every manifest records the renderer, driver and preset that
# actually drew it, and the wrapper says so when Godot fell back. Xvfb has no
# Vulkan, so a software display runs the Compatibility pass only.
#
# LOCALEXCEPTION_QA_LOCAL_MISSION=<mission id> with LOCALEXCEPTION_QA_RUN_FIXTURE=<directory
# holding a saved run.json> photographs a carried campaign run instead: the
# fixture is copied into the tour's own run directory and the tour resumes it
# through the same durable local child the desktop menu launches
# (--local-mission ... --run-mode resume), so the mission starts with the
# saved kit, health, continues and difficulty. tools/qa_m17_carried.sh makes
# such a fixture.
#
# Usage: tools/qa_tour.sh [--publish | --arenas] [output directory]
#   --arenas watches, joins and leaves a fresh live match on all eight maps.
#   Each map gets its own folder. Set LOCALEXCEPTION_QA_RENDERER=compatibility
#   to repeat the same checks on OpenGL.
#   --publish also runs a short team deathmatch pass and a Recall Notice
#   arrival pass on the Level 1 map file, a labelled Compatibility pass of
#   the main tour (under compatibility/, never published), copies the approved
#   stills into docs/screenshots/ (what the README shows) and removes any
#   published tour_* still this run did not produce. Run it after any change a
#   player would see.
# Default output: .agents/qa/<stamp>/ (gitignored), with a `latest` copy.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAMP="$(date -u +%Y%m%d-%H%M%S)"
PUBLISH=0
ARENAS=0
if [ "${1:-}" = "--arenas" ]; then
  ARENAS=1
  shift
elif [ "${1:-}" = "--publish" ]; then
  PUBLISH=1
  shift
fi
OUT_DIR="${1:-$ROOT/.agents/qa/$STAMP}"
SERVER_PORT="${LOCALEXCEPTION_PORT:-6767}"
SERVER_URL="${LOCALEXCEPTION_SERVER:-127.0.0.1:$SERVER_PORT}"
BOTS="${LOCALEXCEPTION_QA_BOTS:-5}"
case "${LOCALEXCEPTION_QA_RENDERER:-forward_plus}" in
  forward_plus|forward+) QA_RENDERER=forward_plus ;;
  compatibility|gl_compatibility) QA_RENDERER=gl_compatibility ;;
  *) echo "qa_tour: LOCALEXCEPTION_QA_RENDERER must be forward_plus or compatibility" >&2; exit 1 ;;
esac

# An unrelated listener can satisfy the readiness probe while this server
# fails to bind. Refuse that port before building or launching the tour.
if (exec 3<>"/dev/tcp/127.0.0.1/$SERVER_PORT") 2>/dev/null; then
  echo "qa_tour: port $SERVER_PORT is already in use; choose LOCALEXCEPTION_PORT" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
# Godot changes its working directory to the project. A relative path otherwise
# saves the images in a different directory from the wrapper's logs and publish.
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
# The boot menu previews the local campaign run. Give this tour its own
# absolute save directory so captures never depend on a player's real run.
if command -v cygpath >/dev/null 2>&1; then
  export LOCALEXCEPTION_RUN_DIR="$(cygpath -w "$OUT_DIR/run")"
else
  export LOCALEXCEPTION_RUN_DIR="$OUT_DIR/run"
fi

# Godot 4.8. LOCALEXCEPTION_GODOT wins; then the console binary on Windows; then PATH.
GODOT_BIN="${LOCALEXCEPTION_GODOT:-${GODOT_BIN:-}}"
if [ -z "$GODOT_BIN" ]; then
  for candidate in \
    "/c/GitHub/_toolchains/godot/Godot_v4.8-stable_win64_console.exe" \
    "/c/Program Files/Godot/Godot_v4.8-stable_win64_console.exe" \
    "$HOME/godot/Godot_v4.8-stable_win64_console.exe"; do
    [ -x "$candidate" ] && GODOT_BIN="$candidate" && break
  done
fi
if [ -z "$GODOT_BIN" ]; then
  if command -v godot >/dev/null 2>&1; then
    GODOT_BIN="$(command -v godot)"
  elif command -v Godot_v4.8-stable_linux.x86_64 >/dev/null 2>&1; then
    GODOT_BIN="$(command -v Godot_v4.8-stable_linux.x86_64)"
  fi
fi
if [ -z "$GODOT_BIN" ]; then
  echo "qa_tour: no Godot 4.8 found. Set LOCALEXCEPTION_GODOT to the binary." >&2
  exit 1
fi

echo "qa_tour: godot   $GODOT_BIN"
echo "qa_tour: output  $OUT_DIR"

# A server with bots, so the tour has a match to photograph.
cargo build -p localexception-server --release --locked >"$OUT_DIR/build.log" 2>&1 || {
  echo "qa_tour: server build failed" >&2; exit 1; }
SERVER_ARGS=(--bind "127.0.0.1:$SERVER_PORT" --bots "$BOTS")
if [ -n "${LOCALEXCEPTION_QA_MAP_FILE:-}" ]; then
  SERVER_ARGS+=(--map-file "$LOCALEXCEPTION_QA_MAP_FILE")
else
  SERVER_ARGS+=(--map "${LOCALEXCEPTION_QA_MAP:-1}")
fi
if [ -n "${LOCALEXCEPTION_QA_DIFFICULTY:-}" ]; then
  SERVER_ARGS+=(--difficulty "$LOCALEXCEPTION_QA_DIFFICULTY")
fi
if [ "${LOCALEXCEPTION_QA_CAMPAIGN_RUN:-0}" = "1" ]; then
  SERVER_ARGS+=(--campaign-run)
fi
if [ "${LOCALEXCEPTION_QA_SOLO_BROADCAST:-0}" = "1" ]; then
  SERVER_ARGS+=(--solo-broadcast)
fi
if [ "${LOCALEXCEPTION_QA_NO_ROUND_EVENTS:-0}" = "1" ]; then
  SERVER_ARGS+=(--no-round-events)
fi
# A rule set for the tour server: LOCALEXCEPTION_QA_MODE=tdm, LOCALEXCEPTION_QA_MUTATORS="rail-only two-lives".
if [ -n "${LOCALEXCEPTION_QA_MODE:-}" ]; then
  SERVER_ARGS+=(--mode "$LOCALEXCEPTION_QA_MODE")
fi
if [ -n "${LOCALEXCEPTION_QA_FRAG_LIMIT:-}" ]; then
  SERVER_ARGS+=(--frag-limit "$LOCALEXCEPTION_QA_FRAG_LIMIT")
fi
if [ -n "${LOCALEXCEPTION_QA_CAPTURE_LIMIT:-}" ]; then
  SERVER_ARGS+=(--capture-limit "$LOCALEXCEPTION_QA_CAPTURE_LIMIT")
fi
if [ -n "${LOCALEXCEPTION_QA_SEED:-}" ]; then
  SERVER_ARGS+=(--seed "$LOCALEXCEPTION_QA_SEED")
fi
for mutator in ${LOCALEXCEPTION_QA_MUTATORS:-}; do
  SERVER_ARGS+=(--mutator "$mutator")
done
# Fun metrics on the tour server: LOCALEXCEPTION_QA_FUN_METRICS=1. The files land in
# the tour's own run directory, never a host's.
if [ "${LOCALEXCEPTION_QA_FUN_METRICS:-0}" = "1" ]; then
  SERVER_ARGS+=(--fun-metrics)
fi
# Rotation and the podium's map vote: LOCALEXCEPTION_QA_MAP_ROTATE=1, and
# LOCALEXCEPTION_QA_MAP_OFF="7 8" for maps the rotation skips.
if [ "${LOCALEXCEPTION_QA_MAP_ROTATE:-0}" = "1" ]; then
  SERVER_ARGS+=(--map-rotate)
  for off in ${LOCALEXCEPTION_QA_MAP_OFF:-}; do
    SERVER_ARGS+=(--map-off "$off")
  done
fi
SERVER_PID=""
cleanup() {
  [ -n "$SERVER_PID" ] && kill "$SERVER_PID" >/dev/null 2>&1
  [ -n "${DISPLAY_PID:-}" ] && kill "$DISPLAY_PID" >/dev/null 2>&1
  return 0
}
trap cleanup EXIT

# Start a tour server with the given arguments and wait for its port.
# A tour against a server that never started photographs an empty grey room
# and calls it a game, which is exactly what happened the first time this ran.
start_server() {
  local log="$1"
  shift
  "${CARGO_TARGET_DIR:-$ROOT/target}/release/localexception-server" "$@" >"$log" 2>&1 &
  SERVER_PID=$!
  local up=0
  for _ in $(seq 1 50); do
    if ! kill -0 "$SERVER_PID" 2>/dev/null; then break; fi
    if (exec 3<>"/dev/tcp/127.0.0.1/$SERVER_PORT") 2>/dev/null; then exec 3>&- 3<&-; up=1; break; fi
    sleep 0.2
  done
  if [ "$up" -ne 1 ]; then
    echo "qa_tour: server never came up on port $SERVER_PORT" >&2
    tail -5 "$log" >&2
    exit 1
  fi
}

stop_server() {
  [ -n "$SERVER_PID" ] && kill "$SERVER_PID" >/dev/null 2>&1
  wait "$SERVER_PID" 2>/dev/null
  SERVER_PID=""
  # The next pass binds the same port; wait until this one has let it go.
  for _ in $(seq 1 50); do
    (exec 3<>"/dev/tcp/127.0.0.1/$SERVER_PORT") 2>/dev/null || return 0
    sleep 0.2
  done
}

# The renderer arguments for one pass: forward_plus or gl_compatibility.
render_args() {
  local method="$1"
  if [ "$method" = "gl_compatibility" ]; then
    echo "--rendering-method gl_compatibility --rendering-driver ${LOCALEXCEPTION_RENDER_DRIVER:-opengl3}"
  elif [ -n "${LOCALEXCEPTION_RENDER_DRIVER:-}" ]; then
    echo "--rendering-method forward_plus --rendering-driver $LOCALEXCEPTION_RENDER_DRIVER"
  elif [ "$(uname -s)" = "Linux" ]; then
    echo "--rendering-method forward_plus --rendering-driver vulkan"
  else
    echo "--rendering-method forward_plus"
  fi
}

# The renderer a manifest says drew its stills.
drawn_renderer() {
  grep -o '"renderer": *"[a-z_]*"' "$1" 2>/dev/null | head -1 | sed 's/.*"\([a-z_]*\)"$/\1/'
}

# Run the tour client once into a directory, with an optional manifest and
# renderer (default: the run's renderer).
run_client() {
  local dir="$1" manifest="${2:-}" method="${3:-$QA_RENDERER}"
  local run=("$GODOT_BIN" --path "$ROOT/client")
  # shellcheck disable=SC2207 # render_args prints flags without spaces in values
  run+=($(render_args "$method"))
  run+=(--windowed --resolution 1280x720 --script "${LOCALEXCEPTION_QA_SCRIPT:-res://scripts/qa_tour.gd}")
  if [ -n "${LOCALEXCEPTION_QA_POSITION:-}" ]; then
    run+=(--position "$LOCALEXCEPTION_QA_POSITION")
  fi
  # A shared host can keep the tour off its sound card (LOCALEXCEPTION_QA_AUDIO_DRIVER=Dummy,
  # or LOCALEXCEPTION_AUDIO_DRIVER); audio-level states then measure nothing.
  local audio_driver="${LOCALEXCEPTION_QA_AUDIO_DRIVER:-${LOCALEXCEPTION_AUDIO_DRIVER:-}}"
  if [ -n "$audio_driver" ]; then
    run+=(--audio-driver "$audio_driver")
  fi
  local status
  if [ "$(uname -s)" != "Linux" ]; then
    LOCALEXCEPTION_QA_DIR="$dir" LOCALEXCEPTION_QA_MANIFEST="$manifest" "${run[@]}" >"$dir/client.log" 2>&1
    status=$?
  elif [ "$QA_SOFTWARE" = "1" ]; then
    env -u WAYLAND_DISPLAY DISPLAY="$QA_DISPLAY" LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
      LOCALEXCEPTION_QA_DIR="$dir" LOCALEXCEPTION_QA_MANIFEST="$manifest" "${run[@]}" >"$dir/client.log" 2>&1
    status=$?
  else
    env -u WAYLAND_DISPLAY DISPLAY="$QA_DISPLAY" \
      LOCALEXCEPTION_QA_DIR="$dir" LOCALEXCEPTION_QA_MANIFEST="$manifest" "${run[@]}" >"$dir/client.log" 2>&1
    status=$?
  fi
  cat "$dir/client.log"
  if [ "$status" -ne 0 ] || grep -qiE 'SCRIPT ERROR|Parse Error|(^|[[:space:]])ERROR:' "$dir/client.log"; then
    echo "qa_tour: the tour failed (exit $status). Server log: $dir/server.log" >&2
    exit 1
  fi
  if [ ! -s "$dir/contact.png" ] || [ ! -s "$dir/manifest.json" ]; then
    echo "qa_tour: missing capture artifacts in $dir" >&2
    exit 1
  fi
  local drawn
  drawn="$(drawn_renderer "$dir/manifest.json")"
  echo "qa_tour: $dir drawn with ${drawn:-an unrecorded renderer} (asked for $method)"
  if [ "$drawn" != "$method" ]; then
    echo "qa_tour: Godot fell back from $method to ${drawn:-unknown}; these stills are not what players see" >&2
    # Published stills must be what a player's default renderer draws.
    if [ "$PUBLISH" = 1 ] || [ "$ARENAS" = 1 ]; then
      exit 1
    fi
  fi
}

export LOCALEXCEPTION_SERVER="$SERVER_URL"

# Import the project first. Running a script against a project Godot has never
# imported gives a client with no textures: every scene that references one
# fails to parse, and the tour photographs an empty grey room with a working
# HUD over it. Incremental, so it costs nothing once warm.
echo "qa_tour: importing assets"
"$GODOT_BIN" --path "$ROOT/client" --headless --import >"$OUT_DIR/import.log" 2>&1 || {
  echo "qa_tour: asset import failed; see $OUT_DIR/import.log" >&2
  exit 1
}
if grep -qiE 'SCRIPT ERROR|Parse Error|(^|[[:space:]])ERROR:' "$OUT_DIR/import.log"; then
  echo "qa_tour: import reported errors; see $OUT_DIR/import.log" >&2
  exit 1
fi

QA_DISPLAY="${LOCALEXCEPTION_QA_DISPLAY:-}"
QA_SOFTWARE=0
if [ "$(uname -s)" = "Linux" ] && [ -z "$QA_DISPLAY" ]; then
  if [ -n "${WAYLAND_DISPLAY:-}" ] && command -v Xwayland >/dev/null 2>&1; then
    # Rootful, so no window manager inside it moves or resizes the client.
    # Name the display and never pass -displayfd: with it Xwayland skips the
    # /tmp/.X<n>-lock check, and left to choose it took the desktop's :0,
    # replaced that X socket and removed it on exit. Without it the lock is
    # honoured, so two tours racing for one number leave the loser to exit and
    # try the next. Ready means our lock and our socket both exist.
    display_number=""
    for candidate in $(seq 90 129); do
      [ -e "/tmp/.X$candidate-lock" ] || [ -e "/tmp/.X11-unix/X$candidate" ] && continue
      Xwayland ":$candidate" -geometry 1920x1080 -noreset >"$OUT_DIR/xwayland.log" 2>&1 &
      DISPLAY_PID=$!
      for _ in $(seq 1 100); do
        if [ -S "/tmp/.X11-unix/X$candidate" ] && \
          [ "$(tr -dc '0-9' <"/tmp/.X$candidate-lock" 2>/dev/null)" = "$DISPLAY_PID" ]; then
          display_number="$candidate"
          break
        fi
        kill -0 "$DISPLAY_PID" 2>/dev/null || break
        sleep 0.1
      done
      [ -n "$display_number" ] && break
      kill "$DISPLAY_PID" >/dev/null 2>&1
      DISPLAY_PID=""
    done
    if [ -z "$display_number" ]; then
      echo "qa_tour: no nested Xwayland display came up on :90 to :129; see $OUT_DIR/xwayland.log" >&2
      exit 1
    fi
    QA_DISPLAY=":$display_number"
  else
    command -v Xvfb >/dev/null 2>&1 || {
      echo "qa_tour: Linux needs Xwayland under Wayland, Xvfb or LOCALEXCEPTION_QA_DISPLAY for a framebuffer" >&2; exit 1; }
    DISPLAY_NUM="${DISPLAY_NUM:-99}"
    Xvfb ":$DISPLAY_NUM" -screen 0 1280x720x24 >/dev/null 2>&1 &
    DISPLAY_PID=$!
    QA_DISPLAY=":$DISPLAY_NUM"
    QA_SOFTWARE=1
    sleep 1
  fi
  echo "qa_tour: display $QA_DISPLAY ($([ "$QA_SOFTWARE" = "1" ] && echo "Xvfb, software" || echo "nested Xwayland, GPU"))"
fi
if [ "$QA_SOFTWARE" = "1" ] && [ "$QA_RENDERER" = "forward_plus" ]; then
  if [ "$PUBLISH" = "1" ]; then
    echo "qa_tour: --publish needs Forward+ on a GPU display; Xvfb renders Compatibility only" >&2
    exit 1
  fi
  echo "qa_tour: Xvfb has no Vulkan; this run is the Compatibility pass, labelled as such" >&2
  QA_RENDERER=gl_compatibility
fi
echo "qa_tour: renderer $QA_RENDERER"

# A saved run resumes in the durable local child. It binds its own loopback
# port and prints one readiness line; its stdin is the parent lease, held open
# until the tour ends.
start_local_run() {
  local log="$1"
  [ -f "${LOCALEXCEPTION_QA_RUN_FIXTURE:-}/run.json" ] || {
    echo "qa_tour: LOCALEXCEPTION_QA_LOCAL_MISSION needs LOCALEXCEPTION_QA_RUN_FIXTURE with a run.json" >&2; exit 1; }
  mkdir -p "$OUT_DIR/run"
  cp "$LOCALEXCEPTION_QA_RUN_FIXTURE/run.json" "$OUT_DIR/run/run.json" || exit 1
  LEASE="$OUT_DIR/run.lease"
  rm -f "$LEASE"
  mkfifo "$LEASE" || exit 1
  exec 7<>"$LEASE"
  LOCALEXCEPTION_RUN_DIR="$OUT_DIR/run" "${CARGO_TARGET_DIR:-$ROOT/target}/release/localexception-server" \
    --local-mission "$LOCALEXCEPTION_QA_LOCAL_MISSION" --run-mode resume --seed "${LOCALEXCEPTION_QA_SEED:-42}" \
    <"$LEASE" >"$OUT_DIR/ready.json" 2>"$log" &
  SERVER_PID=$!
  local url=""
  for _ in $(seq 1 100); do
    kill -0 "$SERVER_PID" 2>/dev/null || break
    url=$(grep -o '"url":"ws://[^"]*"' "$OUT_DIR/ready.json" 2>/dev/null | head -1 | sed 's/"url":"ws:\/\///; s/"$//')
    [ -n "$url" ] && break
    sleep 0.1
  done
  if [ -z "$url" ]; then
    echo "qa_tour: the local run never became ready" >&2
    tail -5 "$log" >&2
    exit 1
  fi
  export LOCALEXCEPTION_SERVER="$url"
  echo "qa_tour: local run $LOCALEXCEPTION_QA_LOCAL_MISSION ready at $url"
}

# One import and display, fresh process and settings per arena. Retain every
# failure and keep the separate README tour and latest pointer untouched.
if [ "$ARENAS" = 1 ]; then
  export LOCALEXCEPTION_SERVER="127.0.0.1:$SERVER_PORT"
  unset LOCALEXCEPTION_QA_SCRIPT
  failed=0
  for map in 1 2 3 4 5 6 7 8; do
    dir="$OUT_DIR/map$map"
    mkdir -p "$dir" || exit 1
    export LOCALEXCEPTION_QA_MAP="$map"
    start_server "$dir/server.log" --bind "$LOCALEXCEPTION_SERVER" --bots "$BOTS" \
      --map "$map" --seed "${LOCALEXCEPTION_QA_SEED:-42}" --frag-limit 100
    if ! (run_client "$dir" res://qa/arenas.json); then
      echo "qa_tour: map $map FAILED" >&2
      failed=1
    fi
    stop_server
  done
  exit "$failed"
fi

if [ -n "${LOCALEXCEPTION_QA_LOCAL_MISSION:-}" ]; then
  start_local_run "$OUT_DIR/server.log"
  run_client "$OUT_DIR" "${LOCALEXCEPTION_QA_MANIFEST:-}"
  kill "$SERVER_PID" >/dev/null 2>&1
  wait "$SERVER_PID" 2>/dev/null
  SERVER_PID=""
  exec 7>&-
  rm -f "$LEASE"
else
  start_server "$OUT_DIR/server.log" "${SERVER_ARGS[@]}"
  run_client "$OUT_DIR" "${LOCALEXCEPTION_QA_MANIFEST:-}"
  stop_server
fi

# A `latest` pointer so the critique step never has to know the stamp.
# Remove only previous tour files, never recursively delete a computed path.
mkdir -p "$ROOT/.agents/qa/latest"
if [ "$OUT_DIR" != "$ROOT/.agents/qa/latest" ]; then
  rm -f "$ROOT/.agents/qa/latest/"*.png "$ROOT/.agents/qa/latest/manifest.json"
  cp "$OUT_DIR"/*.png "$OUT_DIR"/manifest.json "$ROOT/.agents/qa/latest/" || exit 1
fi

# `--publish` copies the approved tour into docs/screenshots/. The README
# embeds the first-person view and the watched match. Do not add the rest
# back to the README.
if [ "${PUBLISH:-0}" = "1" ]; then
  # Team stills come from their own pass against a team deathmatch server, so
  # they are regenerated with every publish instead of going stale.
  TEAM_DIR="$OUT_DIR/team"
  mkdir -p "$TEAM_DIR"
  start_server "$TEAM_DIR/server.log" --bind "127.0.0.1:$SERVER_PORT" --bots "$BOTS" --map 1 --mode tdm
  run_client "$TEAM_DIR" "res://qa/team_tour.json"
  stop_server

  # The README's Recall Notice still comes from the Level 1 map file on every
  # publish, so it carries the current level art and campaign HUD.
  M01_DIR="$OUT_DIR/m01"
  mkdir -p "$M01_DIR"
  start_server "$M01_DIR/server.log" --bind "127.0.0.1:$SERVER_PORT" --bots 0 --seed 42 \
    --map-file "$ROOT/server/maps/m01-recall-notice.json"
  run_client "$M01_DIR" "res://qa/readme_m01.json"
  stop_server

  # The Compatibility fallback, checked as its own labelled pass of the main
  # tour. Nothing from it is published: players see Forward+.
  COMPAT_DIR="$OUT_DIR/compatibility"
  mkdir -p "$COMPAT_DIR"
  start_server "$COMPAT_DIR/server.log" "${SERVER_ARGS[@]}"
  run_client "$COMPAT_DIR" "${LOCALEXCEPTION_QA_MANIFEST:-}" gl_compatibility
  stop_server

  published=0
  kept=()
  shopt -s nullglob
  while IFS='|' read -r pass state dest; do
    [ -z "$state" ] && continue
    source_dir="$OUT_DIR"
    [ "$pass" = "team" ] && source_dir="$TEAM_DIR"
    [ "$pass" = "m01" ] && source_dir="$M01_DIR"
    # State names survive additions to the tour; ordinal filenames do not.
    matches=("$source_dir/"*"_${state}.png")
    if [ "${#matches[@]}" -eq 1 ]; then
      cp "${matches[0]}" "$ROOT/docs/screenshots/$dest" || exit 1
      kept+=("$dest")
      published=$((published + 1))
    else
      echo "qa_tour: expected one capture for $state, found ${#matches[@]}" >&2
      exit 1
    fi
  done <<'SHOTS'
main|hud_first_person|tour_first_person_16x9.png
main|combat_follow|tour_combat_follow_16x9.png
main|body_human|tour_body_human_16x9.png
main|body_synthetic|tour_body_synthetic_16x9.png
main|arena_overview|tour_arena_overview_16x9.png
main|shot_effects_strip|tour_shot_strip.png
main|rail_impact_strip|tour_rail_impact_strip.png
main|boot_menu|tour_menu_16x9.png
main|multiplayer_menu|tour_multiplayer_16x9.png
main|spectator_chase|tour_spectator_16x9.png
main|profile_menu|tour_profile_16x9.png
main|settings_menu|tour_settings_16x9.png
main|campaign_difficulty|tour_difficulty_16x9.png
main|service_record|tour_records_16x9.png
team|team_first_person|tour_team_first_person_16x9.png
team|team_spectator|tour_team_spectator_16x9.png
m01|recall_notice_arrival|m01_intake_16x9.png
SHOTS
  # Every published tour still is one this run produced. A tour_* file the
  # tour no longer makes is removed, so a stale capture cannot ship again.
  for existing in "$ROOT/docs/screenshots/"tour_*.png; do
    name="$(basename "$existing")"
    if [[ " ${kept[*]} " != *" $name "* ]]; then
      rm -f "$existing"
      echo "qa_tour: removed stale $name (no tour state produces it)"
    fi
  done
  echo "qa_tour: published $published stills into docs/screenshots/"
fi

echo "qa_tour: done. Contact sheet: $OUT_DIR/contact.png"
