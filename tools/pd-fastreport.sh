#!/usr/bin/env bash
# pd-fastreport.sh — one command, the whole fast-test ladder for one APK.
#
# Usage:  scripts/pd-fastreport.sh <app.apk> [session-dir] [--no-mcp] [--keep]
#
# Runs, in order (stopping early if the static rung is fatal):
#   1. pengux triage           static checks, hints, ~0.1 s
#   2. live boot               pengux-live-run.sh -> agent up -> first frame
#   3. agent round-trips       ping (30x), probe (live view tree)
#   4. screenshot+OCR          newest frame -> PNG (-> OCR with tesseract if present)
#   5. MCP stdio e2e           pengux-mcp-smoke.py (best effort, --no-mcp to skip)
#   6. teardown + report
#
# Needs the webview/per-app flags already in place for WebView-heavy apps
# (chmod 444 the webview.apk; see pengux-setup.sh), and a non-root runtime user
# (interface user via the same sudo -u logic as pengux-live-run.sh).
set -euo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/pengux-lib.sh
. "$HERE/pengux-lib.sh"
TARGET=$(pengux_target)

APK=${1:?usage: pd-fastreport.sh <app.apk> [session-dir] [--no-mcp] [--keep]}
[ -f "$APK" ] || { echo "pd-fastreport: no such APK: $APK" >&2; exit 2; }
SESSION=${2:-/tmp/px-report}
DO_MCP=1
KEEP=0
for a in "$@"; do case "$a" in --no-mcp) DO_MCP=0;; --keep) KEEP=1;; esac; done

T0=$(python3 -c "import time;print(time.monotonic())")
note() { echo "== $*"; }

APK_ABS=$(cd "$(dirname "$APK")" && pwd)/$(basename "$APK")

note "1. static triage"
"$TARGET/pengux" triage "$APK_ABS"

note "2. live boot: $APK_ABS -> $SESSION"
"$HERE/pengux-live-run.sh" "$APK_ABS" "$SESSION"
export PENGUDROID_AGENT_CMD="$SESSION/agent.cmd" PENGUDROID_AGENT_OUT="$SESSION/agent.out"
for i in $(seq 1 40); do
    if "$TARGET/pengux" cmd ping >/dev/null 2>&1; then
        note "agent ready after ${i}s"
        break
    fi
    [ "$i" = "40" ] && { echo "pd-fastreport: agent never came up; see $SESSION/launch.log" >&2; exit 1; }
    sleep 1
done

note "3. agent round-trips"
"$TARGET/pengux" cmd probe | head -1
p50=$("$TARGET/pengux" --version >/dev/null; python3 - "$TARGET/pengux" <<'PY'
import subprocess, sys, time
pengux = sys.argv[1]
ts = []
for _ in range(30):
    t0 = time.monotonic_ns()
    subprocess.run([pengux, "cmd", "ping"], capture_output=True)
    ts.append((time.monotonic_ns()-t0)/1e6)
ts.sort()
print(f"{ts[15]:.1f}")
PY
)
note "ping round-trip median: ${p50} ms"

note "4. screenshot (+ OCR if available)"
SHOT="$SESSION/final.png"
# The first frame can lag the agent (app still laying out); wait for one before
# screenshotting instead of failing on an empty frames dir.
for i in $(seq 1 20); do
    [ "$(ls "$SESSION/frames"/*.ppm 2>/dev/null | wc -l)" -gt 0 ] && break
    sleep 1
done
if "$TARGET/pengux" shot --frame-dir "$SESSION/frames" --out "$SHOT" >/dev/null 2>&1; then
    echo "saved $SHOT ($(stat -c %s "$SHOT" 2>/dev/null || echo 0) bytes)"
else
    echo "no frames captured; leaving $SESSION/frames for inspection" >&2
fi
if [ -s "$SHOT" ] && command -v tesseract >/dev/null 2>&1; then
    echo "--- OCR ---"; tesseract "$SHOT" - 2>/dev/null | grep -v '^\s*$' | head -20
elif [ -s "$SHOT" ]; then
    echo "(tesseract not installed; skipping OCR)"
fi

if [ "$DO_MCP" = "1" ]; then
    note "5. MCP stdio end-to-end"
    python3 "$HERE/pengux-mcp-smoke.py" "$SESSION" "$APK_ABS" || {
        echo "pd-fastreport: MCP smoke FAILED (see above)" >&2
    }
fi

FIXTURE="$HERE/../fixtures/sensors-app/run-test.sh"
if [ -f "$FIXTURE" ] && command -v gcc >/dev/null 2>&1; then
    note "6. virtual sensors (native NDK fixture, same shim)"
    ( cd "$(dirname "$FIXTURE")" && sh "$FIXTURE" ) 2>&1 | tail -4
else
    note "6. virtual sensors skipped (no $FIXTURE, or gcc unavailable)"
fi

if [ "$KEEP" = "1" ]; then
    note "leaving the guest running (--keep)"
else
    pengux_reap "$(pengux_run_user)"
fi

TE=$(python3 -c "import time;print(f'{time.monotonic()-$T0:.1f}')")
echo
echo "==== pd-fastreport: done in ${TE}s — session $SESSION, shot $SHOT ===="
