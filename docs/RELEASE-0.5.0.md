# PenguDroid FastTest 0.5.0 — Unicode input, real window geometry

0.5.0 fixes the two remaining ways an agent could be misled while testing an
APK locally: `text` only sent US-layout key events (so non-ASCII input was
rejected), and elevated windows — dialogs, popups — were drawn with a 64 px
surface inset that pushed and clipped their content inside the 720×1280
surface. Both fixes are verified in a live Smooth v1.5.0 session and shipped in
the package.

## Changes

- **Unicode `text` through `InputConnection` on the main thread.**
  `pengux cmd text` now parses to `Op::Text`; the apphost hands the commit to
  the thread that owns the main Looper (`schedule_main_task` / `drain_main_tasks`,
  wired into `loop_forever` and the activity waker), finds the focused view via
  `ViewRootImpl.mView.findFocus()`, creates its `InputConnection` and calls
  `commitText(CharSequence, 1)`. JNI strings are created with `NewString`
  (UTF-16, slot 163) instead of modified-UTF-8 `NewStringUTF`. If the focused
  view exposes no `InputConnection` (or the commit fails), printable ASCII
  still falls back to US-layout physical key events (`ascii_text_ops`);
  non-ASCII fails with a clear error.
- **`commit_text` walks `WindowManagerGlobal.mRoots`, not `mViews`.**
  `mViews` holds decor Views with no window attributes; using it caused
  `no focusable window root`. `mRoots` holds the `ViewRootImpl` objects.
- **Surface-insets fix for elevated windows.** Before a window is traversed,
  `clear_surface_insets` zeroes `LayoutParams.surfaceInsets`, sets
  `hasManualSurfaceInsets = true`, clears `preservePreviousSurfaceInsets`,
  and sets `mNeedsRendererSetup` / `mForceNextWindowRelayout`. Android derives
  surface insets from decor elevation (`ceil(z*2)` px per side, 64 px total
  here); without the fix the framework asked BLAST for 848×1408 on a
  720×1280 host surface and translated content by the inset. With it, BLAST
  updates stay 720×1280 and dialog/popup frames are aligned and unclipped.
- **App-agnostic MCP smoke** (`tools/pengux-mcp-smoke.py`): `apk_triage` is
  cross-checked against `pengux triage <apk> --json`, and `ui_dump` accepts any
  live window root instead of requiring TinyHero. Verified 9/9 on both TinyHero
  and Smooth; serverInfo reports `pengux 0.5.0`, 13 tools.
- Version bumped to `0.5.0` across workspace, CI default, packaging scripts,
  README, skill (`docs/agent-skill.md`, `.opencode/skills/pengux/SKILL.md`) and
  release docs.

## Verified (headless, 2026-12-24)

Environment: 2 vCPU headless container, no KVM/GPU, pinned Android 17 / API 37
x86_64 runtime provisioned at `/home/pengu/.cache/pengudroid/runtime/android17-x86_64`,
unprivileged user `pengu`.

- **Build + tests:** all five release artifacts built; CI test selection passes —
  438 tests, 0 failed (`pengux`, `pengudroid-proto`, `pengudroid-daemon`,
  `pengudroid-cli` with the single KMS-dependent gleshim test skipped, plus
  `pengudroid-shim --lib` 179/179).
- **Live Smooth v1.5.0 x86_64** (`tools/pengux-live-run.sh`, release APK):
  - `click_text "Settings"` → swiped to the custom-preset section →
    `click_text "New custom preset"` opened the AlertDialog as window root 1.
    Log: `window root 1 (type 2)` attached; `[blast] update 720x1280`; probe
    root 1 `FrameLayout` bounds `[32,32] 656x1216`; buttons `CANCEL` / `SAVE`
    at the bottom, fully visible in the 720×1280 frame. Screenshot:
    `docs/evidence/kit-0.5.0/dialog-720x1280.png`.
  - Tapped the "Preset name" editor (dialog-local `[48,298] 560x92`, screen
    `360,375`) and ran `text "سلام دنیا ۱۲۳ Cool 480p"` →
    `ok text committed 23 char(s)`; log: `apphost: text committed 23 char(s)
    via InputConnection`; probe shows `text: سلام دنیا ۱۲۳ Cool 480p`.
  - Second commit (after tapping "Custom size"): `text "720p – 480p، 24fps"` →
    `ok text committed 18 char(s)`; probe shows the Arabic comma, en dash and
    Latin text; no `CalledFromWrongThreadException` in the log. Screenshot
    with both fields, updated spinner and correct dialog margins:
    `docs/evidence/kit-0.5.0/unicode-text-and-spinner-720x1280.png`.
  - Spinner: tapped "Original" → `window root 2 (type 1002)` added and given a
    surface, `[blast] update 720x1280`; popup decor bounds `[0,0] 464x480` with
    five `CheckedTextView` rows. Captured popup layer:
    `docs/evidence/kit-0.5.0/spinner-popup-464x480.png` (the popup's own
    surface on a black backdrop — the host frame capture does not composite
    layers). `click_text "720p (1280px)"` dismissed the popup
    (`input: root 2 skipped`), and the dialog probe then showed the Spinner's
    text as `720p (1280px)`.
  - MCP stdio smoke: 9/9 PASS, `serverInfo={'name': 'pengux', 'version':
    '0.5.0'}`, 13 tools, triage `package=app.smooth version=1.5.0
    classes=68`, live `ui_dump` 316 lines. Log:
    `docs/evidence/kit-0.5.0/mcp-smoke-smooth.txt`.
- Raw log excerpt for the above:
  `docs/evidence/kit-0.5.0/smooth-live-log-excerpt.txt`.
- **Packaged tarball, fresh unpack:** `pengudroid-fasttest-0.5.0.tar.xz` was
  extracted into an empty directory; `scripts/pengux-setup.sh` re-detected the
  cached runtime and printed `pengux 0.5.0`; the packaged
  `scripts/pengux-mcp-smoke.py` passed 9/9 on Smooth; a packaged
  `scripts/pengux-live-run.sh` session plus packaged `bin/pengux cmd` drove
  `click_text Settings` → swipe → `click_text "New custom preset"` → tap →
  `text "سلام ۱۲۳ test"` → `ok text committed 13 char(s)`, and the log
  confirmed `text committed 13 char(s) via InputConnection`.

## Not fixed in 0.5.0 — honest limits

- **WebView (Chromium)** still cannot initialize its software-GL renderer
  headless; WebView-based screens stay blank and may stall the app's own
  render thread. The agent channel keeps working.
- **Java-framework `SensorManager`** is not wired; only the native NDK
  `ASensorManager_*` virtual sensors are implemented (11 sensors, live-mutable).
- **Audio/media accelerators are not backed by real hardware or a full media
  stack.** `AudioTrack`/`AudioRecord`, microphone capture, `MediaExtractor`,
  software Codec2 encoding and NNAPI have not been verified; apps depending on
  them are unproven or will fail. No camera, no real GPU.
- **Popup capture is single-layer.** The frame dump shows the popup's own
  surface over black rather than compositing it over the app window. The view
  tree remains ground truth for window order and bounds.
- **Input dispatch targets one window at a time** and does not emulate a system
  IME or system-wide focus; `text` relies on a focused editable view.
- Large compatibility gaps listed in [LIMITATIONS.md](LIMITATIONS.md) remain
  open: independent DexVM gaps, ARM64 bridge requirements, WebView, media
  hardware and unverified apps.
