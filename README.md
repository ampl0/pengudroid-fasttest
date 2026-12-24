<div align="center">

<img src="docs/web-shots/banner.png" alt="PenguDroid FastTest" width="860">

# PenguDroid FastTest

**Android APKs, headless, for AI agents and automation — no KVM, no GPU, no device.**

[Releases](https://github.com/ampl0/pengudroid-fasttest/releases) ·
[Install](#install-in-one-command) ·
[Measured numbers](#measured-numbers) ·
[Docs](docs/) ·
[Evidence](docs/evidence/evidence-bundle.zip)

</div>

PenguDroid FastTest is the **agent-native testing layer** on top of
PenguDroid's Android-execution engine. It turns a plain Linux box into a
headless Android that an AI agent (or a script, or you) can drive with
millisecond round-trips: static APK triage, live boot, taps by label,
view-tree probing, real screenshots, an MCP server, a mutable virtual phone,
and native NDK/SDL games — all without a KVM hypervisor, a GPU, a display, or a
physical device.

The prebuilt package ships the full engine plus an installer that provisions
the pinned Android 17 x86_64 runtime once (~1.0 GB download; ~2.5 GiB unpacked)
and caches it. It runs as any unprivileged user.

---

## Install (one command)

```sh
tar xf pengudroid-fasttest-0.5.2.tar.xz && cd pengudroid-fasttest-0.5.2
./scripts/pengux-setup.sh                 # provision runtime (cached) + WebView fix, automatic
./scripts/pd-fastreport.sh /path/to/app.apk   # full test ladder in one shot
```

**Requirements:** 64-bit Linux, no KVM/GPU/device/display. Target platform:
Android 17 / API 37, x86_64. Footprint: kit download **4.5 MB** (10 MB
unpacked), runtime download **~1.0 GB** (~2.5 GiB on disk, ~3.5 GiB with the
cached archive), ~5 GiB steady-state free disk (provisioning checks for
**12 GiB free**), and **2 GiB RAM minimum** recommended (measured single-guest
peak ~0.32 GiB; 4 GiB comfortable). See
[`docs/TESTING.md`](docs/TESTING.md#footprint-and-memory) and
[`docs/TESTING.md`](docs/TESTING.md) for the documented test matrix and
evidence.

What `pd-fastreport.sh` gives you in ~30 s:

```text
1. static triage          # class/dex/native/perms/hints — ~133 ms
2. live boot              # real app process, agent up, first frame ~8.3 s
3. agent round-trips      # ping (median ~15 ms), live view-tree probe
4. screenshot + OCR       # newest guest frame -> PNG (-> tesseract if present)
5. MCP stdio end-to-end   # 13 tools, 9/9 checks
6. virtual sensors        # native NDK fixture: enumerate + live values
```

---

## Screens

Real frames captured **headless** on this kit (TinyHero: a Pocket LAN server
app; Mindustry: a native game). Web-optimized, click for the full originals.

| Agent-controlled app             | Native game                     |
| -------------------------------- | ------------------------------- |
| ![TinyHero running](./docs/web-shots/tinyhero-running.png) | ![Mindustry menu](./docs/web-shots/mindustry-menu.png) |
| `tap`/`click_text` driven, server **Running :4444** — *home* · [*settings*](./docs/web-shots/tinyhero-settings.png) | Real GL render, live UI — *mods screen* · [*video*](./docs/evidence/game/mindustry-menu.mp4) |

The left screen is **not a mock-up**: it is the app's real UI running out of
an APK, with the agent channel attached. The right screen is Mindustry's
actual render loop captured from the guest framebuffer — animated, saved to
`docs/evidence/game/mindustry-menu.mp4`.

---

## What makes this one different

**1. It was built for agents, not for humans clicking a UI.** The `pengux`
CLI and its MCP server expose the app as data: triage a package in ~0.1 s,
boot it, then `tap`, `swipe`, type text, `click_text` by label, dump the live
view tree, grab a `720×1280` PNG. No coordinates, no screenshots-by-OCRing,
no emulator plumbing.

**2. The control plane never dies with the app.** When TinyHero's render
thread hung inside WebView/software-GL init, the agent loop kept answering
`ping` at median **11.7 ms** and the app's own HTTP API kept serving on
`:4444`. The agent channel is an independent process — it survives a wedged
render thread.

**3. The whole device is fake and mutable — live.** SIM, radio, call state,
IMEI/MEID, network type and **11 virtual sensors** are read from a plain
profile file on every transaction. Change it while a game or app runs:

```sh
bin/pengux device set --call ringing --radio on --sim on --network lte
bin/pengux device set --accel 1,2,3 --motion shake --light 120
```

**4. Real native NDK/SDL games run headless.** Three compatibility fixes in
the shim/GL layers make this reproducible:
- **EGL context fallback** — a second `GLSurfaceView` created with an
  empty/telemetry-only attrib list is retried with canonical GLES2→GLES1
  attrs instead of dying on `EGL_BAD_ALLOC`;
- **Bionic stdio translation** — the shim exports `fprintf@@LIBC` and maps any
  Bionic `__sF` instance to glibc's streams, killing the `glibc detected an
  invalid stdio handle` abort that used to terminate native SDL apps;
- **Virtual sensors** — the `ASensorManager_*` NDK API is fully implemented
  (11 sensors, per-type metadata, event queues, caller-stride events), values
  sourced live from the device profile.

**5. Unicode input and real window geometry.** `text` commits through the
focused editor's `InputConnection` on the main thread, using JNI UTF-16
`NewString` — live-verified with Persian, Persian digits, punctuation and mixed
ASCII, so guest IMEs cannot remap letters; ASCII-only fallback still goes
through physical keys. Surface insets from window elevation are cleared before
traversal, so elevated windows size their buffer to the real 720×1280 surface
instead of 848×1408 — verified with Smooth's AlertDialog and Spinner popup
(no 64 px shift or clip).

**6. It is a real Linux process model, not a container or VM.** No booted
Android, no root, no Android kernel. Apps are ordinary processes sharing the
host filesystem, network and (optionally) Wayland/PipeWire.

---

## Measured numbers

Measured on a **headless container: 2 vCPU, no KVM, no GPU, llvmpipe software
GL, Android 17 / API 37 x86_64**. Wall-clock from the kit's own tools
(`pengux-bench.py`, `pd-fastreport.sh`, `tinyhero-guest-probe.py`).

| What | Value |
| ---- | ---- |
| Static APK triage (class/dex/native/perms/hints) | **133–136 ms** median of 5 (cold first ~380 ms) |
| Cold boot → ActivityThread attached | **~3.1 s** |
| Cold boot → first activity resumed | **~7.7 s** |
| Cold boot → agent channel listening | **~7.9 s** |
| Cold boot → **first renderable, agent-controlled frame** | **~8.3 s** |
| `pengux cmd ping` median round-trip | **~15 ms** (min 11.8 / max 23.2) |
| `tap` (down+up injected) median ack | **~94 ms** |
| View-tree `probe` round-trip | **~12 ms** |
| Agent ping during a wedged render thread | median **~11.7 ms** (control plane independent) |
| MCP screenshot (PPM→PNG in-binary + image block) | ~instant, 720×1280 |
| MCP `apk_triage` | **136–246 ms** |
| MCP stdio end-to-end checks | **9/9**, serverInfo `pengux 0.5.2`, 13 tools |
| Guest HTTP/SSE API probe (server + uploads + chat + security) | **11/11 ×3** |
| `click_text` by label (coordinate-free) | "Start server" → LISTEN :4444; "Settings" → resumed |
| Full `pd-fastreport.sh` ladder (TinyHero) | **~27–32 s** total |
| Native game TuxRider (NDK/SDL, software renderer) | **~47 FPS** sustained, 28 k frames |
| Mindustry (native, 720p software GL) | real menu rendered + captured to video |

> Comparison, documented in `docs/VS-FAST-TEST-KIT.md`: the upstream
> fast-test-kit's *pd-fast.sh* measured "sway up → launch → first frame →
> OCR" at ~32 s (cold → first screenshot ~84 s including downloads/extract).
> This kit measures **8.3 s** to a renderable, agent-controlled frame on an
> identical-class headless host. Different definitions, single measurement —
> reproduced, not claimed.

---

## Drive it like you mean it

```sh
export PENGUDROID_AGENT_CMD=/tmp/px-run/agent.cmd
export PENGUDROID_AGENT_OUT=/tmp/px-run/agent.out

bin/pengux cmd ping                     # agent round-trip, ack-guaranteed
bin/pengux cmd click_text "Start server"  # tap by label — no coordinates
bin/pengux cmd probe                    # live view tree as data
bin/pengux cmd tap 360 670              # raw tap when you need one
bin/pengux shot --frame-dir /tmp/px-run/frames --out screen.png
python3 scripts/pengux-mcp-smoke.py /tmp/px-run app.apk   # MCP stdio e2e
```

For agents: `pengux mcp` is a **stdio MCP server** (13 tools): `apk_triage`,
`screenshot`, `tap`/`swipe`/`text`, `ui_dump`, `wait`, `device_set` /
`device_state`, plus the live app command channel. `text` accepts Unicode
(committed through the focused field's `InputConnection`). Inject it into any MCP
client and your agent can triage, boot, inspect and click a real Android app
headlessly.

### Teach your coding agent about it (a Markdown skill)

Cloning the repo gives your agent a ready-made skill at
[`.opencode/skills/pengux/SKILL.md`](.opencode/skills/pengux/SKILL.md)
(also shipped as a flat, copy-pasteable file:
[`docs/agent-skill.md`](docs/agent-skill.md)). OpenCode discovers it
automatically; any agent sees it advertised and can load it on demand to learn
install, one-shot ladder, `pengux` driving, the 13 MCP tools and the live
virtual phone/sensors:

```text
.opencode/skills/pengux/SKILL.md   ← auto-discovered by OpenCode in the repo
```

To use it in another tool/project, copy `docs/agent-skill.md` (or the
`pengux/` folder) into one of these skill roots — no other setup:

```text
.opencode/skills/     (OpenCode)      ~/.config/opencode/skills/   (global)
.claude/skills/       (Claude Code)   ~/.claude/skills/            (global)
.agents/skills/       (Agent SDK)     ~/.agents/skills/            (global)
```

Then just mention `@pengux` (or ask your agent to load the skill) — the whole
install/drive/MCP workflow becomes ground truth instead of guessing.

---

## Releases

| Tag | Highlights | Assets |
| --- | --- | --- |
| `v0.5.2` (current) | Bionic `_ctype_` pointer ABI fix (F-Droid eSpeak NG synthesis crash); validated eSpeak NG F-Droid engine across system-manager and direct-bind TTS paths | `pengudroid-fasttest-0.5.2.tar.xz` + `.sha256`, `evidence-bundle.zip` |
| `v0.5.1` | Paced silent null audio sink fallback when `pw-cat`/`aplay` are absent; TTS service manifest actions, `TTS_SERVICE` queries, default-engine setting, package-targeted binds and framework `TextToSpeech` system-manager sessions | `pengudroid-fasttest-0.5.1.tar.xz` + `.sha256`, `evidence-bundle.zip` |
| `v0.5.0` | Unicode `text` via main-thread `InputConnection`, surface-insets fix for dialogs/popups/SurfaceView, cross-checked MCP smoke, self-contained packaging tools | `pengudroid-fasttest-0.5.0.tar.xz` + `.sha256`, `evidence-bundle.zip` |
| `v0.4.0` | Virtual sensors (11, live-mutable), sensor C-fixture, CI hardening | `pengudroid-fasttest-0.4.0.tar.xz` + `.sha256`, `evidence-bundle.zip` |
| `v0.3.0-fasttest` | First agent-native kit: `pengux`, MCP 13 tools, click_text fix, EGL fallback + Bionic stdio fixes, native games | `pengudroid-fasttest-0.3.0-fasttest.tar.xz` + `.sha256`, `evidence-bundle.zip` |

Every release is built by CI from the tag (`build-and-package` workflow) and
also published here with locally-validated binaries.

---

## Verified on this kit

- **TinyHero end-to-end** (`docs/TINYHERO-END-TO-END.md`) — triage →
  boot → agent → screenshot+OCR → MCP → guest-API probe (11/11) →
  telephony/sensor live-mutation.
- **Native games** (`docs/PROJECT-JOURNEY.md` §Native-game build/verification)
  — TuxRider ~47 FPS; Mindustry menu → video.
- **Virtual sensors** (`docs/PROJECT-JOURNEY.md` §9) — `fixtures/sensors-app`
  is a real C NDK program linked against the shim exactly like an SDL game:
  enumerate 11 sensors, enable a queue, receive events, follow profile changes
  between runs (`5,6,7` → `9,10,11`). Log:
  `docs/evidence/sensors/sensors-app.log`.
- **Agent & MCP** (`docs/VS-FAST-TEST-KIT.md`, `docs/LANDSCAPE-AGENT-TOOLING.md`).

Run the batteries yourself from a checkout:

```sh
cargo build --release -p pengux -p pengudroid-daemon -p pengudroid-cli \
                        -p pengudroid-shim -p pengudroid-gleshim
cargo test --release -p pengudroid-shim --lib        # 179 + 4 sensor tests
cargo test --release -p pengudroid-cli               # 159 incl. e2e
sh fixtures/sensors-app/run-test.sh                  # real C NDK sensor flow
```

(A C compiler and, for some gleshim tests, a real DRM/KMS export are skipped
in headless CI; everything else runs green.)

---

## Honest limits

- **WebView (Chromium)** still cannot initialize its software-GL renderer
  headless; WebView-based screens stay blank and may stall the app's own render
  thread. The agent loop and the app's own APIs keep working. Java-framework
  `WebView` is not a supported surface in this kit.
- **Java-framework `SensorManager`** (used by Java apps) is not wired; the
  native NDK `ASensorManager_*` path (what SDL/NDK games use) is fully
  implemented.
- **No real audio input/playback hardware, microphone, camera, NNAPI accelerator
  or GPU.** `AudioTrack`/`AudioRecord`, `MediaExtractor` and Codec2 software
  encoding are not backed by a real media stack (see `docs/LIMITATIONS.md`).
- **Frame capture** shows the main GL surface; the live view-tree dump is the
  ground truth for screens that render off it. Synthetic taps are dispatched to
  one window at a time and do not emulate a system IME or system-wide focus.

---

## Independence

This repository is **self-contained**: source, prebuilt binaries, installer,
test fixtures, docs and evidence all live here; nothing requires cloning or
installing the upstream PenguDroid repository. The engine originates from the
[PenguDroid](https://github.com/denizomer10/PenguDroid) project (fork lineage
documented in commit history); the agent kit, `pengux` crate, MCP server,
virtual device/sensors, compatibility fixes, packaging and this documentation
are this project's own work, published under the same [Apache-2.0](LICENSE)
license.

## Documentation

- [`docs/TESTING.md`](docs/TESTING.md) — test matrix, live probes, evidence and footprint/memory measurements
- [`docs/FOOTBALL-3D-TEST.md`](docs/FOOTBALL-3D-TEST.md) — live 3D football game test (Aveon Eleven) with screenshots and limits
- [`docs/RELEASE-0.5.2.md`](docs/RELEASE-0.5.2.md) — 0.5.2 notes: `_ctype_` ABI fix, F-Droid eSpeak NG validation
- [`docs/RELEASE-0.5.1.md`](docs/RELEASE-0.5.1.md) — 0.5.1 notes: paced silent audio sink, TTS service plumbing, evidence
- [`docs/RELEASE-0.5.0.md`](docs/RELEASE-0.5.0.md) — 0.5.0 notes: Unicode `text`, window-geometry fix, evidence
- [`docs/PROJECT-JOURNEY.md`](docs/PROJECT-JOURNEY.md) — the whole build, with measurements
- [`docs/TINYHERO-END-TO-END.md`](docs/TINYHERO-END-TO-END.md) — one verified end-to-end run
- [`docs/AI-REPRODUCE-GUIDE.md`](docs/AI-REPRODUCE-GUIDE.md) — reproduce it step by step
- [`docs/VS-FAST-TEST-KIT.md`](docs/VS-FAST-TEST-KIT.md) — versus the fast-test-kit
- [`docs/LANDSCAPE-AGENT-TOOLING.md`](docs/LANDSCAPE-AGENT-TOOLING.md) — versus Waydroid/Drion/ReDroid/RustyDroid
- [`docs/IDEA-AND-PROCESS.md`](docs/IDEA-AND-PROCESS.md) — design rationale
- [`docs/evidence/`](docs/evidence/) — full screenshots, game video, sensor log, probes
  (also one compressed bundle: [`evidence-bundle.zip`](docs/evidence/evidence-bundle.zip))
