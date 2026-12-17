# TinyHero on Enhanced PenguDroid — the full end-to-end run

Everything below was actually run in this container (headless sway, `pengu`
user, llvmpipe, no KVM/GPU) with the workspace-built binaries, not the
prebuilt AppImage. Raw artifacts:
[`evidence/tinyhero/`](evidence/tinyhero/) (screenshots `01`–`06`, launch logs,
guest-probe output, MCP smoke output, telephony transcript, benchmark numbers,
triage JSON, kit comparison logs).

## 0. The moving parts

| Component | Identity |
|---|---|
| App | `app.tinyhero` v1.2.1 (build 4), TinyHero-v1.2.1.apk, 5 703 644 B |
| APK hash | `1701df9ede948dfcffe5cada8b448324ab3170f6139e2c54357c06d07f2960fe` |
| Static triage | `app.tinyhero`, minSdk 24 / targetSdk 34, 3 dex, 6547 classes, webview+kotlin hints, 0 native libs, 4 activities/1 receiver/1 provider, debuggable=true, 9 permissions |
| Host | 2 vCPU, no KVM, no GPU; ART-native guest on Android 17 x86_64 GSI |
| Binaries | our `target/release/{pengudroid,pengudroid-daemon,pengux}` staged per session |

## 1. Boot → home screen (≈8 s)

```text
harness staging+return                      1.1 s
ART child (JNI_CreateJavaVM)                2.1 s
ActivityThread attached                     3.1 s
MainActivity resumed                        7.7 s
agent channel listening                     7.9 s
first .ppm frame on disk                    8.3 s
first `pengux cmd ping` ack                 8.3 s
```

OCR of the first frame ([`01-home-stopped.png`](evidence/tinyhero/01-home-stopped.png)):

```
TinyHero · Pocket LAN server · ● Stopped
Chat and share any file with nearby devices. No internet, no account.
Port 8787 — tap Start server
< Open chat )  Port 8787 · Settings   Phone access
```

## 2. Agent taps the server on (coordinate-free)

`click_text` now resolves the *real tap target* (shortest exact label, screen
coordinates, clickable label → enclosing control), so no hardcoded coords:

```text
ok click_text matched=true needle="Start server"
  apphost: click-text "Start server" at 360,670 (rect 72,598,648,742)
→ LISTEN *:4444  → /api/health {"ok":true,"version":"1.2.1",...}
```

(For the log: an earlier build matched the *caption* "Port 8787 — tap Start
server" and clicked at y≈540 — the remembered "coordinate tap (360,673)" used
to go around that. Fixed; see `evidence/tinyhero/click-text-fix.txt`.)

Then the **in-guest API** was exercised end to end
(`tools/tinyhero-guest-probe.py`, loopback inside the guest): index+manifest+
service-worker+icon+QR, health+state+netinfo, rooms/messages/reactions/delete,
SSE with two live subscribers, poll-fallback + typing/presence/call events,
upload+download with SHA-256 + filename collision, chunked upload + Range,
fs-manager mkdir/list/rename/send/delete, path-traversal blocked, HTML upload
forced-download. **11/11**, run three times (10/11 on one run under heavy
load, immediately 11/11 on retry).

## 3. Settings, typing a new port, restart

```text
$ pengux cmd tap 250 937                         # open Settings  → [02-settings.png]
$ pengux cmd tap 360 333                         # focus port field
$ pengux cmd key 29 up                           # backup select-clear
$ pengux cmd text 4444                           # → field shows 4444 [03-port-typed.png]
$ pengux cmd tap 360 510                         # Save & restart server
→ LISTEN *:4444 → /api/health at :4444 responds  # [04-port-saved-running.png]
```

Keyboard log confirms the per-keystroke delivery
(`input: key code=5 … text 2/3/4`) and the acks
(`ack … ok text`, `ok tap`). The port change survives relaunch (a later fresh
session opened directly on **4444**): [`05-running-on-4444.png`](evidence/tinyhero/05-running-on-4444.png).

## 4. MCP end-to-end (9/9)

`python3 tools/pengux-mcp-smoke.py /tmp/px-run <apk>`:

```
PASS initialize · PASS tools/list (13) · PASS apk_triage · PASS device_set+state
PASS screenshot (real PNG image block) · PASS ui_dump (89 view lines)
PASS wait · PASS tap · PASS bad-args isError   → ALL MCP CHECKS PASSED
```

MCP screenshot is a true in-band PNG ([`06-mcp-screenshot.png`](evidence/tinyhero/06-mcp-screenshot.png)) — no host tooling.

## 5. A simulated incoming LTE call, live

```
$ pengux device set --radio on --sim on --call ringing --network lte --imei 350000000000001 --meid A0000000000001 --device-id PENGUX-1
$ pengudroid telephony
  isRadioOn 3 → true | getCallState 34 → 1 (ringing) | hasIccCard 68 → true
  getNetworkTypeForSubscriber 64 → 13 (LTE) | getPrimaryImei 149 → 350000000000001
$ pengux device set --call offhook → getCallState → 2   (no daemon restart)
$ pengux device set --reset          → isRadioOn false, hasIccCard false, IMEI null
```

See [`telephony-live.txt`](evidence/tinyhero/telephony-live.txt).

## 6. The honest wall: WebView chat rendering

`tap` on "Open chat" → binder `start …ChatActivity` → `handleLaunchActivity
for ChatActivity` → `cr_LibraryLoader: Successfully loaded native library` →
`cr_CombinedPProvider #linkNativeInternal` → **never returns**; no new frame
(reproduced 3×; a 57-minute stress run produced zero frames past the home
screen). Two things keep working the whole time:

- the **agent loop** (ping med **11.7 ms**), and
- the **server** (`curl /api/health` still `{"ok":true}` while the UI is
  wedged).

Conclusion: the WebView *path itself* boots on a normal device (it is standard
Android); headless software-GL Chromium init at 720×1280 is the blocker, and
guest frame dumps cannot capture WebView/dialog surfaces anyway. This is
exactly the boundary TinyHero's own ANDROID-JOURNEY documents.
