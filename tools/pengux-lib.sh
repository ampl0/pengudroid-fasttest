# pengux-lib.sh — shared helpers for the PenguDroid fast-test kit.
# Source this file (`. ./pengux-lib.sh`); it is not runnable on its own.

# ---- binary layout -----------------------------------------------------------
# Packages ship binaries in bin/ beside scripts/; a checkout has them in
# target/release. Either can be forced with PENGUDROID_TARGET_DIR.
pengux_target() {
    local root
    root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
    if [ -d "$root/bin" ]; then
        printf '%s\n' "${PENGUDROID_TARGET_DIR:-$root/bin}"
    else
        printf '%s\n' "${PENGUDROID_TARGET_DIR:-$root/target/release}"
    fi
}

# ---- user for ART ------------------------------------------------------------
# ART refuses to run as root, so pick a non-root user, in order:
#   1. $PENGUX_RUN_AS, if set
#   2. the installer-created 'pengu' user, when we are root and it exists
#   3. the current user (GitHub runners and desktop installs are non-root)
pengux_run_user() {
    if [ -n "${PENGUX_RUN_AS:-}" ]; then
        printf '%s\n' "$PENGUX_RUN_AS"
    elif [ "$(id -u)" = "0" ] && id -u pengu >/dev/null 2>&1; then
        printf '%s\n' "pengu"
    else
        id -un
    fi
}

# Home directory of a user (default: the effective runtime user).
pengux_home() {
    local u="${1:-$(pengux_run_user)}"
    local h
    h=$(getent passwd "$u" 2>/dev/null | cut -d: -f6)
    if [ -n "$h" ]; then
        printf '%s\n' "$h"
    else
        eval "printf '%s\n' ~$u"
    fi
}

# XDG_RUNTIME_DIR for a user (default: /tmp/xdg-$u).
pengux_xdg() {
    local u="${1:-$(pengux_run_user)}"
    printf '%s\n' "${PENGUX_XDG_RUNTIME_DIR:-/tmp/xdg-$u}"
}

# Are we root acting on behalf of a different user (so we need sudo)?
pengux_asroot_for() {
    [ "$(id -u)" = "0" ] && [ "$1" != root ] && [ "$(id -un)" != "$1" ]
}

# pengux_as USER ARGS... — run ARGS as USER (via sudo only when we are a
# different, non-root target; otherwise run directly in the same env).
pengux_as() {
    local user="$1"
    shift
    if pengux_asroot_for "$user"; then
        sudo -u "$user" env HOME="$(pengux_home "$user")" "$@"
    else
        env HOME="$(pengux_home "$user")" "$@"
    fi
}

# Reap stale guest processes and their /tmp per-launch runtime copies.
pengux_reap() {
    local user="${1:-$(pengux_run_user)}"
    pkill -u "$user" -f '[p]engudroid (launch|art-test|__art)' >/dev/null 2>&1 || true
    pkill -u "$user" -f '[p]engudroid-daemon( |$)' >/dev/null 2>&1 || true
    sleep 0.5
    find /tmp -maxdepth 1 -user "$user" -name 'pengudroid-art-*' -exec rm -rf {} + 2>/dev/null || true
}

# chown a path to the runtime user when we are root on their behalf (no-op
# otherwise, since the current user already owns it).
pengux_chown() {
    local user="${1:?user}" path="${2:?path}"
    if pengux_asroot_for "$user"; then
        chown -R "$user:$user" "$path"
    fi
}
