#!/usr/bin/env python3
"""Run the TinyHero API integration suite against the APK's TinyServer
running inside PenguDroid (host loopback port 8787 or TINYHERO_GUEST_URL)."""
import hashlib
import http.client
import json
import os
import sys
import threading
import time
import urllib.parse

HOST = os.environ.get("TINYHERO_HOST", "127.0.0.1")
PORT = int(os.environ.get("TINYHERO_PORT", "8787"))
BASE = os.environ.get("TINYHERO_GUEST_URL", f"http://{HOST}:{PORT}")
u = urllib.parse.urlparse(BASE)
HOST, PORT = u.hostname or HOST, u.port or PORT


class Client:
    def __init__(self, port):
        self.port = port

    def req(self, method, path, body=None, headers=None, raw=False):
        conn = http.client.HTTPConnection(HOST, self.port, timeout=15)
        data = None
        hdrs = dict(headers or {})
        if body is not None and not raw:
            data = json.dumps(body).encode()
            hdrs.setdefault("Content-Type", "application/json")
        elif body is not None:
            data = body
        conn.request(method, path, body=data, headers=hdrs)
        r = conn.getresponse()
        payload = r.read()
        out_headers = {k.lower(): v for k, v in r.getheaders()}
        conn.close()
        return r.status, out_headers, payload

    def json(self, method, path, body=None, headers=None):
        status, _h, payload = self.req(method, path, body, headers)
        return status, json.loads(payload.decode() or "{}")


class SSEClient:
    def __init__(self, port, room="general", client_id="u-sse", name="SSE User"):
        self.conn = http.client.HTTPConnection(HOST, port, timeout=15)
        self.conn.request("GET", f"/api/events?room={room}&clientId={client_id}&name={name}")
        self.resp = self.conn.getresponse()
        self.events = []
        self.lock = threading.Lock()
        self.thread = threading.Thread(target=self._read, daemon=True)
        self.thread.start()

    def _read(self):
        try:
            while True:
                line = self.resp.readline()
                if not line:
                    break
                line = line.strip()
                if line.startswith(b"data:"):
                    with self.lock:
                        self.events.append(json.loads(line[5:].decode()))
        except Exception:
            pass

    def wait_for(self, pred, timeout=5):
        end = time.time() + timeout
        while time.time() < end:
            with self.lock:
                for rec in self.events:
                    if pred(rec.get("event") or {}):
                        return rec
            time.sleep(0.05)
        return None

    def close(self):
        try:
            self.resp.close()
            self.conn.close()
        except Exception:
            pass


