# Tests and validation

This page is the index for what is tested, how to run it, and where the
measured evidence lives. Counts below are from the 0.5.2 tree (2026-12-24).

## Automated tests

The CI selection is run from the repository root:

```sh
# CLI, agent kit, daemon, protocol (262 tests)
cargo test --release -p pengux -p pengudroid-proto -p pengudroid-daemon \
  -p pengudroid-cli -- --skip create_context_and_swap_geometry

# Shim / Bionic translation layer (182 tests)
cargo test --release -p pengudroid-shim --lib
```

`create_context_and_swap_geometry` is skipped in headless CI because it needs a
real DRM/KMS dmabuf export. Total: **444 tests, 0 failed**.

Coverage highlights:

| Area | Examples |
| --- | --- |
| APK/manifest parser (`apk.rs`) | ZIP/DEX/ARSC parsing, component defaults, alias resolution, `<intent-filter>` actions/categories |
| Agent commands (`agent_cmd.rs`, `apphost.rs`) | `tap`/`swipe`/`click_text` parsing, Unicode `text` via `InputConnection`, main-thread task dispatch |
| Binder broker (`binder.rs`) | API-37 activity/service transactions, implicit Intent parsing, package-filtered `TTS_SERVICE` queries, local-binder lifetime, HIDL, audio focus/player, billing, settings |
| Audio (`lib.rs`, `audiotrack/`, `audio.rs`) | AudioTrack/AAudio/OpenSL paths, dead-sink behavior, paced `__audio-null` sink timing and invalid arguments |
| TTS plumbing (`apphost.rs`, `binder.rs`) | manifest `TTS_SERVICE` publication, `tts_default_synth`, package-targeted implicit binds, `createSession` transaction codes, callback binder acquire/release |
| Other runtime pieces | virtual sensors/input, telephony/device profile, daemon lifecycle/detached launches, runtime provisioning checks |

New or recently added regression tests include:

- `apk::tests::manifest_intent_filters_collect_actions_and_categories`
- `binder::tests::implicit_api37_intent_parses_action_package_and_null_component`
- `binder::tests::action_service_queries_match_action_and_package_filter`
- `binder::tests::local_binder_at_the_end_of_a_short_parcel_is_found`
- `tests/audio_null.rs` (`__audio-null` pacing and invalid parameter rejection)
- `tests::ctype_table_matches_bionic_flags` (exported `_ctype_` is a pointer to the table)

## Live probes

These environment variables trigger framework probes inside the hosted app
process; launch through `tools/pengux-live-run.sh`:

```sh
# Settings provider / Binder scalar checks
PENGUDROID_PROBE_SETTINGS=1 tools/pengux-live-run.sh app.apk /tmp/px-run

# API-37 AudioTrack gate
PENGUDROID_PROBE_AUDIO_API37=1 tools/pengux-live-run.sh app.apk /tmp/px-run

# Framework TextToSpeech via the system manager (default engine)
PENGUDROID_PROBE_TTS=1 tools/pengux-live-run.sh app.apk /tmp/px-run

# Framework TextToSpeech via direct package-targeted bindService
PENGUDROID_PROBE_TTS=direct PENGUDROID_PROBE_TTS_ENGINE=<package> \
  tools/pengux-live-run.sh app.apk /tmp/px-run
```

Interactive agent validation uses `tools/pengux-live-run.sh` plus
`PENGUDROID_AGENT_CMD`/`PENGUDROID_AGENT_OUT` (see `docs/agent-skill.md`) and
`tools/pengux-mcp-smoke.py` for the MCP stdio end-to-end check (9/9, 13 tools).

## Tested TTS engines

| Engine | Source / APK | Discovery / connection | Synthesis | Evidence |
| --- | --- | --- | --- | --- |
| Sila TTS (`app.sila.tts`) | internal build, x86_64 mini model | system-manager and direct package bind; 3 voices; default engine set | `speak` 0, AudioTrack 24000 Hz mono, paced null sink | `docs/evidence/tts-audio/{system,direct}-probe.txt` |
| eSpeak NG 1.52.0 (`com.reecedunn.espeak`) | F-Droid `com.reecedunn.espeak_22.apk` (10 MB; voices extracted to ~19 MB app data) | system-manager and direct package bind; **133 voices**; default engine set | `speak` 0, AudioTrack 22050 Hz mono, paced null sink; `DownloadVoiceData` extracted bundled voices | `docs/evidence/tts-audio/espeak-ng-*.txt` |

