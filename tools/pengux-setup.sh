#!/usr/bin/env bash
# pengux-setup.sh — one-shot installer for the Enhanced PenguDroid fast-test kit.
#
# Usage:  ./pengux-setup.sh [--user USER] [--no-appuser]
#
# What it does:
#   * finds this package's binaries (bin/ here, or a checkout's target/release),
#   * provisions the Android 17 x86_64 runtime (downloads ~1.0 GB the first time;
#     ~2.5 GiB unpacked; cached at $XDG_CACHE_HOME/pengudroid or ~/.cache/pengudroid),
#   * applies the WebView writable-DEX fix (a GSI extraction bug), and
#   * verifies: `pengux --version`, `pengux device show`, and triage on a sample
#     APK if one is present.
#
# ART refuses to run as root, so this script auto-creates a non-root `pengu`
# user when it detects it is running as root (override with --no-appuser or
# --user NAME). All later kit scripts then use that same user automatically.
set -euo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$HERE/.." && pwd)
# shellcheck source=tools/pengux-lib.sh
. "$HERE/pengux-lib.sh"

TARGET=$(pengux_target)

ADJUST_RUNTIME_USER=1
MAYBE_USER="pengu"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --user) PENGUX_RUN_AS="$2"; ADJUST_RUNTIME_USER=0; shift 2 ;;
        --no-appuser) ADJUST_RUNTIME_USER=0; shift ;;
        -h|--help)
            sed -n '1,22p' "${BASH_SOURCE[0]}"
            exit 0 ;;
        *) echo "pengux-setup: unknown option $1"; exit 2 ;;
    esac
done

die() { echo "pengux-setup: error: $*" >&2; exit 1; }

for b in pengux pengudroid pengudroid-daemon libpengudroid_shim.so libpengudroid_gleshim.so; do
    [ -e "$TARGET/$b" ] || die "missing $TARGET/$b (set PENGUDROID_TARGET_DIR or build with cargo build --release -p pengux -p pengudroid-daemon -p pengudroid-cli)"
done

if [ "$(id -u)" = "0" ] && [ "$ADJUST_RUNTIME_USER" = "1" ]; then
    if ! id -u "$MAYBE_USER" >/dev/null 2>&1; then
        echo "pengux-setup: creating non-root user '$MAYBE_USER' (ART refuses to run as root)"
        useradd -m -s /bin/bash "$MAYBE_USER" >/dev/null 2>&1 || die "cannot create user $MAYBE_USER"
    fi
    PENGUX_RUN_AS="$MAYBE_USER"
    echo "pengux-setup: running as user '$PENGUX_RUN_AS'"
fi

RUNTIME_USER=$(pengux_run_user)
echo "pengux-setup: binaries: $TARGET"
echo "pengux-setup: runtime user: $RUNTIME_USER"

# 1. Provision the Android runtime (uses the pinned GSI image, cached).
echo "pengux-setup: provisioning the Android 17 x86_64 runtime (first run downloads ~1.0 GB, unpacks ~2.5 GiB)..."
pengux_as "$RUNTIME_USER" "$TARGET/pengudroid" runtime --download

# 2. WebView fix: GSI extraction leaves webview.apk writable -> ART rejects it.
RTVAR=$(pengux_as "$RUNTIME_USER" sh -c 'printf "%s" "${XDG_CACHE_HOME:-$HOME/.cache}/pengudroid/runtime/android17-x86_64"')
WEBVIEW="$RTVAR/system/product/app/webview/webview.apk"
if [ -e "$WEBVIEW" ]; then
    chmod 444 "$WEBVIEW" 2>/dev/null || true
    echo "pengux-setup: webview fix applied (chmod 444 $WEBVIEW)"
else
    echo "pengux-setup: note: no webview.apk found at $WEBVIEW (not a WebView GSI?)"
fi

# 3. Verify.
echo "--- verification ---"
pengux_as "$RUNTIME_USER" "$TARGET/pengux" --version
pengux_as "$RUNTIME_USER" "$TARGET/pengux" device show >/dev/null && echo "device profile read OK"
[ -e "$ROOT/sample.apk" ] && { pengux_as "$RUNTIME_USER" "$TARGET/pengux" triage "$ROOT/sample.apk" && echo "triage OK"; } || true

echo
echo "pengux-setup: ready. Quick start:"
echo "  1. put an APK somewhere readable by $RUNTIME_USER"
echo "  2. $TARGET/pengux triage /path/to/app.apk            # static checks, ~0.1 s"
echo "  3. scripts/pengux-live-run.sh /path/to/app.apk /tmp/px-run"
echo "  4. scripts/pd-fastreport.sh /path/to/app.apk /tmp/px-run   # full test in one shot"
echo
echo "Set PENGUX_RUN_AS=<user> to force a runtime user (harness scripts inherit it)."