def main():
    c = Client(PORT)
    results = []

    def check(name, fn):
        try:
            detail = fn()
            results.append((name, "PASS", detail or ""))
            print(f"PASS  {name}  {detail or ''}")
        except Exception as e:
            results.append((name, "FAIL", repr(e)))
            print(f"FAIL  {name}  {e!r}")

    def index_assets():
        st, _h, body = c.req("GET", "/")
        assert st == 200 and b"TinyHero" in body and b"/qr.svg" in body
        st, _h, body = c.req("GET", "/manifest.webmanifest")
        assert st == 200 and "TinyHero" in json.loads(body)["name"]
        st, _h, body = c.req("GET", "/sw.js")
        assert st == 200 and b"addEventListener" in body
        st, _h, body = c.req("GET", "/icon.svg")
        assert st == 200 and "<svg" in body.decode()
        st, _h, body = c.req("GET", "/qr.svg?text=http%3A%2F%2F127.0.0.1%3A8787%2F")
        assert st == 200 and "<svg" in body.decode()
        return f"index={len(c.req('GET','/')[2])}B qr={len(body)}B"

    def health_state():
        st, data = c.json("GET", "/api/health")
        assert (st, data["ok"], data["locked"], data["app"], data["version"]) == (200, True, False, "TinyHero", "1.2.1")
        st, data = c.json("GET", "/api/state")
        assert st == 200 and data["rooms"][0]["id"] == "general"
        st, data = c.json("GET", "/api/netinfo")
        assert st == 200 and data["urls"][0]["url"].startswith("http://127.0.0.1:")
        return f"urls={[x['url'] for x in data['urls']]}"

    def rooms_messages():
        st, room = c.json("POST", "/api/rooms", {"name": "Family"})
        assert st == 201, (st, room)
        rid = room.get("id", "family")
        st, msg = c.json("POST", "/api/messages", {"room": rid, "userId": "u1", "userName": "Ana", "text": "hi <b>there</b>"})
        assert st == 201, (st, msg)
        st, data = c.json("GET", f"/api/messages?room={rid}")
        assert st == 200 and data["messages"][0]["text"] == "hi <b>there</b>"
        st, _ = c.json("POST", "/api/messages", {"room": rid, "userId": "u1", "userName": "A", "text": "  "})
        assert st == 400, st
        st, _ = c.json("GET", "/api/messages?room=nope")
        assert st == 404, st
        # react toggle + delete
        c.json("POST", "/api/messages/react", {"id": msg["id"], "emoji": "heart", "userId": "u2"})
        # clear/delete room
        c.json("POST", "/api/rooms/clear", {"id": rid})
        st, data = c.json("GET", f"/api/messages?room={rid}")
        assert st == 200 and data["messages"] == []
        c.json("POST", "/api/rooms/delete", {"id": rid})
        st, _ = c.json("GET", f"/api/messages?room={rid}")
        assert st == 404
        return f"room={rid} msg={msg['id']}"

    def sse_two_clients():
        a = SSEClient(PORT, client_id="ga1", name="A")
        b = SSEClient(PORT, client_id="gb1", name="B")
        try:
            assert a.wait_for(lambda e: e.get("type") == "hello") is not None
            assert b.wait_for(lambda e: e.get("type") == "hello") is not None
            st, _ = c.json("POST", "/api/messages", {"room": "general", "userId": "ga1", "userName": "A", "text": "guest live sync!"})
            assert st == 201
            for cl in (a, b):
                rec = cl.wait_for(lambda e: e.get("type") == "message" and (e.get("data") or {}).get("text") == "guest live sync!")
                assert rec is not None, "subscriber missed live message"
            return "hello+message on 2 SSE subscribers"
        finally:
            a.close(); b.close()

    def poll_typing_presence_call():
        c.json("POST", "/api/presence", {"clientId": "u9", "name": "Zed", "room": "general"})
        st, data = c.json("GET", "/api/presence?room=general")
        assert st == 200 and any(p["name"] == "Zed" for p in data["people"])
        c.json("POST", "/api/messages", {"room": "general", "userId": "u9", "userName": "Zed", "text": "poll me"})
        st, data = c.json("GET", "/api/poll?since=0")
        # events are wrapped differently by Java server; print shape once if needed
        types = [r["event"]["type"] if "event" in r else r.get("type") for r in data["events"]]
        assert "message" in types, (types, data["events"][:2])
        since = data["seq"]
        c.json("POST", "/api/typing", {"userId": "u9", "userName": "Zed", "room": "general", "typing": True})
        st, data2 = c.json("GET", f"/api/poll?since={since}")
        types2 = [r["event"]["type"] if "event" in r else r.get("type") for r in data2["events"]]
        assert any(t == "typing" for t in types2), types2
        offer = {"type": "offer", "sdp": "v=0 fake-sdp"}
        st, _ = c.json("POST", "/api/call", {"room": "general", "fromId": "u9", "fromName": "Zed", "toId": "u1", "kind": "offer", "callKind": "video", "payload": offer})
        assert st == 200
        st, data3 = c.json("GET", f"/api/poll?since={since}")
        calls = [r for r in data3["events"] if (r.get("event") or r).get("type") == "call"]
        assert calls and (calls[0].get("event") or calls[0])["data"]["payload"] == offer
        return f"events={types[:4]}"

    def upload_download_collision():
        blob = bytes(range(256)) * 40
        sha = hashlib.sha256(blob).hexdigest()
        st, _h, body = c.req("PUT", "/api/upload?name=blob.bin&room=general&chat=1&userId=u1&userName=Ana", blob, raw=True)
        assert st == 201, (st, body[:200])
        up = json.loads(body)
        st, _h, got = c.req("GET", "/files/" + up["path"])
        assert st == 200 and hashlib.sha256(got).hexdigest() == sha
        st, _h, body2 = c.req("PUT", "/api/upload?name=blob.bin", b"second", raw=True)
        up2 = json.loads(body2)
        assert up2["name"] == "blob (2).bin", up2
        return f"{len(blob)}B sha256-ok collision={up2['name']}"

    def chunked_range():
        conn = http.client.HTTPConnection(HOST, PORT, timeout=15)
        def gen():
            yield b"chunk-one-"; yield b"chunk-two-"; yield b"chunk-three"
        conn.request("POST", "/api/upload?name=chunked.txt", body=gen(), encode_chunked=True)
        r = conn.getresponse(); assert r.status == 201, r.status; r.read(); conn.close()
        st, _h, body = c.req("GET", "/files/chunked.txt", headers={"Range": "bytes=6-10"})
        assert st == 206 and body == b"one-c", (st, body)
        st, _h, body = c.req("GET", "/files/chunked.txt", headers={"Range": "bytes=-5"})
        assert body == b"three", body
        return "206 + suffix range"

    def fs_ops():
        st, _h, b = c.req("PUT", "/api/upload?dir=Docs&name=note.txt", b"hello fs", raw=True)
        assert st == 201, (st, b[:200])
        st, data = c.json("POST", "/api/fs/mkdir", {"path": "Docs", "name": "Sub"})
        assert st == 201, (st, data)
        st, data = c.json("GET", "/api/fs?path=Docs")
        names = [e["name"] for e in data["entries"]]
        assert names == ["Sub", "note.txt"], names
        st, _ = c.json("POST", "/api/fs/rename", {"path": "Docs/note.txt", "name": "renamed.txt"})
        assert st == 200
        st, msg = c.json("POST", "/api/messages/file", {"room": "general", "path": "Docs/renamed.txt", "userId": "u1", "userName": "Ana"})
        assert st == 201 and msg["kind"] == "file", (st, msg)
        c.json("POST", "/api/fs/delete", {"path": "Docs/renamed.txt"})
        st, data = c.json("GET", "/api/fs?path=Docs")
        assert [e["name"] for e in data["entries"]] == ["Sub"]
        return "mkdir/list/rename/send/delete"

    def traversal_blocked():
        for path in ["/api/fs?path=../..", "/files/../state.json", "/files/%2e%2e/state.json"]:
            st, _h, _b = c.req("GET", path)
            assert st in (400, 403), (path, st)
        st, _h, _b = c.req("PUT", "/api/upload?dir=../evil&name=x.txt", b"x", raw=True)
        assert st == 403, st
        return "400/403 on all traversal probes"

    def html_forced_download():
        st, _h, _b = c.req("PUT", "/api/upload?name=evil.html", b"<script>alert(1)</script>", raw=True)
        assert st == 201
        st, hdrs, _b = c.req("GET", "/files/evil.html")
        assert st == 200 and hdrs.get("content-disposition", "").startswith("attachment"), hdrs
        assert "sandbox" in hdrs.get("content-security-policy", "")
        return "attachment + sandbox CSP"

    def delete_all_rooms():
        c.json("POST", "/api/rooms", {"name": "Again"})
        st, _h, _b = c.req("DELETE", "/api/rooms")
        assert st == 200
        _st, data = c.json("GET", "/api/state")
        assert [r["id"] for r in data["rooms"]] == ["general"], data["rooms"]
        # clean test residue in files
        for p in ["blob.bin", "blob (2).bin", "chunked.txt", "Docs/Sub", "Docs", "evil.html"]:
            c.json("POST", "/api/fs/delete", {"path": p})
        return "rooms reset to general"

    for name, fn in [
        ("index+manifest+sw+icon+qr", index_assets),
        ("health+state+netinfo", health_state),
        ("rooms+messages+reactions+delete", rooms_messages),
        ("SSE two subscribers live message", sse_two_clients),
        ("poll fallback+typing+presence+call", poll_typing_presence_call),
        ("upload+download sha256+collision", upload_download_collision),
        ("chunked upload + Range", chunked_range),
        ("fs manager + send-to-chat", fs_ops),
        ("path traversal blocked", traversal_blocked),
        ("html upload forced download", html_forced_download),
        ("delete-all rooms + cleanup", delete_all_rooms),
    ]:
        check(name, fn)
    failed = [r for r in results if r[1] != "PASS"]
    print(f"\n{len(results) - len(failed)}/{len(results)} guest API checks passed")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
