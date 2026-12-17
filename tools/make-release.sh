#!/usr/bin/env bash
# make-release.sh — build the shareable, easy-to-install PenguDroid fast-test
# package the way a GitHub release would (also run by .github/workflows).
#
# Usage:  tools/make-release.sh [--build] [--out DIR]
#   --build  cargo build --release the 5 artifacts first
#   (default) packs the existing target/release artifacts
#
# Output:  DIR/pengudroid-fasttest-<version>.tar.xz  + .sha256
set -euo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$HERE/.." && pwd)
VERSION="${PENGUDROID_RELEASE_VERSION:-0.3.0-fasttest}"
OUT="${PENGUDROID_RELEASE_OUT:-$ROOT/dist}"
BUILD=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --build) BUILD=1 ;;
        --out)
            OUT="${2:?make-release: --out needs a directory}"
            shift ;;
        -h|--help)
            sed -n '1,12p' "${BASH_SOURCE[0]}"
            exit 0 ;;
        *) echo "make-release: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done

if [ "$BUILD" = "1" ]; then
    . "$HOME/.cargo/env" 2>/dev/null || true
    cargo build --release -p pengux -p pengudroid-daemon -p pengudroid-cli
fi

SRC="$ROOT/target/release"
for b in pengux pengudroid pengudroid-daemon libpengudroid_shim.so libpengudroid_gleshim.so; do
    [ -e "$SRC/$b" ] || { echo "make-release: missing $SRC/$b (build first or pass --build)" >&2; exit 1; }
done

PKG="pengudroid-fasttest-$VERSION"
STAGE=$(mktemp -d)/$PKG
mkdir -p "$STAGE"/{bin,scripts,docs/evidence/tinyhero}

cp "$SRC"/pengux "$SRC/pengudroid" "$SRC/pengudroid-daemon" \
   "$SRC/libpengudroid_shim.so" "$SRC/libpengudroid_gleshim.so" "$STAGE/bin/"

for s in pengux-lib.sh pengux-live-run.sh pengux-bench.py pengux-mcp-smoke.py \
         tinyhero-guest-probe.py pengux-setup.sh pd-fastreport.sh; do
    cp "$ROOT/tools/$s" "$STAGE/scripts/"
done
cp "$ROOT/tools/make-release.sh" "$STAGE/scripts/" 2>/dev/null || true

cp "$ROOT"/LICENSE "$STAGE/LICENSE"
for d in PROJECT-JOURNEY IDEA-AND-PROCESS AI-REPRODUCE-GUIDE TINYHERO-END-TO-END \
         VS-FAST-TEST-KIT LANDSCAPE-AGENT-TOOLING; do
    cp "$ROOT/docs/$d.md" "$STAGE/docs/"
done
cp "$ROOT"/docs/evidence/tinyhero/* "$STAGE/docs/evidence/tinyhero/"

chmod 755 "$STAGE"/bin/* "$STAGE"/scripts/*.sh

cat > "$STAGE/README.md" <<EOF
# PenguDroid FastTest — $VERSION

Prebuilt, easy-to-install Enhanced PenguDroid: fast (no KVM/GPU/device) Android
APK execution plus an **agent-native fast-test kit** (static triage, live
tap/key/text control, view-tree probing, screenshots, MCP for AI agents, and a
virtual phone you can mutate while the app runs).

## Contents
- \`bin/\`  prebuilt x86_64 binaries (pengudroid, pengudroid-daemon, pengux + shims)
- \`scripts/\` harness, benchmark, MCP smoke test, API probe, installer, full-test report
- \`docs/\` the full story, design, reproduction guide, end-to-end TinyHero evidence

## Install (one command, downloads the runtime once)

\`\`\`bash
tar xf pengudroid-fasttest-$VERSION.tar.xz
cd pengudroid-fasttest-$VERSION
./scripts/pengux-setup.sh          # non-root user + ~2.3 GB runtime + WebView fix, auto
\`\`\`

## Test any APK in one shot

\`\`\`bash
./scripts/pd-fastreport.sh /path/to/app.apk /tmp/px-run
\`\`\`
(triage -> boot -> agent -> screenshot+OCR -> MCP e2e, ~8 s to first frame)

## Or drive it yourself (agent-friendly)

\`\`\`bash
./scripts/pengux-live-run.sh /path/to/app.apk /tmp/px-run
export PENGUDROID_AGENT_CMD=/tmp/px-run/agent.cmd PENGUDROID_AGENT_OUT=/tmp/px-run/agent.out
bin/pengux cmd ping                     # agent round-trip
bin/pengux cmd click_text "Start server" # tap by label, coordinates resolved
bin/pengux cmd probe                    # live view tree (UI as data)
bin/pengux shot --frame-dir /tmp/px-run/frames --out screen.png
python3 scripts/pengux-mcp-smoke.py /tmp/px-run app.apk   # MCP stdio e2e
\`\`\`

Requirements: Linux x86_64, ~5 GB free, no KVM/GPU/device needed. First run
downloads the pinned Android 17 x86_64 runtime (~2.3 GB) and caches it.
Measured on this kit: static triage ~133 ms, cold boot to live agent-controlled
frame ~8.3 s, agent ping ~15 ms, guest-server API 11/11.

Limits, plainly: WebView *chat* rendering stalls headless (software-GL Chromium
init; see \`docs/PROJECT-JOURNEY.md\`), no GPU/mic/camera verification, sensors
are truthfully stubbed, and frame dumps capture only the main GL surface.
EOF

mkdir -p "$OUT"
ARCHIVE="$OUT/$PKG.tar.xz"
tar -C "$(dirname "$STAGE")" -cJf "$ARCHIVE" "$PKG"
(cd "$OUT" && sha256sum "$PKG.tar.xz" > "$PKG.tar.xz.sha256")
rm -rf "$(dirname "$STAGE")"
cat "$OUT/$PKG.tar.xz.sha256"
ls -la "$ARCHIVE"
echo "make-release: wrote $ARCHIVE"
