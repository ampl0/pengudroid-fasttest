# Compatibility boundaries

## FastTest agent kit 0.5.2 — verified scope and open gaps

Verified live (headless, Android 17 / API 37 x86_64, Sila TTS x86_64 model
installed, Smooth v1.5.0) and in the unit/integration suites (444 tests, 0
failed): paced `AudioTrack` playback through a real host sink when
`pw-cat`/`aplay` exists, or a paced silent null sink when neither is installed
(no AudioTrack `native_start` failure, backpressure paces PCM); hosted TTS
manifest actions/categories; implicit `android.intent.action.TTS_SERVICE`
`queryIntentServices` with package filtering; `Settings.Secure.tts_default_synth`
set to the hosted engine; package-targeted implicit binds
(`bindService(Intent(TTS_SERVICE).setPackage(pkg))`); and framework
`android.speech.tts.TextToSpeech` connection through the `texttospeech`
manager's `createSession` to the hosted service (default engine, engine query,
voices, `speak`, Sila synthesis and paced playback). Details:
[RELEASE-0.5.2.md](RELEASE-0.5.2.md), [RELEASE-0.5.1.md](RELEASE-0.5.1.md),
`docs/evidence/tts-audio/`, and the 0.5.0 Unicode/window evidence in
[RELEASE-0.5.0.md](RELEASE-0.5.0.md). The F-Droid eSpeak NG 1.52.0 APK
(`com.reecedunn.espeak`, x86_64) is also verified end-to-end after the
`_ctype_` ABI fix (voice-data extraction, 133 voices, `speak`, paced playback);
before that fix its native `espeak_ng_SetVoiceByProperties` crashed on the
shim's `_ctype_` symbol type.

Still **not** backed, and therefore not claimed:

- **WebView (Chromium)** cannot initialize its software-GL renderer headless;
  WebView screens stay blank and may stall the app's render thread.
- **Java-framework `SensorManager`** is not wired; only the native NDK
  `ASensorManager_*` virtual sensors work.
- **Audio/media:** the null fallback sink is silent (liveness and pacing only);
  audible output still requires `pw-cat` or `aplay` on the host.
  `AudioRecord`/microphone capture, `MediaExtractor`, Codec2 software encoding
  and NNAPI are not backed by real hardware or a complete media stack; apps
  relying on them are unverified. There is no camera and no real GPU.
- **TTS scope is one hosted package and its declared TTS service.** System
  Settings/TTS settings activities and other packages' TTS engines are not
  hosted; `startActivity` for them is refused honestly as
  `START_INTENT_NOT_RESOLVED`. The framework `ITextToSpeechSession` argument is
  passed as `null` (synthesis uses the local service binder), so session
  `disconnect`/`onDisconnected` plumbing is not wired. Engine metadata XML
  settings-activity resolution, multi-engine ranking/fallback, and cross-app
  TTS clients are not modeled.
- **DocumentsUI / system file picker** and a **guest IME** are not emulated;
  synthetic input targets one window at a time.
- **Popup frame capture is single-layer:** the dump shows the popup surface on
  black rather than composited over the app window. The view tree is the ground
  truth for bounds and window order.

## Independent execution and optional ART are different profiles

The Pengu backend can execute DEX and host JNI without ART or Android framework
JARs. Its Android/Java API implementation is experimental and incomplete.
The independent AppImage excludes ART/framework provisioning. The normal ART
backend still requires those binaries, either as components or an explicit legacy
tree. Removing a physical `system.img` does not remove that backend's dependencies.
See [independent runtime](INDEPENDENT_RUNTIME.md).

## What the compatibility figure measures

[The generated index](compatibility/index.json) counts JNI table wiring and a fixed
foundation scenario checklist. Wired functions may be partial or no-ops; a passing
test covers only its named scenario. Missing calls from a game trace are a lower
bound. These counts are not a percentage of all Android APIs and do not predict
whether an arbitrary APK works.

## Independent VM gaps

- OS-backed Java workers and owned HandlerThread/Looper queues are implemented.
  Scheduler priorities, fair Semaphore scheduling, executors and full lifecycle
  teardown remain incomplete. Choreographer uses a software frame clock.
  See [tested threading contracts](DEXVM_THREADING.md).
- Reflection, class/field metadata, resources, View layout and framework services
  have large gaps. Some prototype builtins/defaults remain placeholders.
- Independent WebView/Chromium, Android network/TLS services and many application
  platform APIs are not implemented.
- Heap collection, reference lifetime, verification and complete
  exception behavior remain open. JNI UTF-16 roundtrips do not prove every
  `java.lang.String` operation preserves every edge case.
- Native calls now preserve typed arguments/returns and the JNI call families have
  real C varargs adapters. This does not establish complete JNI conformance.
- The normalized Xbox InputManager/device path is verified on the ART host.
  Independent DexVM still needs the corresponding device/UI dispatch integration.

Unimplemented methods and JNI slots are logged. `PENGUDROID_VM_STRICT=1` rejects
missing Java calls. The compatibility report starts when activity
launch returns and includes worker counts/errors. Bounded main-loop audits refresh
it periodically; a native hang still needs its trace log and thread diagnosis.

## Current application evidence

Genshin, BBR2 and NewPipe screenshots belong to the hosted ART compatibility path.
They must not be relabeled as independent DexVM results. Hardware, APK version and
account flow matter; historical gameplay is not a guarantee for later updates.

ZZZ 3.3.0 reaches native engine initialization without ART/framework on the Pengu
path, then blocks during incomplete worker/handler setup. Independent login,
responsive UI and gameplay are unverified. On the ART path the NVIDIA swapchain
allocation failure is fixed, but a transparent/blank SDK window remains unresolved.
Its content has not been established as a consent dialog; it must not be accepted
or discarded blindly. See [ZZZ handoff](ZZZ_HANDOFF.md).

BBR2 rendering artifacts reported by the user remain unresolved; adding a depth
buffer alone did not remove them. There is no new claim that they are fixed.

## Native support and host requirements

ARM64 translation still needs compatible native linker/libc/proxy support and host
C++ runtime support. That is independent of ART but is still a real dependency.
Missing or incompatible bridge setup produces an explicit error instead of
falling through to host `dlopen` for an ARM64 object.

The verified host target is x86_64 Linux with a Wayland compositor and working
GPU/audio drivers. Portable packaging supplies userspace libraries, not a kernel,
compositor or graphics kernel driver. Every Linux distribution/GPU and arbitrary
Android applications have not been verified. A host-process compatibility layer
also does not provide the isolation of a booted Android virtual machine.
