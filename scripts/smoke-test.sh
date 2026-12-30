#!/usr/bin/env bash
# Launch the real app and check that it opens, shows live data, and explains itself when it can't.
#
#   ./scripts/smoke-test.sh [path/to/respeek]     (default: target/release/respeek)
#
# Uses the current display, or a virtual one from `xvfb-run` when there is none or when
# SMOKE_HEADLESS=1. Settings and caches go to a temporary folder and the app gets a message bus of
# its own, so your settings and a Respeek you have open are never touched.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$(realpath "${1:-$ROOT/target/release/respeek}")"
[[ -x "$BIN" ]] || { echo "smoke-test: no program at $BIN" >&2; exit 1; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
export XDG_CONFIG_HOME="$TMP/config" XDG_DATA_HOME="$TMP/data" XDG_CACHE_HOME="$TMP/cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"

# A bare session bus. The default one would also start portals and a keyring, which can stall GTK.
cat > "$TMP/bus.conf" <<'BUS'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
BUS
command -v dbus-run-session >/dev/null || { echo "smoke-test: dbus-run-session is needed (package dbus)" >&2; exit 1; }
RUN=(timeout --kill-after=5 60 dbus-run-session --config-file="$TMP/bus.conf" --)
if [[ "${SMOKE_HEADLESS:-}" == 1 || ( -z "${WAYLAND_DISPLAY:-}" && -z "${DISPLAY:-}" ) ]]; then
  command -v xvfb-run >/dev/null || { echo "smoke-test: xvfb-run is needed without a display" >&2; exit 1; }
  unset WAYLAND_DISPLAY DISPLAY
  export GDK_BACKEND=x11
  RUN+=(xvfb-run -a -s "-screen 0 1280x800x24")
fi

fail() { echo "FAIL  $1" >&2; sed 's/^/      /' "$TMP/out" >&2; exit 1; }

"$BIN" --version >"$TMP/out" 2>&1 || fail "--version"
echo "ok    $(cat "$TMP/out")"

"${RUN[@]}" "$BIN" --smoke-test >"$TMP/out" 2>&1 || fail "the app did not open and show live data"
grep -q "smoke test: ok" "$TMP/out" || fail "the app exited without reporting live data"
echo "ok    $(grep "smoke test: ok" "$TMP/out")"

# Opening a maximized window must not overwrite the size it goes back to. (Without a window manager,
# as under Xvfb, nothing gets maximized and this passes trivially.)
mkdir -p "$XDG_CONFIG_HOME/respeek"
printf 'window_width = 811\nwindow_height = 522\nis_maximized = true\nfirst_time_running = false\n' > "$XDG_CONFIG_HOME/respeek/settings.toml"
"${RUN[@]}" timeout 5 "$BIN" >"$TMP/out" 2>&1 || true
grep -E '^(window_|is_max)' "$XDG_CONFIG_HOME/respeek/settings.toml" > "$TMP/saved"
[[ "$(tr -d '\n' < "$TMP/saved")" == "window_width = 811window_height = 522is_maximized = true" ]] || { cp "$TMP/saved" "$TMP/out"; fail "opening a maximized window changed the saved size"; }
echo "ok    the saved window size survives opening maximized"

# A missing collector must end in a clear message, not in silence or a hang.
if RESPEEK_MAGPIE_PATH="$TMP/no-such-magpie" "${RUN[@]}" "$BIN" --smoke-test >"$TMP/out" 2>&1; then
  fail "a missing collector went unnoticed"
fi
grep -q "could not start its data collector" "$TMP/out" || fail "a missing collector is not explained"
echo "ok    a missing collector is reported clearly"

# So must a collector that starts and then keeps crashing.
printf '#!/bin/sh\nexit 127\n' > "$TMP/crashing-magpie" && chmod +x "$TMP/crashing-magpie"
if RESPEEK_MAGPIE_PATH="$TMP/crashing-magpie" "${RUN[@]}" "$BIN" --smoke-test >"$TMP/out" 2>&1; then
  fail "a crashing collector went unnoticed"
fi
grep -q "keeps stopping" "$TMP/out" || fail "a crashing collector is not explained"
echo "ok    a crashing collector is reported clearly"

# Opening Respeek again must leave exactly one copy running. Which one is a race when both start at
# nearly the same time.
cat > "$TMP/twice" <<'TWICE'
"$1" & a=$!
sleep "$2"
"$1" & b=$!
for _ in $(seq 100); do
  kill -0 $a 2>/dev/null && kill -0 $b 2>/dev/null || break
  sleep 0.1
done
sleep 2
running=0
for copy in $a $b; do
  if kill -0 $copy 2>/dev/null; then
    running=$((running + 1))
    kill $copy
  else
    wait $copy || { echo "a copy exited with $?"; exit 1; }
  fi
done
[ $running = 1 ] || { echo "$running copies are running instead of 1"; exit 1; }
TWICE
for gap in 0.2 4; do
  "${RUN[@]}" bash "$TMP/twice" "$BIN" "$gap" >"$TMP/out" 2>&1 || fail "launching twice, ${gap}s apart"
done
echo "ok    launching twice leaves one window open"
