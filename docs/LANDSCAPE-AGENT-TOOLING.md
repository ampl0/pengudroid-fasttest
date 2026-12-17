# Landscape — PenguDroid in the Android-compat / agent-automation ecosystem

Orientation for anyone (especially an AI agent) deciding which tool to reach
for. The comparison facts about the *other* projects come from an external
research note (the `some res.bin` analysis) and the cited projects' own
READMEs/FAQs — they are **their claims**, not measurements we reproduced. Our
own column is measured in this container (`evidence/tinyhero/benchmark.txt`).

## The field (short)

| Project | Approach | Status | Strong point |
|---|---|---|---|
| **Waydroid** | LXC container running a full LineageOS on the host kernel | mature | highest compatibility; needs binder + LXC |
| **Drion** | Wine-like sandbox process, no guest kernel | early | fastest startup claims (Mindustry 0.77 s vs Waydroid 1.26 s), `strace/perf/seccomp/eBPF` instrumentation |
| **ReDroid** | full Android in a container for Docker/CI/cloud | stable-ish | cloud/CI use |
| **RustyDroid** | Rust, no guest OS, agent-first by design | early | **MCP server (52 tools)**, `observe` without screenshots, `tap_text`, shared `rustydroid://screen`, live viewer overlay |
| **agent-android-mcp** | pure-Rust CLI + MCP over ADB | small | real devices via ADB |
| **DroidPath** | Rust + Tauri + Kotlin Shadow-DOM MCP | early | webview-driven automation |
| **PenguDroid (this fork)** | ART-native compatibility layer, no kernel/VM/container | experimental | headless + agent-native channel, ~8 s boot, measured |

## The agent feature that actually matters (their words → our implementation)

RustyDroid's pitch for agents is: *“observe without screenshots (text,
buttons, icons as data), `tap_text` (tap by label), an MCP server, zero-import
JSON-RPC, a live viewer overlay.”*

We hit each one through a different, already-running door:

| Agent capability | RustyDroid | Enhanced PenguDroid (this fork) |
|---|---|---|
| UI as data, no screenshot | `observe` | `pengux cmd probe` / MCP `ui_dump` — live view tree (class, text, bounds, focus) in ~12 ms |
| Tap by label | `tap_text` | `pengux cmd click_text` / MCP `click_text` — resolves the *real target* (shortest exact label, screen coords, clickable-label skip) |
| Server protocol | JSON-RPC 2.0 (MCP) | MCP **stdio**, 13 tools (`apk_triage`, `device_state/device_set`, `screenshot`, `tap/longpress/swipe/key/back/text`, `click_text`, `ui_dump`, `wait`) |
| Screenshot to the model | live viewer / screen resource | `screenshot` returns a true PNG **image block** over MCP; `pengux shot` in-process PPM→PNG |
| Live viewer overlay with tap-targets | yes (browser overlay) | not built — the `probe` view-tree + coords is the headless substitute |
| Input | synthetic taps | live ack-guaranteed channel (tap → ack in ~94 ms; ping in ~15 ms), works while the app runs |
| Simulated device (calls/radio/IMEI/network) | no | **live-mutable** via `device.profile` re-read per telephony call |

## Measured ground (ours, honest)

| | Drion claim | Waydroid claim | This fork (measured) |
|---|---|---|---|
| App start → window | 0.77–1.19 s (their games/apps) | 0.96–1.33 s | TinyHero cold boot → live agent-controlled frame **8.3 s** (incl. ART init + shim prep, on 2 vCPU llvmpipe headless) |
| Compatibility | partial | highest | Kotlin/Ktor + View + WebView-app runs; GPU/CoD paths unverified headless |
| Agent control | instrumentation-oriented | none built-in | first-class (MCP + live channel) |

Our 8.3 s is not a smaller number than Drion's sub-second app-start claims,
and we don't claim it is: Drion avoids booting a compatibility runtime per app,
we boot ART once per launch (then frames flow at ~60 ms). What *is* ours is the
combination measured here: **static triage in 133 ms, no runtime; an 8.3 s to a
live, agent-controlled, framable session; millisecond agent round-trips; and a
virtual phone you can mutate while the app is running** — all without KVM,
GPU, or a device, in a Rust workspace with ~200 passing tests.

## Positioning (plain text)

- **Daily-driver compatibility**: Waydroid.
- **Fastest per-app start, instrumentation**: Drion.
- **Agent-native by design with the most tools**: RustyDroid.
- **This fork**: the *fast-test-kit* path made agent-native — the gap we
  intentionally filled is headless control + observability on the
  no-VM/no-KVM PenguDroid engine, with every number measured, not claimed.
