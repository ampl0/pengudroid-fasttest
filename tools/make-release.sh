#!/usr/bin/env bash
# make-release.sh — build the shareable, easy-to-install PenguDroid FastTest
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
VERSION="${PENGUDROID_RELEASE_VERSION:-0.5.2}"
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
    # All 5 artifacts — the two shared libraries are separate cdylib crates and
    # are NOT pulled in by the binaries' dependency graph, so they must be named
    # explicitly or a stale pre-fix shim ships in the package (reproduced).
    cargo build --release -p pengux -p pengudroid-daemon -p pengudroid-cli \
                           -p pengudroid-shim -p pengudroid-gleshim
fi

SRC="$ROOT/target/release"
for b in pengux pengudroid pengudroid-daemon libpengudroid_shim.so libpengudroid_gleshim.so; do
    [ -e "$SRC/$b" ] || { echo "make-release: missing $SRC/$b (build first or pass --build)" >&2; exit 1; }
done

PKG="pengudroid-fasttest-$VERSION"
STAGE=$(mktemp -d)/$PKG
mkdir -p "$STAGE"/{bin,scripts,docs/evidence/tinyhero,docs/evidence/game,docs/web-shots,fixtures/sensors-app,share/pengudroid/setup/tools/art}

cp "$SRC"/pengux "$SRC/pengudroid" "$SRC/pengudroid-daemon" \
   "$SRC/libpengudroid_shim.so" "$SRC/libpengudroid_gleshim.so" "$STAGE/bin/"

for s in pengux-lib.sh pengux-live-run.sh pengux-bench.py pengux-mcp-smoke.py \
         tinyhero-guest-probe.py pengux-setup.sh pd-fastreport.sh; do
    cp "$ROOT/tools/$s" "$STAGE/scripts/"
done
cp "$ROOT/tools/make-release.sh" "$STAGE/scripts/" 2>/dev/null || true

# Runtime provisioning tools: Runtime::find_tool() looks beside bin/ for
# ../share/pengudroid/setup/tools/..., so the tarball can provision a runtime
# without a git checkout (prepare-android17.py needs its sibling tools/art).
SETUP="$STAGE/share/pengudroid/setup/tools"
cp "$ROOT/tools/prepare-android17.py" "$ROOT/tools/runtime-modules.py" "$SETUP/"
cp "$ROOT/tools/art/unpack-apex.py" "$ROOT/tools/art/sysroot-relink.py" "$SETUP/art/"

cp "$ROOT"/LICENSE "$STAGE/LICENSE"
for d in PROJECT-JOURNEY IDEA-AND-PROCESS AI-REPRODUCE-GUIDE TINYHERO-END-TO-END \
         VS-FAST-TEST-KIT LANDSCAPE-AGENT-TOOLING LIMITATIONS TESTING \
         RELEASE-0.5.2 RELEASE-0.5.1 RELEASE-0.5.0; do
    cp "$ROOT/docs/$d.md" "$STAGE/docs/"
