---
name: PenguDroid FastTest (pengux)
description: Install, run, and drive a headless Android APK (no KVM, no GPU, no device, no display) as an AI agent — pengux CLI, MCP server, virtual phone with 11 live sensors, and the one-shot test ladder. Use when the task asks to analyze, boot, tap/click, read the UI of, or otherwise interact with an Android APK, or to set the virtual device state (SIM/call/sensors) of a PenguDroid app.
---

# PenguDroid FastTest — headless Android for AI agents

Turn a plain 64-bit Linux box into a headless Android that **you** (the agent)
drive with millisecond round-trips. Static APK triage, live boot, tap by label,
view-tree probing, real screenshots, an MCP server, a mutable virtual phone,
and native NDK/SDL games — no hypervisor, GPU, display, or physical device.

**Run every command from the package root** (the directory that contains
`bin/`, `scripts/`, `docs/`, `fixtures/`). Both the source checkout and the
extracted release tarball use this same layout, so the instructions below work
in either. That root is one directory above this skill's folder
(`.opencode/skills/pengux/` → `../..`).

---

## 1. Install (one command)

```bash
# inside the extracted tarball (or the source checkout), same root:
./scripts/pengux-setup.sh          # non-root user + pinned Android 17 runtime (~1.0 GB download, ~2.5 GiB unpacked, cached) + WebView fix
```

Requirements: 64-bit Linux, ~5 GiB steady-state free disk (provisioning checks 12 GiB free), 2 GiB RAM minimum recommended, an unprivileged user account.
First run downloads and caches the runtime; later installs are instant.
Environment variables you may need to set (see `bin/pengux --help` and the
scripts): `PENGUDROID_AGENT_CMD`, `PENGUDROID_AGENT_OUT`, `PENGUX_FRAME_DIR`,
`PENGUX_LAUNCH_LOG`, `PENGUDROID_DEVICE_PROFILE`.

## 2. Test any APK in one shot (fastest path)

```bash
./scripts/pd-fastreport.sh /path/to/app.apk /tmp/px-run
```

Runs the whole ladder in ~27–32 s and exits 0 on success:
static triage (~133 ms) → live boot → agent round-trips → screenshot + OCR →
MCP stdio end-to-end (9/9) → virtual-sensor fixture. The report is printed
with evidence paths at the end. Use this first when the goal is a quick
"does it run / is it healthy" answer.

## 3. Drive an app interactively

```bash
./scripts/pengux-live-run.sh /path/to/app.apk /tmp/px-run   # boots the app, starts the agent channel
# in another terminal (or export the pair of env vars from the run script):
export PENGUDROID_AGENT_CMD=/tmp/px-run/agent.cmd
export PENGUDROID_AGENT_OUT=/tmp/px-run/agent.out

bin/pengux cmd ping                          # agent is alive (~15 ms median); ack-guaranteed
bin/pengux cmd click_text "Start server"     # tap by label — no coordinates
bin/pengux cmd probe                         # live view tree as `views:` lines (UI as data)
bin/pengux cmd probe verbose                 # verbose view tree
bin/pengux cmd tap 360 670                   # raw pixel tap (down+up)
bin/pengux cmd longpress 360 670 1200        # press-and-hold
bin/pengux cmd swipe 100 1200 100 200 400    # swipes up
bin/pengux cmd text "hello سلام 123"         # Unicode text via the focused editor's InputConnection
bin/pengux cmd key 28                        # keycode (28 Enter, 158 Back, 42 Shift, 15 Tab)
bin/pengux cmd back                          # Android Back
bin/pengux shot --frame-dir /tmp/px-run/frames --out screen.png   # newest guest frame as PNG
```

The **control plane is a separate process**: even if the app's render thread
wedges (headless WebView/software-GL init), `ping` keeps answering at
~12 ms and the app's own HTTP/SSE APIs keep serving.

## 4. MCP for agents (the important one)

`pengux mcp` is a **stdio MCP server** (13 tools). Start it, then have any MCP
client talk JSON-RPC ≥2.0 over stdin/stdout:

```bash
bin/pengux mcp --cmd-file /tmp/px-run/agent.cmd --out-file /tmp/px-run/agent.out \
               --frame-dir /tmp/px-run/frames --log /tmp/px-run/apphost.log \
               --device-profile /tmp/px-run/device.profile
```

