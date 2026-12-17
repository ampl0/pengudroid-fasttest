# Idea and process — why each part of the enhancement is shaped the way it is

A design-rationale companion to [`PROJECT-JOURNEY.md`](PROJECT-JOURNEY.md).
Each section states the constraint, the design decision, and the evidence that
kept it there. Rules of thumb from the reference docs (cleanvoice,
fast-test-kit) are marked.

---

## 1. The one idea: make the guest *agent-native*, not just *run-able*

PenguDroid already runs arbitrary APKs headless. The gap for "AI-agent
control" was not rendering — it was **observability + controllability**:

- an agent needs a **screen** (it has one: PPM frames);
- an agent needs **semantic UI** (the view tree — class, text, bounds, focus);
- an agent needs **verified** input (acknowledged taps/keys, not fire-and-forget);
- an agent needs **situational state** (is the phone radio on? what call state?).

So the enhancement is that control loop, stamped down the existing seams of
the codebase rather than bolted on top.

## 2. Static rung: why reinventing the ZIP/AXML parser

The kit's rule #1 is *"static first: a boot to answer a byte-level question is
waste"*. But `pd-doctor.sh` shells out to the AppImage and to `aapt`. That is
530 MB + a couple of seconds for what is fundamentally *reading bytes out of a
ZIP*. `pengux triage` re-implements just enough of ZIP central-directory +
cooked AXML (a pure-Rust ~300-line parser) to answer the questions an agent
actually asks (package, version, dex count, class count, native libs,
activities/permissions, **webview/kotlin/debuggable hints**) in **~133 ms** and
**zero dependencies beyond the workspace**. For the kit comparison, the static
rung shrank from `pd-doctor.sh` ≈ 0.8 s behind a 446 MB AppImage to a 4 MB
binary that *is* the tool.

## 3. The screen: PPM to PNG by hand

`libpengudroid_gleshim` already dumps a PPM frame per swap. Agents want PNG —
both for humans and for image models — but installing ImageMagick into a fresh
CI container costs seconds-to-minutes (the kit paid 103.8 s in `apt`). The
flate machinery already exists in the workspace (`miniz_oxide`), so
`pengux shot` is a `write file` -> `deflate scanline-filtered RGB` encoder,
~150 lines, no new crate. Screenshots are the one thing the agent *sees*; make
them dependency-free.

## 4. Input: a command file, not a socket, not an API

Options considered for the live channel:

| Approach | Verdict |
|---|---|
| Reuse `PENGUDROID_SYNTH_CLICK` once-at-boot hooks | one action per relaunch — useless for driving a session |
| New Binder/UNIX-socket IPC host↔guest | strongest, but touches scheduler, sockets crate, and complicates the guest's single-thread story |
| **Append-only command file + ack file** | **chosen** |

A file-watch pump is trivial to make re-entrant with the existing input loop
(one `read` per pass), needs no new kernel objects, is debuggable with `cat`,
and survives process death (commands still parse; acks reveal the gap). The
wire format is one line per command with an optional correlation id and a
matching `ack <id> ok|error|notfound <detail>`; `pengux cmd` just generates an
id and waits for its ack. `volume of work`: a full tap is ack'd in ~94 ms.

Two kinds of ops fall out of the parser naturally:

- **Replay ops** (`touch down/wait/move/up`, `key down/up`, `text` with the
  US-physical shift table) — compile to timed operations so the *synchronous,
  unit-testable* parser is the only untested-risk surface.
- **Inspect ops** (`probe`, `click_text`) — run against the live JNI view tree
  (`WindowManagerGlobal.mViews`), so `probe` dumps semantics and `click_text`
  resolves a label to a tap. They self-ack with richer detail.

The view tree is the agent's **ground truth** for screens that do not render on
the main GL surface (dialogs, WebView) — see rules in the journey doc.

## 5. Virtual device: state as a file, re-read per transaction

Telephony call simulation must be *observable and mutable* at any time; a
daemon-management command API would add restart semantics and a protocol.
Instead the daemon stub's `telephony_transact_with(code, data, dev)`:

- resolves a `VirtualDevice::load()` from
  `pengudroid_proto::device_profile_path()` on **every** transaction,
- so `pengux device set --call offhook` (writes `call_state = offhook` to
  `device.profile`) is visible to the **next** `getCallState` — proven live
  (`getCallState` 0→1→2, `getNetworkTypeForSubscriber` 0→13 LTE,
  `getPrimaryImei` — without restarting the daemon).
- and default construction is a truthful **empty phone** (`radio off`, no ICC,
  `null` IMEI) — we simulate what the agent asks for, never fabricate what it
  doesn't.

`device.profile` lives under `$XDG_RUNTIME_DIR` (rootless, no fwrites to
`$HOME`), and is deliberately a trivial key-value file an agent can read or
tweak by hand, or via `pengux`/MCP.

## 6. Booting fast: the numbers that drove the shape

`tools/pengux-bench.py` measures (t0 = harness invocation):

- 2.1 s to `JNI_CreateJavaVM`, 7.7 s to `MainActivity` resuming,
  **8.3 s to a live, agent-controlled, framable session**.
- No KVM, no GPU, `llvmpipe`/SwiftShader rendering.

Why is it fast where a naive emulator is minutes? It is an **ART-native
compatibility layer person-in-the-loop**: no guest kernel, no QEMU, the
"device" is a host process. So the boot cost is ART init + one app + the
shim-lib prepare (902 libs, warmed by the cached runtime snapshot). That is the
same trick the kit's `pd-warm.sh` uses; we just never lose it inside a bigger
wrapper.

## 7. The compat bug: a design dimension you only find by running

`disabled_changes()` in `pengudroid-cli` did:

```rust
if root.join(DESCRIPTOR).is_file() {
    let runtime = Runtime::load(&root.join(DESCRIPTOR))?;  // legacy format -> Err
    ...
}
```

The legacy **runtime-preparation tool** writes a provenance JSON under the same
`pengudroid-runtime.json` filename; `Runtime::load` demands the component
schema, so a runtime prepared by the old tool makes the **new** binary refuse
to bind → ART never enters its main loop. `Runtime::from_root_if_component()`
already special-cased the legacy format (`Ok(None)`); `disabled_changes` now
routes through it and falls back to the directory scan. That fix is why the
exact same cached runtime finally boots under this build — a concrete reminder
that *"prepare once, run many"* requires version-proofing the descriptor, not
just caching it.

## 8. What we deliberately did *not* build

- **No fake sensors.** `ASensorManager_*` stays a stub; an agent should never
  trust accelerometer data that isn't there.
- **No Daemon push API.** Reading a file per call is the smallest thing that
  satisfies "live mutable state" and stays testable (71 daemon tests pass).
- **No guest internet control plane** beyond the existing apphost loop — the
  file channel is already enough for the measured workload.
