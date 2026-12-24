# 3D football game test — Aveon Eleven

Tested live on the headless Android 17 / API 37 x86_64 runtime
(`tools/pengux-live-run.sh`, unprivileged `pengu` user, no KVM/GPU).

## Game under test

| Field | Value |
| --- | --- |
| Title | Aveon Eleven (`Aveon Eleven` — offline-first 3D football career) |
| Package / version | `com.aistudio.apexeleven.kfxqzm` / `1.0` (versionCode 1) |
| APK | `aveon-eleven.apk`, **21,266,991 bytes** (20.3 MiB) |
| SHA-256 | `5db9ae0e2211678a9525d1aa2267cb959d437728917d2ba9a1fe313913e511b2` |
| Source | https://github.com/Bmj62/AVEONELEVEN release `latest` (commit `83f1b40f4bed`, 2026-12-16) |
| Manifest | minSdk 24, targetSdk 36, launcher `com.example.MainActivity`, portrait 720×1280 |
| Rendering | Kotlin + Jetpack Compose HUD + OpenGL ES 2.0 `GLSurfaceView` 3D renderer; ships `lib/x86_64/libandroidx.graphics.path.so` and no ARM-only game `.so` |

## What was exercised

1. Launched the APK with `tools/pengux-live-run.sh`, waited for the first
   rendered frame, and captured the menu.
2. Tapped `QUICK 3D EXHIBITION MATCH` at `(360,553)` (Compose semantics are not
   exposed through the view-tree dump, so the coordinate came from the captured
   menu frame).
3. Observed the 3D match layer and the Compose HUD layer.
4. Drove input through the agent channel:
   - joystick swipe `154 1131 → 260 980` (800 ms),
   - `SPRINT` tap `(332,940)`,
   - `SWITCH` / `SLIDE` / `PRESS` taps `(500,1148)`, `(632,1148)`,
   - additional pitch taps.
5. Let the match simulation run and checked that game state advanced, then
   measured captured swap rate and guest RSS.

## Results

| Check | Result |
| --- | --- |
| APK parse / manifest | Passed (`pengudroid info`): package, launcher, min/target SDK parsed |
| Bind + launch | `handleBindApplication returned normally`; `handleLaunchActivity returned an Activity for com.example.MainActivity` |
| 3D renderer | Real OpenGL ES 2.0 `GLSurfaceView` surface created at 720×1280 (`[blast] update ... fmt=0x4`, `Surface.copyFrom(queue)`); pitch, stadium stands, ball and players visible in the GL layer |
| HUD | Compose scorebug, mini radar, commentary, joystick and controls rendered |
| Input | All agent taps/swipes acknowledged; joystick/controls visibly moved state (SPRINT highlighted, players moved) |
| Simulation | Match clock advanced `0'` → `8'`; score changed `AVE 0-0 OPP` → `AVE 0-1 OPP`; commentary updated (`Clean tackle by Milos Ramos!`); mini radar dots updated |
| Frame rate | **~18.4 captured frames/s** over a 10 s window (184 new 720×1280 frames; software GL / `-Xint`; includes frame dumping to disk) |
| Memory | Guest `VmHWM = 548,452 KiB` (**~536 MiB**), `VmRSS = 516,528 KiB`, 31 threads; launcher parent ~46 MiB + daemon ~3 MiB |
| Stability | No crash; no fatal signal; match remained interactive |
| Sound | `android.media.AudioTrack: Error code -3 when initializing AudioTrack` logged repeatedly by the game's procedural `SoundEngine` (static-mode AudioTrack); the app catches it and continues silently. Audible game audio is **not** verified. |

## Screenshots (720×1280)

The game renders two independent surfaces: the `GLSurfaceView` 3D layer and
the Compose HUD layer. **`pengux shot` captures the most recently written
surface, not a composite** (existing single-layer capture limitation), so the
evidence keeps both layers separately:

- [Menu](evidence/football-3d/aveon-menu.png) — title screen, `CREATE CLUB & START CAREER`, `QUICK 3D EXHIBITION MATCH`
- [Match 3D layer](evidence/football-3d/aveon-match-3d.png) — OpenGL ES pitch, stadium, players, ball
- [Match HUD layer](evidence/football-3d/aveon-match-hud.png) — score `AVE 0-1 OPP 8'`, radar, commentary, Sprint/Switch/Slide/Press controls
- [Live log excerpt](evidence/football-3d/aveon-live-excerpt.txt)

## Reproduction

```sh
tools/pengux-live-run.sh /path/to/aveon-eleven.apk /tmp/px-football
# then from another shell:
export PENGUDROID_AGENT_CMD=/tmp/px-football/agent.cmd
export PENGUDROID_AGENT_OUT=/tmp/px-football/agent.out
bin/pengux cmd tap 360 553       # QUICK 3D EXHIBITION MATCH
bin/pengux shot --frame-dir /tmp/px-football/frames --out match.png
```

Use `PENGUDROID_DUMP_FRAME_EVERY` (or delete `/tmp/px-football/frames`
periodically): dumping every frame at 720×1280 produces ~2.7 MB/frame and can
fill several GB during a long match.

## Other 3D football APKs checked (not passing on default x86_64 runtime)

| APK | Result |
| --- | --- |
| **3D Soccer / Football 3D** (`ti.soccer` 1.730, Play Store mirror, 10.3 MiB) | Launches to `ti.soccer.ThreeDSoccer`, but the APK ships only `arm64-v8a`/`armeabi-v7a` SDL2 libraries (`libSDL2.so` cannot load on x86_64), and Google Mobile Ads initialization then hits the unimplemented WebView provider (`WebViewFactory.getProvider`). Needs the ARM64 native-bridge guest or an x86_64-compatible build. |
| **STRIKER '98** (`com.instinct.striker98` 1.0, Capacitor WebView, 9.1 MiB) | Fails at `WebViewFactory.getProvider` (`UnsupportedOperationException`) during activity create — the documented WebView limitation, not a game-logic failure. |

Neither alternative is counted as a passing 3D test. Aveon Eleven is the
verified working 3D football case because it is pure Kotlin/Compose + OpenGL ES
2.0 and includes an x86_64 library.
