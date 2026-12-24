#!/usr/bin/env python3
"""Smoke-test `pengux mcp` over stdio against a live PenguDroid session.

Usage: python3 tools/pengux-mcp-smoke.py <session-dir> <apk> [--device-profile P]
Assumes the session was launched with tools/pengux-live-run.sh.
Prints one PASS/FAIL line per check and exits non-zero on any failure.
"""
import argparse
import base64
import json
import os
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))  # the scripts/ (or tools/) dir
ROOT = os.path.dirname(HERE)  # the package root, where bin/ lives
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


class Mcp:
    def __init__(self, args):
        self.p = subprocess.Popen(
            [PENGUX, "mcp", *args],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.next_id = 0

    def request(self, method, params=None):
        self.next_id += 1
        rid = self.next_id
        msg = {"jsonrpc": "2.0", "id": rid, "method": method}
        if params is not None:
            msg["params"] = params
        self.p.stdin.write(json.dumps(msg) + "\n")
        self.p.stdin.flush()
        line = self.p.stdout.readline()
        if not line:
            raise RuntimeError("MCP server closed stdout early; stderr=" + self.p.stderr.read())
        resp = json.loads(line)
        assert resp.get("id") == rid, resp
        return resp

    def notify(self, method, params=None):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        self.p.stdin.write(json.dumps(msg) + "\n")
        self.p.stdin.flush()

    def call(self, name, arguments=None):
        resp = self.request("tools/call", {"name": name, "arguments": arguments or {}})
        return resp["result"]

    def text(self, result):
        return "\n".join(c.get("text", "") for c in result.get("content", []) if c.get("type") == "text")

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=5)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("session")
    ap.add_argument("apk")
    ap.add_argument("--device-profile", default=None)
    args = ap.parse_args()
    s = args.session
    mcp_args = [
        "--cmd-file", os.path.join(s, "agent.cmd"),
        "--out-file", os.path.join(s, "agent.out"),
        "--frame-dir", os.path.join(s, "frames"),
        "--log", os.path.join(s, "launch.log"),
    ]
    if args.device_profile:
        mcp_args += ["--device-profile", args.device_profile]

    failures = 0

    def check(name, fn):
        nonlocal failures
        try:
            detail = fn()
            print(f"PASS  {name}  {detail or ''}".rstrip())
        except Exception as e:  # noqa: BLE001
            failures += 1
            print(f"FAIL  {name}: {e}")

    m = Mcp(mcp_args)

    def init():
        r = m.request("initialize", {"protocolVersion": "2025-06-18"})["result"]
        assert r["serverInfo"]["name"] == "pengux", r
        assert r["protocolVersion"] == "2025-06-18"
        m.notify("notifications/initialized")
        return f"serverInfo={r['serverInfo']}"

    check("initialize", init)

    def tools():
        names = [t["name"] for t in m.request("tools/list")["result"]["tools"]]
        expected = {"apk_triage", "device_state", "device_set", "screenshot", "tap",
                    "longpress", "swipe", "key", "back", "text", "click_text", "ui_dump", "wait"}
        assert expected <= set(names), sorted(expected - set(names))
        return f"{len(names)} tools"

    check("tools/list", tools)

    def triage():
        r = m.call("apk_triage", {"path": args.apk})
        assert not r["isError"], r
        t = json.loads(m.text(r))
        # App-agnostic: the report must agree with the CLI's own triage for
        # whatever APK was supplied, and must carry real static facts.
        cli = subprocess.run([PENGUX, "triage", args.apk, "--json"],
                             capture_output=True, text=True, check=True)
        expected = json.loads(cli.stdout)
        assert t["package"] == expected["package"], (t["package"], expected["package"])
        assert isinstance(t["package"], str) and "." in t["package"], t["package"]
        assert t["version_name"] == expected["version_name"], t
        assert t["dex"]["classes"] == expected["dex"]["classes"] and t["dex"]["classes"] > 0, t["dex"]
        assert isinstance(t["hints"].get("webview"), bool), t["hints"]
        assert t["elapsed_ms"] >= 0, t["elapsed_ms"]
        return f"package={t['package']} version={t['version_name']} classes={t['dex']['classes']} elapsed_ms={t['elapsed_ms']}"

    check("apk_triage", triage)

    def device_roundtrip():
        r = m.call("device_set", {"radio": "on", "sim": True, "call": "ringing", "network": "lte",
                                  "data": "connected", "imei": "350000000000001"})
        assert not r["isError"], r
        st = json.loads(m.text(r))
        assert st["call_state"] == "ringing" and st["has_icc"] is True and st["radio_on"] is True
        r = m.call("device_state")
        st = json.loads(m.text(r))
        assert st["network_type"] == "lte" and st["imei"] == "350000000000001", st
        # Leave the phone in a neutral, still-simulated state for later probes.
        r = m.call("device_set", {"radio": "off", "sim": False, "call": "idle", "network": "unknown",
                                  "data": "disconnected", "imei": "", "meid": "", "device_id": ""})
        assert not r["isError"], r
        return "ringing/sim/lte -> reset"

    check("device_set + device_state", device_roundtrip)

    saved = {}

    def screenshot():
        out = os.path.join(s, "mcp-shot.png")
        r = m.call("screenshot", {"save": out})
        assert not r["isError"], r
        blocks = r["content"]
        kinds = [b["type"] for b in blocks]
        assert kinds == ["text", "image"], kinds
        png = base64.b64decode(blocks[1]["data"])
        assert png[:8] == b"\x89PNG\r\n\x1a\n"
        w, h = struct.unpack(">II", png[16:24])
        assert (w, h) == (720, 1280), (w, h)
        assert open(out, "rb").read() == png
        meta = json.loads(blocks[0]["text"])
        assert meta["width"] == 720 and meta["height"] == 1280
        saved["shot"] = out
        return f"{w}x{h} png={len(png)}B saved={out}"

    check("screenshot (PNG image block)", screenshot)

    def ui_dump():
        r = m.call("ui_dump", {"verbose": False})
        assert not r["isError"], r
        text = m.text(r)
        # App-agnostic: any live app has at least one window root with a
        # ViewRootImpl mWidth; do not assume a particular package or activity.
        lines = text.splitlines()
        assert lines and lines[0].startswith("views:"), text[:200]
        assert any("mWidth=" in ln and "mHeight=" in ln for ln in lines), text[:400]
        return f"{len(lines)} view lines"

    check("ui_dump (live view tree)", ui_dump)

    def wait_tool():
        r = m.call("wait", {"ms": 150})
        assert not r["isError"] and "150" in m.text(r)
        return m.text(r)

    check("wait", wait_tool)

    def tap_tool():
        # Bottom-left padding, visually harmless.
        r = m.call("tap", {"x": 8, "y": 1260})
        assert not r["isError"], r
        return m.text(r)

    check("tap (live input)", tap_tool)

    def bad_args():
        r = m.call("tap", {})
        assert r["isError"] is True, r
        return r["content"][0]["text"]

    check("bad arguments return isError", bad_args)

    m.close()
    print(f"\n{'ALL MCP CHECKS PASSED' if failures == 0 else f'{failures} MCP CHECK(S) FAILED'}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