done
cp "$ROOT"/docs/evidence/tinyhero/* "$STAGE/docs/evidence/tinyhero/"
mkdir -p "$STAGE/docs/evidence/kit-0.5.0" "$STAGE/docs/evidence/tts-audio"
cp "$ROOT"/docs/evidence/kit-0.5.0/* "$STAGE/docs/evidence/kit-0.5.0/" 2>/dev/null || true
cp "$ROOT"/docs/evidence/tts-audio/* "$STAGE/docs/evidence/tts-audio/" 2>/dev/null || true
for g in mindustry-menu-full.png mindustry-menu.mp4 mindustry-menu-thumb.png mindustry-mods.png; do
    [ -f "$ROOT/docs/evidence/game/$g" ] && cp "$ROOT/docs/evidence/game/$g" "$STAGE/docs/evidence/game/"
done
cp "$ROOT"/docs/evidence/evidence-bundle.zip "$STAGE/docs/evidence/" 2>/dev/null || true
cp "$ROOT"/docs/web-shots/* "$STAGE/docs/web-shots/" 2>/dev/null || true

# The virtual-sensor fixture is a self-contained proof (needs only gcc + the shim).
cp "$ROOT"/fixtures/sensors-app/app.c "$ROOT"/fixtures/sensors-app/run-test.sh "$STAGE/fixtures/sensors-app/"

# Agent skill — a SKILL.md any coding agent (OpenCode/Claude/Agent SDK) auto-discovers
# in the repo's .opencode/skills; also shipped flat as docs/agent-skill.md for copying.
mkdir -p "$STAGE/.opencode/skills/pengux"
cp "$ROOT"/.opencode/skills/pengux/SKILL.md "$STAGE/.opencode/skills/pengux/SKILL.md"
cp "$ROOT"/docs/agent-skill.md "$STAGE/docs/"

chmod 755 "$STAGE"/bin/* "$STAGE"/scripts/*.sh

# Quoted heredoc: backticks and $ stay literal; __VERSION__ is substituted by
# the sed below (self-contained, escaping-free).
cat > "$STAGE/README.md" <<'MDEOF'
# PenguDroid FastTest — __VERSION__

**Android APKs, headless, for AI agents and automation — no KVM, no GPU, no
device.** This package is self-contained: the prebuilt engine + shared layers,
the `pengux` agent kit (CLI + MCP server), an installer that provisions the
pinned Android 17 x86_64 runtime once (cached), test fixtures and docs.

## Contents
- `bin/`  prebuilt x86_64 binaries (pengudroid, pengudroid-daemon, pengux + GL/shim layers)
- `scripts/` installer, one-shot test ladder, benchmark, MCP smoke, API probe
- `fixtures/sensors-app/` self-contained proof of the 11 virtual sensors (needs only gcc)
- `share/pengudroid/setup/tools/` runtime provisioning scripts (`pengux-setup.sh` uses these; no checkout needed)
- `docs/` full story + `docs/web-shots/` + `docs/evidence/` (screenshots, game video, logs)
- `LICENSE` Apache-2.0

## Install (one command, downloads the runtime once)

```bash
tar xf pengudroid-fasttest-__VERSION__.tar.xz
cd pengudroid-fasttest-__VERSION__
./scripts/pengux-setup.sh     # non-root user + ~1.0 GB download / ~2.5 GiB unpacked runtime + WebView fix, auto
```

Footprint (measured for 0.5.2): kit tarball **4.5 MB** download / **10 MB**
unpacked; runtime archive **~975 MiB (1.02 GB)** download / **~2.52 GiB**
unpacked (~3.47 GiB cache with archive kept); provisioning checks for **12 GiB
free** (budget ~5 GiB steady state). RAM: ART default `-Xmx512m`, measured
eSpeak NG single-guest peak ~271 MiB plus launcher/daemon ≈ ~320 MiB RSS;
**2 GiB RAM minimum** recommended, **4 GiB comfortable**. See
`docs/TESTING.md` for the test matrix, live probes and evidence.

## Test any APK in one shot

```bash
./scripts/pd-fastreport.sh /path/to/app.apk /tmp/px-run
```
(triage ~133 ms -> boot -> agent ~8.3 s to first frame -> screenshot+OCR -> MCP
9/9 -> virtual-sensor fixture — the whole ladder ~27-32 s)

## Or drive it yourself (agent-friendly)

```bash
./scripts/pengux-live-run.sh /path/to/app.apk /tmp/px-run
export PENGUDROID_AGENT_CMD=/tmp/px-run/agent.cmd PENGUDROID_AGENT_OUT=/tmp/px-run/agent.out
bin/pengux cmd ping                     # agent round-trip, median ~15 ms
bin/pengux cmd click_text "Start server"  # tap by label, coordinates resolved
bin/pengux cmd probe                    # live view tree as data
bin/pengux shot --frame-dir /tmp/px-run/frames --out screen.png
python3 scripts/pengux-mcp-smoke.py /tmp/px-run app.apk   # MCP stdio e2e (13 tools)
```

## Agent skill (for AI agents / Claude / OpenCode)
This package also ships a ready-made skill: `.opencode/skills/pengux/SKILL.md`
(auto-discovered by OpenCode in any agent working here) plus a flat copy at
`docs/agent-skill.md`. Copy either into `.claude/skills/`, `.agents/skills/`
or `~/.config/opencode/skills/` and call it as `@pengux`; it teaches an agent
install, the one-shot ladder, `pengux` driving, the 13 MCP tools and the live
virtual phone/sensors in one load.

## Virtual phone + sensors (all live-mutable, no restart)

```bash
bin/pengux device set --call ringing --radio on --sim on --network lte
bin/pengux device set --accel 1,2,3 --motion shake --mag 50,-10,20
```
Native NDK/SDL apps see 11 real virtual sensors (accel, gyro, mag, gravity,
linear acceleration, rotation vector, light, proximity, pressure, humidity,
temperature), animated at rest, readings sourced live from the profile file.

## Measured on this kit (headless: 2 vCPU, no KVM/GPU)
- Static triage 133-136 ms · cold boot to agent-controlled frame ~8.3 s
- Agent ping median ~15 ms · tap ack ~94 ms · view-tree probe ~12 ms
- MCP 9/9, 13 tools · guest-server API 11/11 ×3
- Native game TuxRider ~47 FPS headless; Mindustry menu rendered -> video
  (`docs/evidence/game/mindustry-menu.mp4`)
- Tests: 444 automated tests (262 CLI/agent/daemon/proto + 182 shim); F-Droid
  eSpeak NG 1.52.0 verified (133 voices, `speak`, paced playback)

Limits, plainly: WebView *chat* surfaces stall headless (software-GL
Chromium init; the agent loop and app APIs keep working); Java-framework
SensorManager isn't wired; no real mic/camera/GPU, and AudioRecord,
MediaExtractor, software encoding and NNAPI are unverified or unsupported.
AudioTrack has a paced silent fallback sink when pw-cat/aplay is absent (no
audible sound); TTS covers the hosted package's engine, not system Settings or
other apps' engines. Popup frame dumps show the popup layer on black, not a
composite. Details: `docs/LIMITATIONS.md` and `docs/RELEASE-0.5.2.md`.
MDEOF
sed -i "s/__VERSION__/$VERSION/g" "$STAGE/README.md"

mkdir -p "$OUT"
ARCHIVE="$OUT/$PKG.tar.xz"
tar -C "$(dirname "$STAGE")" -cJf "$ARCHIVE" "$PKG"
(cd "$OUT" && sha256sum "$PKG.tar.xz" > "$PKG.tar.xz.sha256")
rm -rf "$(dirname "$STAGE")"
cat "$OUT/$PKG.tar.xz.sha256"
ls -la "$ARCHIVE"
echo "make-release: wrote $ARCHIVE"
