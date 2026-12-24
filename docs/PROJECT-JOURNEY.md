# Project journey — from a PenguDroid fork to an agent-native fast-test platform

This document consolidates everything that was asked, researched, built, fixed,
tested and honestly measured — in order. It is the map; deep dives live in the
linked files and the raw captures live in `evidence/tinyhero/`.

Companion docs: [`IDEA-AND-PROCESS.md`](IDEA-AND-PROCESS.md) (why it is built
this way) · [`AI-REPRODUCE-GUIDE.md`](AI-REPRODUCE-GUIDE.md) (step-by-step
reproduction) · [`TINYHERO-END-TO-END.md`](TINYHERO-END-TO-END.md) (the full run
with commands) · [`VS-FAST-TEST-KIT.md`](VS-FAST-TEST-KIT.md) (side-by-side
comparison) · [`LANDSCAPE-AGENT-TOOLING.md`](LANDSCAPE-AGENT-TOOLING.md)
(PenguDroid vs Waydroid/Drion/ReDroid/RustyDroid) ·
[`evidence/tinyhero/`](evidence/tinyhero/) (screenshots, logs, probe outputs,
bench numbers).

---

## 1. The original ask

> Build an **"Enhanced PenguDroid"** in Rust: the fastest, no-KVM way to run
> Android apps and let an **AI agent drive them** — screenshots, UI analysis,
> touch/key simulation, and **simulated device state** (calls, sensors) —
> including games. Make it fast to boot, make the output agent-readable, and
> document it in cleanvoice's docs style, compared against
> `ampl0/pengudroid-fast-test-kit`.

Then, mid-project:

> try this app fully also https://github.com/ampl0/tinyhero-chat/

So the deliverable grew to: **real, working code** on top of upstream
PenguDroid, plus a **genuine, evidence-backed end-to-end run of TinyHero**, plus
honest documentation of both the wins and the hard limits.

## 2. What we started from

| Piece | Details |
|---|---|
| Base fork | `denizomer10/PenguDroid` at HEAD `fc4bb63`, a Rust workspace of **16 crates** v0.3.0 (Apache-2.0) in `/content/pengudroid` |
| Runtime target | cached Android 17 x86_64 GSI runtime (no KVM, no GPU, no container) |
| Fast-test kit | `ampl0/pengudroid-fast-test-kit` — a companion repo that measures "cold start → first screenshot ≈ 84 s, `pd-fast.sh` one tab ≈ 32 s, static `pd-doctor.sh` ≈ 0.8 s" |
| Test app | `ampl0/tinyhero-chat` — TinyHero v1.2.1 (`app.tinyhero`, 5 703 644 B, SHA-256 `1701df9e…960fe`), a Kotlin Pocket LAN server + WebView chat with 18 passing host JVM unittests already in its repo |

The kit's most useful ideas were adopted wholesale as ground rules for this
project:

1. **Cheapest check first** — static checks before boot, host JVM before guest.
2. **Prove runtime behavior downstream** of the risky code, never by exit code.
3. **Warm-snapshot the expensive stack** once, reuse it every launch.
4. **Reap the ~393 MB per-launch `/tmp/pengudroid-art-*` leak** or the next
   boot silently fails.
5. **Headless taps work** (`PENGUDROID_SYNTH_CLICK`), but view apps can also be
   driven by writing their own prefs — pick whatever is cheaper.
6. **`pkill -f <name>` from a shell whose own text contains the name kills the
   shell.** Scope by user + exact argv.

## 3. What we built (the "Enhanced" part)

All uncommitted work in the fork; nothing upstream was destroyed.

### 3.1 A new crate: `pengux` — agent-native, static-first tooling

`crates/pengux` (pure Rust, no SDK, no runtime) adds:

- `pengux triage <apk> [--json]` — a pure-Rust ZIP + AXML parser that reports
  package/version/sdks, dex and class counts, native libs, activities,
  permissions, and **hints** (webview, kotlin, debuggable, …) in **~133 ms
  median**. This is the "static rung" of the kit, rebuilt in-process.
- `pengux shot --frame-dir D --out out.png` — a hand-rolled PPM→PNG encoder so
  the agent gets a real PNG (720×1280) without ImageMagick.
