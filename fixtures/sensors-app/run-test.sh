#!/bin/sh
# End-to-end check of the virtual sensors in pengudroid-shim.
#
# Compiles app.c against the shim as a DT_NEEDED dependency (the same way a
# native NDK/SDL game links it) and exercises the ASensorManager_* flow. The
# values must come from the shared device profile, and must change when the
# profile changes — proving both the API and the live-mutable source of value.
set -eu
cd "$(dirname "$0")"

ROOT=$(cd ../.. && pwd)

if [ -n "${PENGUDROID_SHIM:-}" ] && [ -f "$PENGUDROID_SHIM" ]; then
    TARGET=$(dirname "$PENGUDROID_SHIM")
elif [ -f "$ROOT/bin/libpengudroid_shim.so" ]; then
    TARGET="$ROOT/bin"
elif [ -f "$ROOT/target/debug/libpengudroid_shim.so" ]; then
    TARGET="$ROOT/target/debug"
elif [ -f "$ROOT/target/release/libpengudroid_shim.so" ]; then
    TARGET="$ROOT/target/release"
else
    echo "sensors: libpengudroid_shim.so not found; run: cargo build -p pengudroid-shim" >&2
    exit 1
fi

echo "== build the fixture against $TARGET/libpengudroid_shim.so =="
gcc -O0 -Wall -Wextra -I. app.c -o sensors-app \
    -L"$TARGET" -Wl,--no-as-needed -Wl,-rpath,"$TARGET" \
    -l:libpengudroid_shim.so

profile=$(mktemp /tmp/pengudroid-sensors.XXXXXX.profile)
trap 'rm -f "$profile" sensors-app' EXIT

run_once() {
    printf 'motion = none\naccelerometer = %s\n' "$1" > "$profile"
    out=$(env -u LD_PRELOAD PENGUDROID_DEVICE_PROFILE="$profile" ./sensors-app 2>&1) || {
        printf '%s\n' "$out"
        echo "RESULT: FAILED (app exit $?)"
        exit 1
    }
    printf '%s\n' "$out"
}

echo "== run #1: accelerometer = 5,6,7 =="
out1=$(run_once "5,6,7")
printf '%s\n' "$out1"

for needle in "instance ok" "list=.* sensors" "type=1 name=Pengu Accelerometer" "queue enabled, hasEvents=1" "RESULT OK"; do
    if ! printf '%s\n' "$out1" | grep -Eq "$needle"; then
        echo "RESULT: FAILED (missing: $needle)"
        exit 1
    fi
done

if ! printf '%s\n' "$out1" | grep -q "event type=1 ts=[0-9][0-9]* x=5.0000 y=6.0000 z=7.0000"; then
    echo "RESULT: FAILED (accelerometer reading did not match profile 5,6,7)"
    exit 1
fi

echo "== run #2: accelerometer = 9,10,11 (profile changed, same binary) =="
out2=$(run_once "9,10,11")
printf '%s\n' "$out2" | head -3

if ! printf '%s\n' "$out2" | grep -q "event type=1 ts=[0-9][0-9]* x=9.0000 y=10.0000 z=11.0000"; then
    echo "RESULT: FAILED (accelerometer did not follow the new profile)"
    exit 1
fi

echo "RESULT: OK (sensors enumerate, enable, deliver events, follow the live profile)"
