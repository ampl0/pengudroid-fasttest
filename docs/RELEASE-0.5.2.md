# PenguDroid FastTest 0.5.2 — Bionic `_ctype_` ABI fix; F-Droid eSpeak NG verified

Testing the F-Droid eSpeak NG TTS engine (`com.reecedunn.espeak` 1.52.0, x86_64)
found a native ABI defect in the shim's `_ctype_` export. Bionic declares
`extern const char* _ctype_` — the data symbol is a pointer to the 257-byte
classification table. The shim exported the table bytes directly, so native
Bionic code that dereferenced the symbol read the first flags as a pointer and
crashed. In eSpeak NG this reproduced as:

```text
Fatal signal 11 (SIGSEGV), code 128 (SI_KERNEL) fault addr (nil)
#02 ... libttsespeak.so (espeak_ng_SetVoiceByProperties+89)
```

`rax` was `0x2020202020202000` (ctype space flags), confirming the misread.

## Fix

- `crates/pengudroid-shim/src/lib.rs`: the table is now an internal
  `CTYPE_TABLE`, and the exported `_ctype_` symbol is a pointer to it
  (`pub static _ctype_: &u8 = &CTYPE_TABLE[0]`). The existing table values and
  Bionic flag bits are unchanged.
- The unit test now checks that the exported symbol dereferences to the table
  before checking flags.

## Verified on F-Droid eSpeak NG

APK: `com.reecedunn.espeak_22.apk` from
`https://f-droid.org/repo/com.reecedunn.espeak_22.apk` (version 1.52.0, 10 MB,
includes `lib/x86_64/libttsespeak.so`).

- **Voice data extraction:** launching the app's `DownloadVoiceData` activity
  (`pengudroid launch ... --component com.reecedunn.espeak.DownloadVoiceData`)
  extracted the bundled `espeak-ng-data` (including `fa_dict`) into
  `device_protected/app_voices/` and finished cleanly. Evidence:
  `docs/evidence/tts-audio/espeak-ng-voice-extract.txt`.
- **System `TextToSpeech` manager path** (`PENGUDROID_PROBE_TTS=1`):
  `hosted TTS service com.reecedunn.espeak/com.reecedunn.espeak.TtsService`,
  `default TTS engine set to com.reecedunn.espeak`; `queryIntentServices`
  action reply; `defaultEngine = Some("com.reecedunn.espeak")`,
  `getEngines count = Some(1)`; `createSession` → hosted `onBind` →
  `onConnected`; `TextToSpeech connection established = true`;
  **`getVoices count = Some(133)`**; `speak result = Some(0)`; AudioTrack setup
  22050 Hz mono + `audio: no pw-cat/aplay on host; using paced silent null sink
  (22050 Hz, 1 ch)`; `isSpeaking` true→false; `tts: framework probe passed`.
  Evidence: `docs/evidence/tts-audio/espeak-ng-system-probe.txt`.
- **Direct package-targeted bind path** (`PENGUDROID_PROBE_TTS=direct
  PENGUDROID_PROBE_TTS_ENGINE=com.reecedunn.espeak`):
  `service request: bind com.reecedunn.espeak/com.reecedunn.espeak.TtsService`,
  `Intent { act=android.intent.action.TTS_SERVICE xflg=0x4
  pkg=com.reecedunn.espeak }`, one pending binding connected, same 133 voices /
  speak 0 / AudioTrack + paced null sink, `tts: framework probe passed`.
  Evidence: `docs/evidence/tts-audio/espeak-ng-direct-bind-probe.txt`.
- **No regression on Sila TTS**: the 0.5.1 Sila system-manager/direct probes
  remain the prior evidence; the `_ctype_` change only changes the symbol's
  pointer indirection.

## Documentation and footprint

- Test matrix, live probes, F-Droid engine results and evidence index:
  `docs/TESTING.md` (also added to the package docs list in `make-release.sh`).
- Footprint measured for this tree: kit tarball **4,547,912 bytes (4.34 MiB)**
  download / **10,414,035 bytes (9.93 MiB)** unpacked; runtime GSI archive
  **1,022,217,967 bytes (975 MiB / 1.02 GB)** download; prepared runtime
  **2,703,148,700 bytes (2.52 GiB)** on disk (~3.47 GiB cache with archive);
  ~341 MiB per-launch temp copies; provisioning checks **12 GiB free**.
- RAM: ART `-Xmx512m` per guest; measured eSpeak NG live guest peak
  **277,740 KiB (~271 MiB)** `VmHWM` (+ launcher/daemon ≈ ~49 MiB), so
  **2 GiB RAM minimum** recommended and **4 GiB comfortable**.

## Tests

- `pengudroid-shim --lib`: **182 passed, 0 failed**, including the updated
  `_ctype_` pointer/table test.
- Cargo build of the five release artifacts and packaged-tarball checks pass.

## Still open

Same scope limits as 0.5.1: silent fallback sink when neither `pw-cat` nor
`aplay` is installed; `AudioRecord`/mic, MediaExtractor, Codec2 software
encoding, NNAPI, camera/GPU, WebView, Java SensorManager and DocumentsUI/IME
are unbacked; TTS is limited to the hosted package/service with a `null`
ITextToSpeechSession session object and no Settings UI or cross-package
engines. See [LIMITATIONS.md](LIMITATIONS.md).