- `pengux device show|set` — read/write the virtual phone profile (SIM, call
  state, IMEI/MEID/device-id, network type, data state).
- `pengux cmd …` — a live command **client** for the apphost's agent channel.
- `pengux mcp …` — an **MCP stdio server** exposing 13 agent tools
  (`apk_triage`, `device_state`, `device_set`, `screenshot`, `tap`,
  `longpress`, `swipe`, `key`, `back`, `text`, `click_text`, `ui_dump`,
  `wait`).

`cargo test -p pengux` → **15/15 pass**.

### 3.2 A live agent channel inside the running app

`crates/pengudroid-cli` gains a command file (`PENGUDROID_AGENT_CMD` /
`PENGUDROID_AGENT_OUT`) read by the apphost's input pump. Commands
(`<id>|<verb …>`) are parsed by `agent_cmd.rs` into a small op stream
(`touch down/up`, interpolated `swipe`, key down/up, `text` with shift handling,
`click_text`, `probe`, `back`, `ping`), executed against JNI views, and each is
acknowledged with `ack <id> ok|error|notfound <detail>`. `probe` dumps the live
view tree (class, text, bounds, visibility) straight into the launch log.

### 3.3 A virtual device that phones home live

`crates/pengudroid-daemon`'s telephony stub (`telephony_transact_with`) now
loads a `VirtualDevice` profile on **every transaction** from
`pengudroid_proto::device_profile_path()`
(`$XDG_RUNTIME_DIR/pengudroid/device.profile`). `pengux device set` rewrites it;
the next `getCallState`/`getPrimaryImei`/`isRadioOn`/`getNetworkType…` answer
the new value **with no daemon restart**. Daemon tests **71/71 pass**.

### 3.4 A real bug we found and fixed in HEAD

`disabled_changes()` in `crates/pengudroid-cli/src/compat.rs` unconditionally
called `Runtime::load()` on the `pengudroid-runtime.json` descriptor — but a
runtime prepared by the **legacy** setup tool stores a provenance file under
that same filename. `Runtime::load()` parses it as a component descriptor and
the bind failed with *"platform compat policy: unsupported component runtime
schema/target"* → ART never entered its main loop. Fixed by routing through
`Runtime::from_root_if_component()` (which explicitly recognises the legacy
format) and falling back to the directory scan; guarded by a new unit test.

### 3.5 Honest stubs we did NOT fake

- `ASensorManager_*` in the shim remains a stub that returns a null sensor list
  — no fake accelerometer numbers are produced.
- Guest frame dumps only capture the **main GL surface**; dialog/WebView
  surfaces do not appear in PNGs (see §6).

## 4. The numbers (measured, not estimated)

| Measurement | Result |
|---|---|
| `pengux triage --json` median of 5 | **133–136 ms** |
| Cold launch: harness invocation → `JNI_CreateJavaVM` | **2.1 s** |
| → `ActivityThread` attached | **3.1 s** |
| → `MainActivity` resumed | **7.7 s** |
| → agent channel listening | **7.9 s** |
| → first `.ppm` frame on disk | **8.3 s** |
| → first `pengux cmd ping` ack | **8.3 s** |
| Agent `ping` round-trip (full client, 30×) | med **15.5 ms** (min 11.8 / max 23.2) |
| Agent `tap` round-trip (down+up injected) | med **~94 ms** |
| Live view-tree `probe` | **~12 ms** |
| MCP `screenshot` (PPM→PNG, PNG block to client) | instant, 720×1280 |
| Guest-server API probe (11 checks, run 3×) | **11/11**, 11/11, 10/11→11/11 on retry |

Comparison with the kit: `pd-fast.sh` measures ~32 s to sway→launch→first
frame→OCR (≈84 s cold-to-screenshot); our equivalent `tools/pengux-bench.py`
number is **8.3 s to a renderable, agent-controlled frame** on the same class
of headless llvmpipe host.

## 5. TinyHero, actually run (the short story)

The full command transcript is in [`TINYHERO-END-TO-END.md`](TINYHERO-END-TO-END.md).
In order:

1. **Static triage** (`pengux triage`): `app.tinyhero` 1.2.1 (4), minSdk 24 /
   targetSdk 34, 3 dex files, 6547 classes, webview=true kotlin=true, 0 native
   libs, 4 activities / 1 receiver / 1 provider, debuggable=true, 9
   permissions; warned about the WebView provider + debuggable.
