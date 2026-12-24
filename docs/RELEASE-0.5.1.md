# PenguDroid FastTest 0.5.1 — paced audio sink + system TTS plumbing

0.5.1 addresses the two measured limitations left after 0.5.0's TTS work:
AudioTrack playback failed on hosts without `pw-cat`/`aplay`, and a hosted TTS
engine was not discoverable/connectable through Android's framework TTS
contracts. Both changes are live-verified on Sila TTS (x86_64, Persian
mini model installed) with headless Android 17 / API 37.

## Changes

- **Paced silent audio sink fallback.** The guest shim's `spawn_sink` tries
  `pw-cat`, then `aplay`, then a new hidden helper
  `pengudroid __audio-null <rate> <channels>` (`crates/pengudroid-cli/src/audio.rs`).
  The helper consumes S16LE PCM from stdin and paces at `rate * channels * 2`
  bytes/s, giving AudioTrack/AAudio/OpenSL real backpressure and liveness with
  no host audio tool. `PENGUDROID_HOST_EXE` is exported by the ART launcher so
  guest helpers find the CLI binary (with `LD_PRELOAD`/`LD_LIBRARY_PATH`
  stripped). `PENGUDROID_AUDIO_NULL=0` disables the fallback; existing dead-sink
  unit tests still return `DEAD_OBJECT`. The fallback is silent — audible
  playback still requires `pw-cat` or `aplay`.
- **Manifest intent filters.** `apk.rs` now captures `<intent-filter>`
  `<action>` and `<category>` names on components (`Component.actions` /
  `Component.categories`), preserving launcher detection and resolving aliases.
- **TTS discovery and default engine.** Apphost publishes a `ResolveInfo` /
  `ParceledListSlice` for the manifest service's `TTS_SERVICE` action through
  `queryIntentServices`; the shim matches the action and honors an explicit
  `Intent.setPackage` filter. When the hosted package declares a service with
  `android.intent.action.TTS_SERVICE`, apphost installs
  `Settings.Secure.tts_default_synth` to that package and registers the
  package/class/action with the shim.
- **Package-targeted implicit binds.** `bindService`/`startService` resolve an
  implicit `TTS_SERVICE` Intent (package-matched) to the hosted service class,
  record the real Intent offset, and let the service host unmarshall it and
  call `onBind(TTS_SERVICE)`. `bindService*` replies now return 1 for a
  resolved bind and 0 otherwise, matching `ContextImpl.bindServiceCommon`'s
  `res != 0` contract.
- **Framework `TextToSpeech` system-manager session.** Apphost installs
  `ITextToSpeechManager.TRANSACTION_createSession` and
  `ITextToSpeechSession.TRANSACTION_disconnect` from the loaded Stubs. The shim
  `texttospeech` handle parses `createSession(engine, callback)`, takes a
  driver-style strong reference on the transient callback binder
  (`RefBase::incStrong`; released after the host roots the Java callback),
  queues a session request, and the service host creates the service, calls
  `onBind`, recovers the callback Java object from the local binder cookie with
  `javaObjectForIBinder`, and delivers
  `ITextToSpeechSessionCallback.onConnected(session=null, serviceBinder)` via
  JNI. `TextToSpeech` then calls the real local `ITextToSpeechService.Stub`
  directly.
- **Honest implicit `startActivity` refusal.** The activity parser accepts
  implicit API-37 Intents (null ComponentName); recognized non-hosted routes
  such as `android.settings.TTS_SETTINGS` and
  `android.settings.ACCESSIBILITY_SETTINGS` return
  `START_INTENT_NOT_RESOLVED` and log the action/package instead of
  "Intent could not be parsed". No Settings UI is claimed.
- **Probe + tests.** `PENGUDROID_PROBE_TTS=1` exercises the system manager
  path; `PENGUDROID_PROBE_TTS=direct` uses the private framework constructor
  with `isSystem=false` to exercise `Context.bindService(Intent(TTS_SERVICE))`.
  New tests cover manifest actions/categories, implicit Intent parsing and
  action-query package filtering, 28-byte local-binder parcels, TTS transaction
  codes, and `__audio-null` pacing/invalid parameters.