The eSpeak NG run also caught the Bionic `_ctype_` pointer-ABI bug fixed in
0.5.2; see `docs/RELEASE-0.5.2.md`.

## Live 3D football game test

- **Aveon Eleven 1.0** (`com.aistudio.apexeleven.kfxqzm`, GitHub
  `Bmj62/AVEONELEVEN` release `latest`, 21,266,991 bytes) — pure
  Kotlin/Compose + OpenGL ES 2.0. Verified menu, quick exhibition match, 3D
  pitch/stadium/players, HUD/radar, touch joystick and buttons, simulation
  advancing to `8'` with score `0-1`, ~18.4 captured swap-frames/s, guest
  `VmHWM = 548,452 KiB`. Sound logs `AudioTrack ... Error code -3` and is
  silent (app catches it). Screenshots capture the GL and HUD layers separately
  because the kit does not composite layers. Full report:
  [FOOTBALL-3D-TEST.md](FOOTBALL-3D-TEST.md), evidence in
  `docs/evidence/football-3d/`.
- Non-passing comparisons recorded in that report: Play Store **3D Soccer /
  Football 3D** (`ti.soccer` 1.730, ARM-only SDL2 + Ads WebView) and
  **STRIKER '98** (Capacitor WebView).

## Recorded evidence

- `docs/evidence/kit-0.5.0/` — Smooth v1.5.0 Unicode text, AlertDialog/Spinner
  bounds, popup frame, MCP smoke output, raw log excerpt.
- `docs/evidence/tts-audio/` — Sila TTS system-manager/direct-bind probes;
  F-Droid eSpeak NG 1.52.0 voice extraction, system-manager and direct-bind
  probes (133 voices, `speak` 0, paced null sink).
- `docs/evidence/tinyhero/`, `docs/evidence/game/` — TinyHero end-to-end and
  native-game captures.
- Release notes: `docs/RELEASE-0.5.0.md`, `docs/RELEASE-0.5.1.md`,
  `docs/RELEASE-0.5.2.md`; all 444 tests were run locally on the 0.5.2 tree.

## Footprint and memory

Measured on the validation host (2026-12-24):

| Item | Download | On disk / RAM |
| --- | --- | --- |
| FastTest kit tarball (`0.5.2`) | **4,547,912 bytes (4.34 MiB)** | **10,414,035 bytes (9.93 MiB)** unpacked |
| Android 17 x86_64 runtime GSI archive | **1,022,217,967 bytes (975 MiB / 1.02 GB)** | kept in cache unless deleted |
| Prepared runtime (`runtime/android17-x86_64`) | — | **2,703,148,700 bytes (2.52 GiB)** |
| Runtime cache with kept GSI archive | — | **~3.47 GiB** |
| Per-live-launch temporary runtime copies (`/tmp/pengudroid-art-*`) | — | **~341 MiB** per guest (reaped by the scripts) |
| App data under `~/.local/share/pengudroid/data/` | — | e.g. Smooth 6.1 MB, eSpeak voices 19 MB, Sila model 108 MB |

`tools/prepare-android17.py` refuses to start preparation with less than
**12 GiB free disk** (archive + extraction workspace + final tree). Steady
state after setup plus one cached archive is about **3.5 GiB**; budget ~5 GiB
free for apps/data/temp copies.

RAM has no hard-enforced minimum, but:

- ART's default per-guest heap limit is `-Xmx512m`.
- Measured eSpeak NG TTS live guest: `VmHWM = 277,740 KiB` (**~271 MiB**);
  launcher + daemon add ~49 MiB, for roughly **~320 MiB** host RSS at peak.
- Measured Aveon Eleven 3D football live guest: `VmHWM = 548,452 KiB`
  (**~536 MiB**), 31 threads (software OpenGL + Compose HUD).
- Historical sustained live NewPipe guest RSS is ~371–379 MiB.
- Recommendation: **2 GiB RAM minimum** for one headless guest, **4 GiB
  comfortable**; larger games with native assets may need more.