13 tools, callable like `{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"<tool>","arguments":{...}}}`:

| Tool | Arguments | Effect |
| ---- | --------- | ------ |
| `apk_triage` | `path` | static triage without a runtime (~136–246 ms) |
| `device_state` | — | read virtual profile (SIM/radio/call/IMEI/network) |
| `device_set` | `call`/`radio`/`sim`/`imei`/`network`/`data`/`motion`/`accel`/`gyro`/`mag`/`light`/`proximity`/`pressure`/`humidity`/`temperature` | update virtual device live |
| `screenshot` | `save?` (host path) | newest guest frame as PNG image |
| `tap` | `x`,`y` | down+up at pixel coords |
| `longpress` | `x`,`y`,`ms?` | press-and-hold |
| `swipe` | `x1`,`y1`,`x2`,`y2`,`ms?` | swipe |
| `key` | `keycode`,`state?` | inject a Linux evdev keycode |
| `back` | — | Android Back |
| `text` | `text` | type Unicode via `InputConnection` (ASCII key fallback) |
| `click_text` | `text` | find visible widget by label and tap its centre |
| `ui_dump` | `verbose?` | trigger view-tree dump, return new `views:` lines |
| `wait` | `ms` (≤60000) | bounded wait for rendering |

Recommended agent loop: `apk_triage` → (boot via `pengux-live-run.sh`) →
`screenshot` → `ui_dump` → `click_text`/`tap` → `wait` → `screenshot` …
Use `device_set` to provoke telephony/sensor states (ringing call, shake, LTE)
and verify the app reacts. An end-to-end scripted check that exits 0 is:
`python3 scripts/pengux-mcp-smoke.py /tmp/px-run app.apk`.

## 5. Virtual phone + sensors (live, no restart)

```bash
bin/pengux device set --call ringing --radio on --sim on --network lte --data connected
bin/pengux device set --motion shake --accel 1,2,3 --gyro 0,0,0 --mag 50,-10,20
bin/pengux device set --light 120 --proximity 2.5 --pressure 1013.25 --humidity 45 --temperature 22
```

These write to the profile file the daemon re-reads per transaction. Native
NDK/SDL apps see **11 real virtual sensors** (accel, gyro, mag, gravity,
linear acceleration, rotation vector, light, proximity, pressure, humidity,
temperature) with events delivered at the caller's struct stride — animated
at rest, live-mutable at any time.

## 6. Verifying / fixtures

```bash
sh fixtures/sensors-app/run-test.sh   # real C NDK program linked against the shim: enumerates
                                      # 11 sensors, enables a queue, delivers events, follows profile
python3 tools/pengux-bench.py ...     # timing benchmark (see tools/)
```

## 7. Facts to trust and limits to respect

Measured on this kit (headless, 2 vCPU, no KVM/GPU, llvmpipe): static triage
133–136 ms · cold boot → first agent-controlled frame ~8.3 s · `ping` median
~15 ms · `tap` ack ~94 ms · `probe` ~12 ms · MCP 9/9, 13 tools · guest API
11/11 ×3 · TuxRider (NDK/SDL) ~47 FPS · `pd-fastreport.sh` ~27–32 s full ladder.

Limits: WebView *chat* surfaces stall headless (software-GL Chromium init; the
agent loop and the app's own APIs keep working) · Java-framework
`SensorManager` is not wired (the native NDK `ASensorManager_*` path is) ·
no mic/camera/real-GPU verification · frame capture shows the main GL surface
(use `ui_dump` as ground truth for screens that render off it).

## 8. Reference

- `docs/README-level` story: `README.md` (top of package), `docs/PROJECT-JOURNEY.md`
- Verified end-to-end run: `docs/TINYHERO-END-TO-END.md`
- Reproduce step by step: `docs/AI-REPRODUCE-GUIDE.md`
- Versus alternatives (Waydroid/Drion/ReDroid/RustyDroid): `docs/LANDSCAPE-AGENT-TOOLING.md`
- Evidence (screenshots, game video, sensor log, probes, web-optimized shots):
  `docs/evidence/` and `docs/web-shots/`

Source: `https://github.com/ampl0/pengudroid-fasttest` (releases ship a
prebuilt, self-contained tarball — no upstream clone needed).