## Verified (headless, 2026-12-24)

Environment: 2 vCPU headless container, no KVM/GPU, Android 17 / API 37 x86_64
runtime, unprivileged `pengu` user; Sila APK `app.sila.tts` with the x86_64
mini model already installed under the pengu data prefix.

- **Tests:** 444 passed, 0 failed — release selection for
  `pengux`/`pengudroid-proto`/`pengudroid-daemon`/`pengudroid-cli` (262) plus
  `pengudroid-shim --lib` (182).
- **System `TextToSpeech` manager path** (`PENGUDROID_PROBE_TTS=1`):
  apphost logs `hosted TTS service app.sila.tts/app.sila.tts.service.SilaTtsService`,
  `default TTS engine set to app.sila.tts`, and TTS transaction codes installed;
  `queryIntentServices code=34 action service app.sila.tts:android.intent.action.TTS_SERVICE`
  answers both package-targeted and implicit queries; `defaultEngine =
  Some("app.sila.tts")`, `getEngines count = Some(1)`; `createSession id=1 ...
  held=true` → `service: TTS session 1 ... onBind returned a binder` →
  `callback onConnected delivered` → `TextToSpeech connection established =
  true`, `getVoices count = Some(3)`, `speak result = Some(0)`,
  `isSpeaking = Some(true)` then false; AudioTrack setup at 24000 Hz mono and
  `audio: no pw-cat/aplay on host; using paced silent null sink (24000 Hz, 1 ch)`;
  `tts: framework probe passed`. Evidence:
  `docs/evidence/tts-audio/system-tts-probe.txt`.
- **Direct package-targeted bind path** (`PENGUDROID_PROBE_TTS=direct`):
  `service request: bind app.sila.tts/app.sila.tts.service.SilaTtsService`,
  `Intent { act=android.intent.action.TTS_SERVICE xflg=0x4 pkg=app.sila.tts }`,
  `service connected 1 pending binding(s)`, same established/voices/speak and
  AudioTrack/null-sink result; `tts: framework probe passed`. Evidence:
  `docs/evidence/tts-audio/direct-bind-probe.txt`.
- **Sila UI playback:** clicking "پخش گفتار" on the installed model reaches
  AudioTrack setup and the paced sink without the old
  `java.lang.IllegalStateException: host AudioTrack sink is unavailable or dead`
  / `speak failed` in `sila.log`.
- **TTS settings routes:** Sila's "set as system engine" button logs explicit
  `startActivity implicit action=android.settings.TTS_SETTINGS ... is not
  hosted` / `ACCESSIBILITY_SETTINGS` refusals and the app's three honest
  "No Activity found" route failures.
- **Packaged tarball, fresh unpack:** `pengudroid-fasttest-0.5.1.tar.xz`
  was extracted into an empty directory; packaged
  `bin/pengux --version` printed `pengux 0.5.1`, `docs/RELEASE-0.5.1.md` and
  `docs/evidence/tts-audio/` were present, and the packaged
  `scripts/pengux-live-run.sh` with `PENGUDROID_PROBE_TTS=direct` on Sila
  printed `tts: framework probe passed` through package-targeted bind +
  `speak` + paced null sink.

## Not fixed in 0.5.1 — honest limits

- The null sink is silent; hosts with `pw-cat`/`aplay` get real output, and
  hosts without them get correct liveness/backpressure only.
- `AudioRecord`/microphone capture, `MediaExtractor`, Codec2 software encoding,
  NNAPI, camera and real GPU are still not backed.
- TTS covers one hosted package and its declared `TTS_SERVICE`; other packages'
  engines, Settings/TTS-settings UI, engine metadata XML settings-activity
  resolution, and multi-engine ranking/fallback are not modeled.
- `ITextToSpeechSession` is passed as `null` (the engine's local
  `ITextToSpeechService.Stub` is used directly); session `disconnect`/
  `onDisconnected` delivery is not implemented.
- WebView (Chromium) software-GL init, Java-framework `SensorManager`,
  DocumentsUI/guest IME, single-window input dispatch and multi-layer popup
  capture remain open as documented in [LIMITATIONS.md](LIMITATIONS.md).
