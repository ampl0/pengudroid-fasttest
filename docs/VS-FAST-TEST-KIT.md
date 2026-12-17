# Enhanced PenguDroid vs pengudroid-fast-test-kit — head to head

Side-by-side of the same job ("does this APK work, and can an agent drive it,
headless, no KVM") measured on the same class of machine: headless Linux
container, 2 vCPU, no GPU, llvmpipe.

## The job

| | `pengudroid-fast-test-kit` | Enhanced PenguDroid (`pengux` + agent channel) |
|---|---|---|
| Static "can it run?" | `pd-doctor.sh` ≈ 0.8 s warm (shells into the 446 MB AppImage) + `pd-jni-check.sh` < 1 s | **`pengux triage` ≈ 133–136 ms** (standalone 4 MB binary, no runtime) |
| Warm stack | `pd-warm.sh save/load` (tarball) | cached `~/.cache/pengudroid` runtime + staged release binaries |
| Boot → first renderable frame | `pd-fast.sh` **≈ 32 s** (sway → launch → first frame → OCR); ≈ 84 s cold-to-screenshot | **≈ 8.3 s** from harness invocation to a live, agent-controlled frame (`tools/pengux-bench.py`) |
| Screenshots | `grim`/ImageMagick + OCR pipeline | `pengux shot` — built-in PPM→PNG, ~instant, no extra deps |
| Tapping | `pd-click.sh` (once-per-launch `PENGUDROID_SYNTH_CLICK`) | **live** agent channel: `tap/longpress/swipe/key/text/click_text` any time, each ack-guaranteed |
| Multi-screen flows | driven by writing app prefs + relaunch (state-not-taps) | state-not-taps *plus* live navigation (Settings → port change → back in one session, no relaunch) |
| Observation | frame OCR | **view tree dump** (`probe`, ~12 ms) — works even for non-main-surface screens |
| AI-agent surface | shell scripts for a human/AI to run | **MCP stdio server** (13 tools) + `pengux` CLI; screenshot comes back as a PNG image block |
| Device state | real device only | simulated telephony **live-mutable** (radio/SIM/call state/IMEI/network), sensors honestly stubbed |
| Reap the 393 MB/launch leak | `pd-fast.sh` does it | `pengux-live-run.sh` reaps `/tmp/pengudroid-art-*` per run |

## Verbatim kit timings (from its README/docs, not us)

| Step | Measured (kit) |
|---|---|
| AppImage download | 28 s |
| Runtime download | 24 s |
| `pd-doctor.sh` | 0.8 s warm / ~26 s cold-path |
| `pd-fast.sh` (1 tab) | 32 s |
| Cold → first screenshot | ≈ 84 s |
| per extra tab | ≈ 29 s (kill+relaunch) |
| total naive first run | 192.8 s (3m13s) |

## Verbatim our timings (from `tools/pengux-bench.py`)

| Step | Measured (enhanced) |
|---|---|
| `pengux triage` (median of 5) | 133–136 ms |
| harness → `JNI_CreateJavaVM` | 2.1 s |
| → `MainActivity` resumed | 7.7 s |
| → agent listening / first frame / first ping ack | ≈ 7.9 / 8.3 / 8.3 s |
| agent ping round-trip (30×) | med 15.5 ms (11.8–23.2) |
| MCP screenshot (PNG block) | instant, 720×1280 |
| guest API probe (11 checks) | 11/11 ×3 |

## What changed the shape

1. **Static rung became the product.** The kit's `pd-doctor.sh` proves the
   *AppImage* can be downloaded; `pengux triage` is a tiny pure-Rust binary
   that answers the agent's actual questions in 133 ms and ships in the repo.
2. **Boot is a compatibility-layer boot, not a widget boot.** Both approaches
   run ART natively; the kit pays ~32 s inside `pd-fast.sh` for sway +
   launch + OCR orchestration, we pay ~8 s for the same outcome because the
   launch path is one script and the PNG/OCR steps are in-process.
3. **Control vs. orchestration.** The kit treats each action as a fresh launch
   or a once-boot hook; the agent channel treats the app as a persistent,
   ack-verified surface. That is the whole "AI-agent control" difference.
4. **Sunshine test:** framework view soundboards like TinyHero's Settings
   screen are a *single live session* for us (tap → type → save → verify →
   back) versus write-prefs-and-relaunch for the kit.

## Where the kit still wins

- Mature, battle-tested operationally (worked example, bisecting `pd-*,`
  deps-bisect, `pd-doctor` verdicts) — our harness is a thin layer over the
  same daemon and inherits its behavior.
- State-driven flows via pref files are sometimes *more robust* than taps when
  the app relayouts (TinyHero's "Stop server" card vs text-bounds mismatch).
- Sensor/mic/camera honesty: neither can fake what a device actually does.

The honest summary: the kit is the target we want to stay **at least as fast
as**; the enhancement's delta is (a) static triage in-process, (b) a live,
ack-guaranteed control channel, (c) simulated device state you can mutate while
running, and (d) an MCP surface for agents — with every number above measured,
not estimated.
