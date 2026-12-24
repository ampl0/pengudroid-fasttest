# AI-agent reproduction guide — rebuild the Enhanced PenguDroid run from scratch

Audience: an AI coding agent (or human) with a fresh Linux x86_64 container,
≥10 GB disk, internet, and **no phone/emulator/KVM/GPU**. Goal: reproduce this
repo's enhanced PenguDroid build, the `pengux` tooling, and the TinyHero
end-to-end evidence in [`evidence/tinyhero/`](evidence/tinyhero/). Follow in
order; stop and fix at the first failing step. Never `pkill -f <name>` from a
shell whose own text mentions that name — the shell kills itself.

## 0. Ground rules (learned the hard way, re-verified here)

1. **Cheapest first.** Byte-level questions (JNI symbols, manifest, dex count)
   are answered statically in ~133 ms — never by booting ART.
2. **Prove downstream.** A tap is proven when the *server health endpoint*
   answers and the button re-labels, not when an exit code is 0.
3. **Warm the stack once.** Snapshot the cached runtime; each relaunch must not
   re-download ~1.0 GB.
4. **Same-architecture ONLY.** This build is x86_64 ART. ARM APKs with native
   `.so`s need real hardware; TinyHero is pure Kotlin/Ktor so it runs.

## 1. Get the code and the runtime

```bash
git clone https://github.com/denizomer10/PenguDroid    # base fork, HEAD fc4bb63
cd PenguDroid
# apply the enhancement work (see §2 for the diff surface)
# rustup default stable (workspace pins 1.75+; we used 1.100)
rustc --version && cargo --version
# one-time: fetch the Android 17 x86_64 GSI runtime (cached in ~/.cache/pengudroid)
cargo run -p pengudroid-cli --bin pengudroid -- runtime --download || true
```

The runtime preparation writes a **legacy** `pengudroid-runtime.json`; the
compat fix in §2 is what lets this build boot it.

## 2. The enhancement surface (what to apply on the fork)

Everything is additive; all uncommitted.

| Piece | Where | What it does |
|---|---|---|
| `pengux` crate (15 tests) | `crates/pengux/*` | pure-Rust triage/shoot/device/cmd/MCP; zero SDK, zero ImageMagick |
| compat fix (+test) | `crates/pengudroid-cli/src/compat.rs` | boot legacy-prepared runtimes (`from_root_if_component`) |
| agent channel (+parser tests) | `crates/pengudroid-cli/src/agent_cmd.rs`, `apphost.rs`, `main.rs` | tail `PENGUDROID_AGENT_CMD`, ack to `PENGUDROID_AGENT_OUT` |
| virtual telephony (tests) | `crates/pengudroid-daemon/src/stubs.rs`, `crates/pengudroid-proto/src/lib.rs` | per-call `VirtualDevice::load()` from `device.profile` |
| harness + bench | `tools/pengux-live-run.sh`, `tools/pengux-bench.py` | staged live sessions; measured timings |
| MCP smoke | `tools/pengux-mcp-smoke.py`, `tools/tinyhero-guest-probe.py` | reproducible pass/fail suites |

Build and verify:

```bash
cargo build --release -p pengux -p pengudroid-daemon -p pengudroid-cli
cargo test -p pengux -p pengudroid-proto -p pengudroid-daemon -p pengudroid-cli
# (detached/e2e integration tests need the debug binaries once:
cargo build -p pengudroid-daemon -p pengudroid-cli && cargo test -p pengudroid-cli)
```

Verified suite (workspace): pengux 15, pengudroid-proto 12, pengudroid-daemon
71, pengudroid-cli 143 unit + 8 art_framework + 2 detached + 3 e2e + 2
native_e2e + 1 runtime_modules, pengudroid-device 5, pengudroid-dexvm 31,
pengudroid-elf 10. One environment-dependent exception: 8/9
`pengudroid-gleshim` tests pass; `create_context_and_swap_geometry` needs a
physical/hardware dmabuf export that headless llvmpipe with no display does not
provide (fails on this box with the upstream test; unrelated to these changes).

## 3. Prepare the TinyHero APK

```bash
git clone --depth 1 https://github.com/ampl0/tinyhero-chat
APK=tinyhero-chat/apk/TinyHero-v1.2.1.apk
sha256sum "$APK"   # expect 1701df9e…960fe, 5 703 644 B
# static triage first:
target/release/pengux triage --json "$APK"
```

