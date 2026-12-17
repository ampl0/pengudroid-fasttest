#!/usr/bin/env bash
# Launch an APK with the package binaries and a live agent channel.
#
# Usage: tools/pengux-live-run.sh <apk> <session-dir> [extra launcher args...]
#
# The app runs unprivileged (ART refuses to run as root): as $PENGUX_RUN_AS if
# set, else as the installer-created 'pengu' user when we're root, else as the
# current user (GitHub runners / desktops). All path choices (HOME,
# XDG_RUNTIME_DIR, wayland) resolve per-user, so the same script works in the
# sandbox container and on a plain Linux box.
#
# It sets up:
#   * PENGUDROID_AGENT_CMD=<session>/agent.cmd  (append-only command file)
#   * PENGUDROID_AGENT_OUT=<session>/agent.out  (acks)
#   * PENGUDROID_DUMP_FRAME=<session>/frames/frame.ppm (every frame)
#   * MANGOHUD_CONFIG=no_display=1 (clean screenshots)
#   * PENGUDROID_WEBVIEW_SWITCHES for Chromium/SwiftShader in the guest
#
# Binaries are staged in <session>/bin so `pengudroid` finds
# libpengudroid_gleshim.so / libpengudroid_shim.so / pengudroid-daemon
# next to itself.
set -euo pipefail

HERE=$(cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=tools/pengux-lib.sh
. "$HERE/pengux-lib.sh"

APK=${1:?usage: pengux-live-run.sh <apk> <session-dir>}
SESSION=${2:?usage: pengux-live-run.sh <apk> <session-dir>}
shift 2

TARGET=$(pengux_target)
RUN_USER=$(pengux_run_user)
XDG=$(pengux_xdg "$RUN_USER")
WAYLAND_OVERRIDE="${PENGUX_WAYLAND_DISPLAY:-wayland-1}"

# Reap any earlier guest from this user and its per-launch runtime copies
# (~400 MB each) before staging the new session.
pengux_reap "$RUN_USER"

rm -rf "$SESSION"
mkdir -p "$SESSION/bin" "$SESSION/frames"
pengux_chown "$RUN_USER" "$SESSION/bin"
pengux_chown "$RUN_USER" "$SESSION/frames"
chmod 777 "$SESSION" "$SESSION/frames"

cp "$TARGET/pengudroid" "$TARGET/pengudroid-daemon" \
   "$TARGET/libpengudroid_gleshim.so" "$TARGET/libpengudroid_shim.so" \
   "$TARGET/pengux" "$SESSION/bin/"
chmod 755 "$SESSION/bin/"*

# Caller-set knobs override the defaults (traces, fps cap, GL env, ...).
# Collected here so they survive the user switch (sudo/env strips them).
EXTRA_ENV=()
while IFS= read -r kv; do EXTRA_ENV+=("$kv"); done < <(
    env | grep -E '^(PENGUDROID_|PENGUX_|MANGOHUD_|LIBGL_|GALLIUM_|EGL_|WAYLAND_|SDL_)' | sort
)

# Always (re)start a per-user daemon so the session exercises this build, not
# an older daemon still bound to the socket.
pengux_as "$RUN_USER" mkdir -p "$XDG/pengudroid"
rm -f "$XDG/pengudroid/daemon.sock"
pengux_as "$RUN_USER" env "${EXTRA_ENV[@]}" XDG_RUNTIME_DIR="$XDG" \
    "$SESSION/bin/pengudroid-daemon" \
    --socket "$XDG/pengudroid/daemon.sock" --daemonize >/dev/null

: > "$SESSION/agent.cmd"
: > "$SESSION/agent.out"
chmod 666 "$SESSION/agent.cmd" "$SESSION/agent.out"

# Launch as $RUN_USER in the background; stdout/stderr go to launch.log.
pengux_as "$RUN_USER" env "${EXTRA_ENV[@]}" \
    XDG_RUNTIME_DIR="$XDG" \
    WAYLAND_DISPLAY="$WAYLAND_OVERRIDE" \
    LIBGL_ALWAYS_SOFTWARE=1 \
    GALLIUM_DRIVER=llvmpipe \
    PENGUDROID_WEBVIEW_SWITCHES='disable-gpu;enable-unsafe-swiftshader;use-angle=swiftshader' \
    MANGOHUD_CONFIG=no_display=1 \
    PENGUDROID_DUMP_FRAME="$SESSION/frames/frame.ppm" \
    PENGUDROID_DUMP_FRAME_EVERY=1 \
    PENGUDROID_AGENT_CMD="$SESSION/agent.cmd" \
    PENGUDROID_AGENT_OUT="$SESSION/agent.out" \
    PENGUDROID_TRACE_INPUT=1 \
    "$SESSION/bin/pengudroid" launch "$APK" "$@" \
    > "$SESSION/launch.log" 2>&1 &
echo $! > "$SESSION/launcher.pid"
echo "launched pid $(cat "$SESSION/launcher.pid") -> $SESSION/launch.log"