2. **Boot under the enhanced binaries**: home screen renders and OCRs to the
   expected "Stopped · Port 8787 — tap Start server" layout.
3. **Agent taps it running** (coordinate-free): `click_text "Start server"`
   resolves the real target at (360,670) → `● Running`, host
   `curl http://127.0.0.1:8787/api/health` answered
   `{"ok":true,"version":"1.2.1",…}`. (An earlier build had clicked the
   *caption*'s label at y≈540 and needed a manual `tap 360 673`; the fix is
   recorded in §7.3 and `evidence/tinyhero/click-text-fix.txt`.)
4. **Guest API exercised end-to-end** (`tools/tinyhero-guest-probe.py`,
   in-guest loopback): rooms/messages/reactions, SSE with 2 live subscribers,
   poll fallback + typing + presence + call events, upload/download with
   SHA-256 + filename collision, chunked upload + Range, a real fs-manager
   mkdir/list/rename/send/delete, path-traversal blocked, HTML upload forced
   download — **11/11**, three times.
5. **Agent navigates the UI**: Settings screen OCRs (port field, helper text,
   "Save & restart server"), `tap` into the field, `key`+`text "4444"` replaces
   it character by character, save → server restarts on **:4444** and health
   answers there; state persists across relaunch (TinyHero re-opened on 4444).
6. **MCP end-to-end** (`tools/pengux-mcp-smoke.py`): initialize, `tools/list`
   (13 tools), `apk_triage`, `device_set`+`device_state` round-trip,
   `screenshot` returning a real PNG image block, `ui_dump` (89 view lines),
   `wait`, `tap`, and correct `isError` on bad arguments — **9/9 PASS**.
7. **A simulated incoming LTE call, live**: `pengux device set --radio on
   --sim on --call ringing --network lte --imei 350000000000001 …` →
   the daemon's telephony stub answers `getCallState=1 (ringing)`,
   `hasIccCard=true`, `getNetworkTypeForSubscriber=13 (LTE)`,
   `getPrimaryImei="350000000000001"`; `--call offhook` flips it to `2`
   **without a daemon restart**; `--reset` returns to the empty phone.
8. **The honest brick wall**: the WebView **ChatActivity does not finish
   launching** headless (3 reproductions, §6).

## 6. Hard limits, stated plainly

- **WebView chat rendering.** `Chat` activity start is requested, the
  `com.android.webview` provider (145.0.7632.218) is verified/installed,
  Chromium's native library loads, `cr_CombinedPProvider #linkNativeInternal`
  runs — but `handleLaunchActivity` for `ChatActivity` **never returns** and no
  new frame is produced (reproduced 3×; the 57-minute stress run produced no
  frame past the home screen). The **agent loop stays alive** through the hang
  (ping med 11.7 ms) and the **server keeps serving** the API on the stub port —
  only the render thread is wedged in Chromium/software-GL init. On a real
  phone the WebView path is standard Android; headless llvmpipe + SwiftShader
  at 720×1280 is the blocker. Visual proof of in-guest chat remains
  unattainable here for the same reason the frame dump never captures
  dialog/WebView surfaces.
- **Games / real GPU.** No GPU, no Vulkan, no KVM in this container: nothing
  about CoD/etc. gameplay or dedicated-GPU rendering is verified here.
- **Mic / camera.** Real-device only; TinyHero's "Phone access" test button
  cannot be meaningfully exercised headless.
- **Sensors are virtual by design** (resolved in v0.4.0 — see §9): native apps
  see 11 real, animated, live-mutable readings; they follow the device profile
  rather than any hardware. The Java-framework `SensorManager` (used by Java
  apps rather than NDK apps) is not yet wired end-to-end.
- **Frame capture surface.** Only the main GL surface (s0) appears in `pengux
  shot`; use the **view-tree dump** as the agent's ground truth for screens
  that render off the main surface.

## 7. Lessons (the working rules this project proved)

1. **A live agent channel is cheap and changes everything** — a 10-line
   command-file loop in the input pump gave a fully scriptable app that the AI
   (or any agent) can drive with ack-guaranteed round-trips in milliseconds.