WebView pre-requisites (from Ampl0/tinyhero-chat's android README — the lite
guest ships the provider but GSI extraction leaves it writable):

```bash
chmod 444 ~/.cache/pengudroid/runtime/android17-x86_64/system/product/app/webview/webview.apk
# append to the per-package <HOME>/.local/share/pengudroid/prefixes/app.tinyhero/pengudroid.env:
#   PENGUDROID_WEBVIEW=1  PENGUDROID_WEBVIEW_SINGLE_PROCESS=1
#   PENGUDROID_WEBVIEW_SOFTWARE=1  PENGUDROID_FRAMEWORK_LOOPER=1
```

## 4. Run a live session

```bash
tools/pengux-live-run.sh "$APK" /tmp/px-run
export PENGUDROID_AGENT_CMD=/tmp/px-run/agent.cmd PENGUDROID_AGENT_OUT=/tmp/px-run/agent.out
target/release/pengux cmd ping              # ok pong (agent alive)
target/release/pengux cmd probe verbose     # live view tree (agent ground truth)
```

Exercise the server (no hardcoded coordinates — `click_text` resolves the real
tap target: shortest exact label, screen coords, clickable-label skip):

```bash
target/release/pengux cmd click_text "Start server"      # apphost logs -> 360,670
curl -s http://127.0.0.1:8787/api/health                 # host-side 200
TINYHERO_PORT=8787 python3 tools/tinyhero-guest-probe.py # 11/11 guest-side
target/release/pengux shot --frame-dir /tmp/px-run/frames --out home.png
```

(If a label still has no clickable control, fall back to a coordinate `tap`.)

Settings + port change (fresh run of the current session):

```bash
target/release/pengux cmd probe >/dev/null                   # find "Settings" bounds
target/release/pengux cmd tap <settings-x> <settings-y>
target/release/pengux cmd tap 360 333                        # focus port field
target/release/pengux cmd key 29 down && target/release/pengux cmd key 29 up  # clear-ish
target/release/pengux cmd text 4444
target/release/pengux cmd tap 360 510                        # Save & restart
curl -s http://127.0.0.1:4444/api/health                     # now serving on 4444
```

## 5. MCP end-to-end

```bash
python3 tools/pengux-mcp-smoke.py /tmp/px-run "$APK"        # expect ALL MCP CHECKS PASSED
```

## 6. Virtual device (live telephony simulation)

```bash
export XDG_RUNTIME_DIR=/tmp/xdg-pengu     # daemon socket + profile live here
target/release/pengudroid telephony                                  # empty phone (default)
target/release/pengux device set --radio on --sim on --call ringing --network lte \
                                --data connected --imei 350000000000001 --meid A0000000000001 \
                                --device-id PENGUX-1
target/release/pengudroid telephony        # getCallState=1, network=13 (LTE), IMEI present — live
target/release/pengux device set --call offhook   # next getCallState=2, no daemon restart
target/release/pengux device set --reset   # back to the empty phone
```

## 7. Benchmark (reproduce the table)

```bash
python3 tools/pengux-bench.py "$APK" /tmp/px-bench
# expect ~2 s JVM, ~8.3 s to live agent-controlled frame, ping med ~15 ms
```

## 8. Doing it all again quickly

```bash
# snapshot the warm stack (runtime + prefix + binaries) with pd-warm.sh-style tarball,
# or rely on ~/.cache/pengudroid; then just:
tools/pengux-live-run.sh "$APK" /tmp/px-next && python3 tools/pengux-mcp-smoke.py /tmp/px-next "$APK"
rm -rf /tmp/pengudroid-art-*   # 393 MB/launch leak — always reap
```

## 9. Known walls (do not burn time here)

- **WebView ChatActivity** starts, loads Chromium, then `handleLaunchActivity`
  never returns under llvmpipe/SwiftShader (~minutes, 3 reproductions). The
  agent loop and server stay alive; the render thread is wedged. Not verifiable
  headless; real device only.
- **Games with dedicated GPU paths, Vulkan, CoD etc.** — no GPU/KVM here.
- **Mic, camera** — real device only.
- **Sensors** — shim returns an empty sensor list by design.
- **`pengux shot`** captures only the main GL surface (s0). For off-surface
  screens use `probe` (view tree).
