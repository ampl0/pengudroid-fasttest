#!/usr/bin/env python3
"""Measured benchmark: launch + agent round-trips + static triage.

Usage: python3 tools/pengux-bench.py <apk> <session-dir> [--keep]
Wall-clock from invoking the harness (t0) through milestones and round-trips.
"""
import argparse
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
HARNESS = os.path.join(HERE, "pengux-live-run.sh")
# Packages carry the binary in bin/ beside scripts/; a checkout has it in
# target/release. PENGUX_BIN or PENGUDROID_TARGET_DIR always win.
_env = os.environ.get("PENGUX_BIN") or os.environ.get("PENGUDROID_TARGET_DIR")
if _env:
    CANDIDATES = [os.path.join(_env, "pengux") if os.path.isdir(_env) else _env]
else:
    CANDIDATES = [
        os.path.join(ROOT, "bin", "pengux"),
        os.path.join(ROOT, "target", "release", "pengux"),
    ]
PENGUX = next((c for c in CANDIDATES if os.path.exists(c)), CANDIDATES[0])

T0 = [0.0]


def now_ms():
    return time.monotonic_ns() / 1e6


def log_has(path, pattern):
    try:
        with open(path, errors="replace") as f:
            return bool(re.search(pattern, f.read()))
    except FileNotFoundError:
        return False


def art_frame(path):
    try:
        return log_has(path, r"\[gleshim\] wrote .*frame\.ppm")
    except Exception:
        return False


def wait_for(fn, timeout=180.0, step=0.05):
    """Return (elapsed_ms_from_t0, matched) or (None, False) on timeout."""
    deadline = now_ms() + timeout * 1000
    while now_ms() < deadline:
        if fn():
            return now_ms() - T0[0], True
        time.sleep(step)
    return None, False


def run_client(cmd, env):
    t0 = time.monotonic_ns()
    subprocess.run([PENGUX, "cmd", *cmd], capture_output=True, env=env)
    return (time.monotonic_ns() - t0) / 1e6


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("apk")
    ap.add_argument("session")
    ap.add_argument("--keep", action="store_true")
    args = ap.parse_args()
    s = args.session
    log = os.path.join(s, "launch.log")
    frames = os.path.join(s, "frames")
    env = dict(os.environ,
               PENGUDROID_AGENT_CMD=os.path.join(s, "agent.cmd"),
               PENGUDROID_AGENT_OUT=os.path.join(s, "agent.out"))

    print("== static triage (5 runs) ==")
    ts = []
    for _ in range(5):
        t0 = time.monotonic_ns()
        r = subprocess.run([PENGUX, "triage", "--json", args.apk], capture_output=True)
        ts.append((time.monotonic_ns() - t0) / 1e6)
    ts.sort()
    print(f"  triage --json median of 5: {ts[2]:.1f} ms")

    print("== launch (t0 = harness invocation) ==")
    T0[0] = now_ms()
    r = subprocess.run([HARNESS, args.apk, s], capture_output=True, text=True)
    harness_ms = now_ms() - T0[0]
    print("  harness returned:", r.stdout.strip())
    print(f"  harness staging+return: {harness_ms:.0f} ms")

    milestones = {
        "ART child (JNI_CreateJavaVM)": r"art: calling JNI_CreateJavaVM",
        "ActivityThread attached": r"ActivityThread attached on the main thread",
        "MainActivity resumed": r"handleLaunchActivity returned an Activity for app\.tinyhero\.MainActivity",
        "agent listening": r"agent: listening on",
    }
    results = {}
    for name, pat in milestones.items():
        ms, ok = wait_for(lambda p=pat: log_has(log, p))
        print(f"  {name:28} {ms:9.0f} ms" if ok else f"  {name:28} TIMEOUT")
        results[name] = ms

    ms, ok = wait_for(lambda: any(f.endswith(".ppm") for f in os.listdir(frames)) if os.path.isdir(frames) else False)
    print(f"  {'first .ppm frame file':28} {ms:9.0f} ms" if ok else f"  {'first .ppm frame file':28} TIMEOUT")
    results["first frame"] = ms

    # first successful ping via the full client = agent + ack alive end-to-end
    def ping_ok():
        r = subprocess.run([PENGUX, "cmd", "ping"], capture_output=True, env=env)
        return b"pong" in r.stdout
    ms, ok = wait_for(ping_ok, step=0.1)
    if ok:
        print(f"  {'agent ping ack end-to-end':28} {now_ms() - T0[0]:9.0f} ms")
    results["ping ok"] = now_ms() - T0[0] if ok else None

    print("== agent round-trips (full client) ==")
    pings = sorted(run_client(["ping"], env) for _ in range(30))
    taps = sorted(run_client(["tap", "360", "60"], env) for _ in range(10))
    print(f"  ping 30x: min {pings[0]:.2f}  med {pings[15]:.2f}  max {pings[29]:.2f} ms")
    print(f"  tap  10x (incl synthesised touch): min {taps[0]:.2f}  med {taps[5]:.2f}  max {taps[9]:.2f} ms")

    if not args.keep:
        subprocess.run(["pkill", "-u", "pengu", "-f", r"pengudroid (launch|art-test|__art)"],
                       capture_output=True)
    print("\nDONE")


if __name__ == "__main__":
    main()