2. **Simulated device state should be re-read per transaction** — writing a
   profile file beats daemon-management APIs; it makes "live phone" mutations
   trivially testable and restart-proof.
3. **`click_text` resolves the real tap target.** Two real root causes haunted
   the first attempts: (a) substring matching picked the *caption* "Port 8787 —
   tap Start server" instead of the button "Start server"; (b) geometry used
   `getGlobalVisibleRect`, which reports *window* coordinates while the input
   pump dispatches in *screen* space. The fix (live-verified on TinyHero) is a
   three-part rule: prefer the **shortest** matching text, use
   `getLocationOnScreen(+size)` for the rect, and skip a clickable
   *label* TextView to reach the enclosing control. Result:
   `click_text "Start server"` → (360,670) → server running; `"Stop server"`,
   `"Start server"`, `"Settings"` all work with **zero hardcoded coordinates**.
   When a label still misbehaves, a coordinate `tap` remains the fallback.
4. **Cheapest-first scales.** Static triage (133 ms) → boot (8.3 s) → live
   UI/probe (12 ms) → in-guest API checks; each rung answers as much as it can
   before the next one costs anything.
5. **The legacy-runtime descriptor really does break HEAD** — a genuine
   catch that only a fresh run surfaced, and a one-line compatibility fix
   (plus test) was all it needed.

## 8. What I would do next

- Drive the WebView further: try `--single-process` variants, a smaller
  viewport (e.g. 480×800) to shrink software-GL cost, and profile where
  Chromium blocks in `handleLaunchActivity`.
- Add a `swipe`-scrolling awareness for long view trees, and a
  "diff" command (one probe vs the last).
- Consider capturing/dumping other GLSurfaceViews (WebView surface) on the
  host side rather than relying on the shared main surface.
- `click_text` already resolves the real target (shortest label + screen
  coords + clickable-label skip, live-verified); next could be an "OCR-only"
  fallback when no view-tree match exists (frames with no TextView).

## 9. Virtual sensors (v0.4.0)

The last "honest limit" on the list — native apps saw an **empty** sensor list
(`getSensorList` → 0, `getDefaultSensor` → NULL), so any tilt/pedometer/temp
feature silently disabled itself. This version replaces the stubs with real,
profile-driven virtual sensors.

### What a native app now sees (ASensorManager_*)

- `getInstance` / `getInstanceForPackage` → a stable manager.
- `getDefaultSensor(type)` → a non-NULL, stable handle for 11 sensors:
  accelerator, magnetic field, gyroscope, light, pressure, proximity, gravity,
  linear acceleration, rotation vector, relative humidity, ambient
  temperature.
- `getSensorList` → 11 distinct, resolvable handles (the NDK `ASensorList`
  semantics: an array of pointer values, each `list[i]` usable directly).
- `createEventQueue` / `enableSensor` / `getEvents` → real events with a
  monotonic timestamp and the values below, at the **caller's struct stride**
  (from `events[0].version`, so it works regardless of NDK header generation).
- `ASensor_getName/Vendor/StringType/Type/MinDelay/Resolution/MaxRange/
  FifoMaxEventCount/ReportingMode/isWakeUpSensor` all answer per-type.

### Where the values come from — the same live-mutable profile

Sensors reuse the `device.profile` the daemon and `pengux device` already
share, re-read on every event batch:

```text
motion = idle                      # none | idle | drive | shake
accelerometer = 0,0,9.8            # m/s^2 ; gyroscope = 0,0,0 (rad/s)
magnetometer = 50,-10,20           # µT    ; light = 120 (lux)
proximity = -1                     # cm (<0 far) ; pressure = 1013.25 hPa
humidity = 45                      # %    ; temperature = 25 °C
gravity = 0,0,9.8 ; linear_acceleration = 0,0,0 ; rotation_vector = 0,0,0
```

`motion = idle` (default) adds a tiny desk-tremor drift to the axes, so a game
that *polls* sees a live, moving stream with no configuration. `--motion shake`
is unmistakable for jolt detection. An agent (or you) sets values live:

```sh
pengux device set --accel 1,2,3 --motion drive --mag 50,-10,20
pengux device set --accel 7,8,9     # next poll reads exactly this
```

The MCP `device_set` tool accepts the same keys, so any agent can steer a
game's sensor input mid-run.

### Proof (not claimed — reproduced)

- Rust unit tests (`pengudroid-shim/src/sensors.rs`): registry handles/types,
  profile parsing + defaults, event delivery at caller stride, **live profile
  mutation** picked up on the next poll, idle-motion liveliness.
- **Real C fixture** `fixtures/sensors-app/`: app.c links
  `libpengudroid_shim.so` as a normal `DT_NEEDED` dependency (exactly how an
  NDK game links it) and runs the whole documented flow. Run
  `fixtures/sensors-app/run-test.sh`. It proves: instance ok, 11-sensor list
  with resolvable handles, `getDefaultSensor` types, queue enable + `hasEvents`,
  events delivered with `ts>0` and values equal to the profile
  (`accelerometer = 5,6,7` arrives as `x=5 y=6 z=7`), then — same binary, new
  profile (`9,10,11`) — arrives as `x=9 y=10 z=11`. Gated as
  `crates/pengudroid-shim/tests/sensors_app.rs`.

### Three ABI lessons the fixture caught

1. **`ASensorList` is an array of pointers, not of structs.** The documented
   `list[i]` is an `ASensor const*` directly; returning the base of the
   descriptor array makes `list[0]` read the first field (`type=1`) as if it
   were a pointer. Fixed with a cached array of sensor-handle addresses.
2. **`ASensor_getName` must return a NUL-terminated `const char*`.** Storing
   Rust `&str` (ptr+len) made `%s` run through the adjacent fields into a
   200-byte blob. Switching the descriptor strings to `c"..."` literals fixed
   it.
3. **Respect the caller's event stride.** `ASensorEvent` size has changed
   across NDK generations; the caller sets `events[0].version =
   sizeof(ASensorEvent)`, so we write headers and the `un` union at the fixed
   offsets and honor that stride — never assuming 104 bytes.

## 10. Agent-host fixes (v0.5.0)

Two live failures surfaced while exercising real apps through the kit:

1. **Text was ASCII-only, and `InputConnection` commits ran on the pump
   thread.** `pengux cmd text` parsed each character into US-layout key events,
   so Persian/emoji were rejected and a guest IME could remap letters. The new
   `Op::Text` path finds the focused editor through
   `WindowManagerGlobal.mRoots` (not `mViews`, which holds decor Views and
   produced `no focusable window root`), builds its `InputConnection`, and
   calls `commitText` on the main Looper thread (`schedule_main_task` drained
   between `loopOnce` calls; the activity waker also wakes when tasks are
   pending). Strings use JNI UTF-16 `NewString`. Live on Smooth: `text "سلام
   دنیا ۱۲۳ Cool 480p"` → `text committed 23 char(s)`, probe reads the exact
   string; `text "720p – 480p، 24fps"` into the next field works too, with no
   `CalledFromWrongThreadException`.

2. **Elevated windows drew at 848×1408 inside a 720×1280 surface.** Android
   turns decor elevation into `LayoutParams.surfaceInsets` (64 px here); the
   framework sized the BLAST buffer and renderer root to frame + insets and
   translated content by the inset, while the host surface is fixed at
   720×1280 — dialogs/popups were shifted and clipped. `clear_surface_insets`
   now zeroes `surfaceInsets`, sets `hasManualSurfaceInsets`, clears
   `preservePreviousSurfaceInsets`, and sets `mNeedsRendererSetup` /
   `mForceNextWindowRelayout` before traversal. Live on Smooth's AlertDialog
   and Spinner popup: `[blast] update 720x1280`, dialog bounds
   `[32,32] 656x1216`, buttons visible; selecting a Spinner entry via
   `click_text` updates the closed dialog. Screenshots and logs:
   `docs/evidence/kit-0.5.0/`.

3. **The MCP smoke is no longer TinyHero-specific.** `apk_triage` is compared
   against the CLI JSON and `ui_dump` accepts any live window root; 9/9 on both
   apps. Remaining limits (WebView, media hardware/software encoders, NNAPI,
   Java sensors, DocumentsUI, guest IME, popup compositing) stay listed in
   [LIMITATIONS.md](LIMITATIONS.md).

