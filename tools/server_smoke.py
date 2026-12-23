#!/usr/bin/env python3
"""End-to-end check of BoltTorrent's server mode (issue #35), off screen, on this computer only.

Runs the real program (`bolttorrent-server`, or `bolttorrent --server` with --window-exe) on a
temporary profile, the Web UI on 127.0.0.1, with made-up files. Nothing of the owner's data folder,
no Docker and nothing beyond this computer are touched: the first part runs the engine without any
network (`--offline`), the second one binds the downloads to the loopback adapter, where a tracker
and a seeder of this script stand.

    py -3.12 -I -X utf8 tools/server_smoke.py <target>/debug/bolttorrent-server.exe
    py -3.12 -I -X utf8 tools/server_smoke.py --window-exe <target>/debug/bolttorrent.exe
    tools/linux/wsl.sh 'cargo build -p bolttorrent-services && tools/server_smoke.py $CARGO_TARGET_DIR/debug/bolttorrent-server'

What it checks: a password on the command line and `--offline` with `*` are refused; without a
password one is made for the run and printed; a password file, its hash alone on the disk; nothing
answers before a sign-in; a torrent is listed, stopped, saved; a second server on the same folder
is refused; a download from start to end with the program run on completion; the trackers are told
at the end; exit code 0 and a saved list after the Web UI's Shutdown, `--do quit` of the app's own
kind (--window-exe), Ctrl+Break (SIGTERM elsewhere) and the console's close; a damaged list stops
the start and is left alone; the program listens on loopback only; --health says how it is. On Linux
also: it needs no home and no D-Bus.
"""

from __future__ import annotations

import argparse
import hashlib
import http.cookiejar
import http.server
import json
import os
import re
import secrets
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

WINDOWS = os.name == "nt"
LINUX = sys.platform == "linux"
LOOPBACK = "Loopback Pseudo-Interface 1" if WINDOWS else "lo" if LINUX else "lo0"
FAILURES: list[str] = []


def check(ok: bool, what: str) -> None:
    print(("ok   " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILURES.append(what)


def until(what, seconds: float = 30):
    """Asks `what()` until it says something; the last answer."""
    end = time.time() + seconds
    while True:
        got = what()
        if got or time.time() > end:
            return got
        time.sleep(0.2)


def bencode(v) -> bytes:
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, list):
        return b"l" + b"".join(bencode(x) for x in v) + b"e"
    if isinstance(v, dict):
        out = b"d"
        for k in sorted(v, key=lambda k: k.encode() if isinstance(k, str) else k):
            out += bencode(k) + bencode(v[k])
        return out + b"e"
    raise TypeError(type(v))


PIECE = 16384


def make_torrent(name: str, data: bytes, announce: str) -> tuple[bytes, str]:
    pieces = b"".join(hashlib.sha1(data[i : i + PIECE]).digest() for i in range(0, len(data), PIECE))
    info = {"name": name, "length": len(data), "piece length": PIECE, "pieces": pieces}
    return bencode({"announce": announce, "info": info}), hashlib.sha1(bencode(info)).hexdigest()


class Tracker:
    """An HTTP tracker on 127.0.0.1: gives out one peer and remembers what it was told."""

    def __init__(self, peer_port: int):
        self.events: list[tuple[str, str]] = []
        peers = socket.inet_aton("127.0.0.1") + struct.pack(">H", peer_port)
        tracker = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                q = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query, encoding="latin-1")
                got = q.get("info_hash", [""])[0].encode("latin-1").hex()
                tracker.events.append((got, q.get("event", [""])[0]))
                body = bencode({"interval": 1800, "complete": 1, "incomplete": 0, "peers": peers})
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_port}/announce"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def told(self, info_hash: str) -> list[str]:
        return [e for h, e in self.events if h == info_hash]


class Seeder:
    """The least a BitTorrent peer with every piece does, for one torrent on 127.0.0.1."""

    def __init__(self):
        self.torrents: dict[bytes, bytes] = {}
        self.sock = socket.create_server(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self) -> None:
        while True:
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            threading.Thread(target=self.serve, args=(conn,), daemon=True).start()

    def serve(self, conn: socket.socket) -> None:
        def read(n: int) -> bytes:
            out = b""
            while len(out) < n:
                part = conn.recv(n - len(out))
                if not part:
                    raise ConnectionError
                out += part
            return out

        def send(kind: int, body: bytes = b"") -> None:
            conn.sendall(struct.pack(">IB", 1 + len(body), kind) + body)

        try:
            hello = read(68)
            data = self.torrents.get(hello[28:48]) if hello[1:20] == b"BitTorrent protocol" else None
            if data is None:
                return
            conn.sendall(b"\x13BitTorrent protocol" + bytes(8) + hello[28:48] + b"-SM0001-" + secrets.token_bytes(12))
            count = (len(data) + PIECE - 1) // PIECE
            bits = bytearray((count + 7) // 8)
            for i in range(count):
                bits[i // 8] |= 0x80 >> i % 8
            send(5, bytes(bits))
            send(1)
            while True:
                size = struct.unpack(">I", read(4))[0]
                msg = read(size)
                if size == 13 and msg[0] == 6:
                    piece, begin, length = struct.unpack(">III", msg[1:])
                    at = piece * PIECE + begin
                    send(7, struct.pack(">II", piece, begin) + data[at : at + length])
        except OSError:
            pass
        finally:
            conn.close()


class Api:
    def __init__(self, port: int):
        self.base = f"http://127.0.0.1:{port}/api/v2/"
        self.opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())
        )

    def call(self, path: str, data: dict | None = None, body: bytes | None = None,
             ctype: str | None = None) -> tuple[int, str]:
        if data is not None:
            body = urllib.parse.urlencode(data).encode()
            ctype = "application/x-www-form-urlencoded"
        req = urllib.request.Request(self.base + path, data=body, method="POST" if body is not None else "GET")
        if ctype:
            req.add_header("Content-Type", ctype)
        try:
            with self.opener.open(req, timeout=15) as r:
                return r.status, r.read().decode("utf-8", "replace")
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace")

    def login(self, password: str) -> bool:
        return self.call("auth/login", {"username": "admin", "password": password}) == (200, "Ok.")

    def torrents(self) -> dict[str, dict]:
        return {t["hash"]: t for t in json.loads(self.call("torrents/info")[1])}

    def set(self, **prefs) -> tuple[int, str]:
        return self.call("app/setPreferences", {"json": json.dumps(prefs)})

    def add_torrent(self, name: str, data: bytes, savepath: Path) -> tuple[int, str]:
        b = "----bolttorrentsmoke"
        body = (
            f"--{b}\r\nContent-Disposition: form-data; name=\"savepath\"\r\n\r\n{savepath}\r\n"
            f"--{b}\r\nContent-Disposition: form-data; name=\"torrents\"; filename=\"{name}\"\r\n"
            "Content-Type: application/x-bittorrent\r\n\r\n"
        ).encode() + data + f"\r\n--{b}--\r\n".encode()
        return self.call("torrents/add", body=body, ctype=f"multipart/form-data; boundary={b}")


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def answers(port: int) -> bool:
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=0.5):
            return True
    except OSError:
        return False


def listening(pid: int) -> list[str]:
    """Local addresses the process listens on (TCP)."""
    if WINDOWS:
        out = subprocess.run(["netstat", "-ano"], capture_output=True, text=True).stdout
        rows = [l.split() for l in out.splitlines()]
        return [r[1] for r in rows if len(r) >= 5 and r[0] == "TCP" and r[3] == "LISTENING" and r[4] == str(pid)]
    if LINUX:
        out = subprocess.run(["ss", "-Hltnp"], capture_output=True, text=True).stdout
        return [l.split()[3] for l in out.splitlines() if f"pid={pid}," in l]
    out = subprocess.run(["lsof", "-nP", "-a", "-p", str(pid), "-iTCP", "-sTCP:LISTEN"],
                         capture_output=True, text=True).stdout
    return [l.split()[8] for l in out.splitlines()[1:] if len(l.split()) > 8]


def loopback(addr: str) -> bool:
    return addr.rsplit(":", 1)[0].split("%")[0].strip("[]") in ("127.0.0.1", "::1", "localhost")


# ---- what a server on Linux is started without ----------------------------------------------------------
# No D-Bus, no home that could be written (nobody can make a folder in /proc), nothing in the environment.
BARE = {"PATH": "/usr/bin:/bin", "HOME": "/proc/nowhere", "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nowhere",
        "DBUS_SYSTEM_BUS_ADDRESS": "unix:path=/nowhere"}


# What a click on the console's X does: the console host tells every program in it. The helper
# leaves that console before it asks, or it would be told as well.
CLOSE_CONSOLE = """
import ctypes, sys
k, u = ctypes.WinDLL("kernel32"), ctypes.WinDLL("user32")
k.GetConsoleWindow.restype = ctypes.c_void_p
u.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p]
k.FreeConsole()
if not k.AttachConsole(int(sys.argv[1])): sys.exit(2)
window = k.GetConsoleWindow()
k.FreeConsole()
sys.exit(0 if window and u.PostMessageW(window, 0x10, None, None) else 3)
"""


class Server:
    def __init__(self, cmd: list[str], log: Path, own_console: bool = False, bare: bool = False):
        self.log = log
        self.begin = log.stat().st_size if log.exists() else 0
        # the environment of whoever runs this must not set the server up
        env = {k: v for k, v in os.environ.items() if not k.startswith("BOLTTORRENT_")}
        if bare:
            env = dict(BARE)
        more = {}
        if WINDOWS:
            more["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
            if own_console:
                hidden = subprocess.STARTUPINFO()
                hidden.dwFlags |= subprocess.STARTF_USESHOWWINDOW
                hidden.wShowWindow = 0
                more = {"creationflags": subprocess.CREATE_NEW_CONSOLE, "startupinfo": hidden}
        self.out = open(log, "ab")
        self.proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=self.out, stderr=self.out,
                                     env=env, **more)

    def text(self) -> str:
        return self.log.read_bytes()[self.begin:].decode("utf-8", "replace")

    def up(self, port: int) -> bool:
        until(lambda: self.proc.poll() is not None or answers(port), 60)
        return self.proc.poll() is None and answers(port)

    def wait(self, seconds: float = 60) -> int | None:
        try:
            return self.proc.wait(seconds)
        except subprocess.TimeoutExpired:
            return None

    def interrupt(self) -> None:
        # Ctrl+Break reaches a console program of its own group; elsewhere what launchd, systemd and Docker send.
        self.proc.send_signal(signal.CTRL_BREAK_EVENT if WINDOWS else signal.SIGTERM)

    def close_console(self) -> bool:
        return subprocess.run([sys.executable, "-I", "-c", CLOSE_CONSOLE, str(self.proc.pid)],
                              creationflags=subprocess.CREATE_NO_WINDOW).returncode == 0

    def kill(self) -> None:
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait(10)
        self.out.close()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe", nargs="?", help="bolttorrent-server(.exe)")
    ap.add_argument("--window-exe", help="bolttorrent(.exe): run it with --server instead")
    ap.add_argument("--keep", action="store_true", help="keep the temporary folder")
    a = ap.parse_args()
    if bool(a.exe) == bool(a.window_exe):
        ap.error("give the server program or --window-exe")
    app = str(Path(a.exe or a.window_exe).resolve())
    base = [app] if a.exe else [app, "--server"]

    tmp = Path(tempfile.mkdtemp(prefix="bt-server-smoke-"))
    data, downloads = tmp / "data", tmp / "downloads"
    downloads.mkdir()
    password = "smoke-" + secrets.token_urlsafe(12)
    pwfile = tmp / "webui-password.txt"
    pwfile.write_text(password + "\n", encoding="utf-8")
    port = free_port()
    log = tmp / "server.log"
    common = ["--data-dir", str(data), "--webui-port", str(port)]
    offline = common + ["--offline"]
    servers: list[Server] = []

    def start(args: list[str], own_console: bool = False, bare: bool = False) -> Server:
        s = Server(base + args, log, own_console, bare)
        servers.append(s)
        return s

    def refused(args: list[str], code: int, words: str, what: str) -> None:
        s = start(args)
        got = s.wait(60)
        check(got == code and words in s.text(), f"{what} (exit code {got})")

    def saved() -> str:
        return (data / "seeds.json").read_text(encoding="utf-8")

    def ended(s: Server, what: str) -> None:
        code = s.wait(60)
        check(code == 0 and "BoltTorrent server stopped" in s.text(), f"{what} (exit code {code})")
        check(not answers(port), "nothing listens afterwards")

    try:
        # ---- refused before anything starts
        refused(["--webui-password", password], 2, "never from the command line", "a password on the command line is refused")
        check(password not in log.read_text(encoding="utf-8"), "and it is not repeated")
        refused(offline + ["--webui-address", "*"], 1, "127.0.0.1", "--offline with * is refused")

        # ---- no password: one is made for the run
        s = start(offline)
        check(s.up(port), "the Web UI listens")
        made = until(lambda: re.search(r"password   (\S+)", s.text()), 10)
        api = Api(port)
        check(api.call("torrents/info")[0] == 403, "nothing answers before a sign-in")
        check(not api.login("adminadmin") and not api.login(""), "no password everybody knows")
        check(bool(made) and api.login(made[1]), "the printed password signs in")
        check(json.loads(api.call("app/preferences")[1]).get("bolttorrent_one_time_password") is True,
              "the page can say that it is for this run only")
        said = subprocess.run(base + ["--health"] + common, capture_output=True, text=True, timeout=30)
        check(said.returncode == 0 and "answers" in said.stdout, f"--health: {(said.stdout + said.stderr).strip()}")
        s.interrupt()
        ended(s, "Ctrl+Break / SIGTERM ends it")
        said = subprocess.run(base + ["--health"] + common, capture_output=True, text=True, timeout=30)
        check(said.returncode == 1, f"--health of one that has ended: {said.stderr.strip()}")

        # ---- a password file, a torrent, a second copy
        content = os.urandom(40_000)
        (downloads / "smoke.bin").write_bytes(content)
        torrent, info_hash = make_torrent("smoke.bin", content, "http://127.0.0.1:9/announce")
        s = start(offline + ["--webui-password-file", str(pwfile), "--download-dir", str(downloads)])
        check(s.up(port), "starts with a password file")
        api = Api(port)
        check(bool(made) and not api.login(made[1]), "the password of the last run is gone")
        check(api.login(password), "sign-in")
        check(api.call("app/version")[1].startswith("v"), "app/version")
        check(api.torrents() == {}, "an empty list")
        code, text = api.add_torrent("smoke.torrent", torrent, downloads)
        check(code == 200, f"torrents/add ({code} {text})")
        check(list(until(api.torrents, 20)) == [info_hash], "the torrent is listed")
        check(api.call("torrents/stop", {"hashes": info_hash})[0] == 200, "torrents/stop")
        address = json.loads(api.call("app/preferences")[1]).get("web_ui_address")
        check(address == "127.0.0.1", f"Web UI address {address}")
        addrs = listening(s.proc.pid)
        check(bool(addrs) and all(loopback(x) for x in addrs), f"listens on loopback only: {addrs}")
        refused(common + ["--offline", "--webui-port", str(free_port())], 1, "already uses this data folder",
                "a second server on the same folder is refused")
        check(api.call("app/shutdown", {})[0] == 200, "app/shutdown")
        ended(s, "the Web UI's Shutdown ends it")
        check(info_hash in saved(), "seeds.json holds the torrent")
        leaked = [p.name for p in data.rglob("*") if p.is_file() and password.encode() in p.read_bytes()]
        check(not leaked, f"the password is nowhere in the data folder {leaked}")

        # ---- the next start, with the password file gone; then ready for a real transfer
        pwfile.unlink()
        s = start(offline + ["--webui-password-file", str(pwfile)])
        check(s.up(port), "starts again without the password file")
        api = Api(port)
        check(api.login(password), "the saved password still signs in")
        listed = api.torrents()
        state = listed.get(info_hash, {}).get("state")
        check(state in ("stoppedUP", "stoppedDL"), f"the torrent is there and still stopped: {state}")
        done, note = tmp / "done.txt", tmp / "note.py"
        note.write_text("import os, sys\nsaid = [os.environ['BOLTTORRENT_' + k] for k in ('NAME', 'CONTENT')]\n"
                        "said += [k for k in os.environ if k.startswith('BOLTTORRENT_WEBUI')]\n"
                        "open(sys.argv[1], 'w', encoding='utf-8').write(' | '.join(said))\n", encoding="utf-8")
        python = sys._base_executable if WINDOWS else sys.executable
        got = api.set(dht=False, lsd=False, upnp=False, encryption=2, current_network_interface=LOOPBACK,
                      autorun_enabled=True, autorun_program=f'"{python}" -I "{note}" "{done}"')
        check(got[0] == 200, f"settings for a transfer on this computer ({got})")
        if got[0] != 200:
            return 1  # without them the next start would go out to the network
        if a.window_exe:
            quit = subprocess.run([app, "--do", "quit", "--config", str(data / "config.toml")], timeout=60)
            check(quit.returncode == 0, "--do quit finds the server")
        else:
            check(api.call("app/shutdown", {})[0] == 200, "app/shutdown")
        ended(s, "and it ends")
        window = json.loads((data / "window.json").read_text(encoding="utf-8"))
        window.setdefault("behaviour", {})["updates"] = "off"
        (data / "window.json").write_text(json.dumps(window), encoding="utf-8")

        # ---- a download from start to end over the loopback adapter
        seeder = Seeder()
        tracker = Tracker(seeder.port)
        content = os.urandom(300_000)
        torrent, info_hash = make_torrent("transfer.bin", content, tracker.url)
        seeder.torrents[bytes.fromhex(info_hash)] = content
        s = start(common, own_console=WINDOWS)
        check(s.up(port), "starts with the network of this computer only")
        api = Api(port)
        check(api.login(password), "sign-in")
        code, text = api.add_torrent("transfer.torrent", torrent, downloads)
        check(code == 200, f"torrents/add ({code} {text})")
        until(lambda: api.torrents().get(info_hash, {}).get("progress") == 1, 60)
        got = api.torrents().get(info_hash, {})
        check(got.get("progress") == 1, f"it is downloaded: {got.get('progress')}, {got.get('state')}")
        # the last of it may be on its way to the disk, or be looked through under another name yet
        there = downloads / "transfer.bin"
        whole = until(lambda: there.exists() and there.read_bytes() == content, 15)
        check(whole, "the file came whole")
        told = until(lambda: done.exists() and done.read_text(encoding="utf-8"), 30)
        check(told == f"transfer.bin | {downloads / 'transfer.bin'}", f"the program on completion ran: {told}")
        addrs = listening(s.proc.pid)
        check(all(loopback(x) for x in addrs), f"listens on loopback only: {addrs}")
        if WINDOWS:
            check(s.close_console(), "the console is closed")
        else:
            s.interrupt()
        # Windows ends a program whose console was closed with a code of its own.
        code = s.wait(30)
        check(code is not None and "BoltTorrent server stopped" in s.text(), f"it ends by itself (exit code {code})")
        events = tracker.told(info_hash)
        check("started" in events and events[-1:] == ["stopped"], f"the tracker was told: {events}")
        check(info_hash in saved(), "the list is saved")

        # ---- without a home, a desktop or a bus (a service, a container)
        if LINUX:
            s = start(offline, bare=True)
            check(s.up(port), "starts without a home and without D-Bus")
            check((data / "run").is_dir(), "its locks are in the data folder then")
            refused(["--offline", "--data-dir", str(data), "--webui-port", str(free_port())], 1,
                    "already uses this data folder", "a second one with a home is refused all the same")
            check("WARN" not in s.text(), "and complains of nothing")
            began = time.time()
            s.interrupt()
            ended(s, "SIGTERM ends it")
            check(time.time() - began < 9, f"within Docker's ten seconds: {time.time() - began:.1f}")

        # ---- a damaged list
        zeros = bytes(len(saved()))
        (data / "seeds.json").write_bytes(zeros)
        (data / "seeds.json.bak").unlink(missing_ok=True)
        refused(offline, 1, "nothing was changed", "a damaged list stops the start")
        check((data / "seeds.json").read_bytes() == zeros, "and is left as it was")
    finally:
        for s in servers:
            s.kill()
        print(f"log: {log}")
        if not a.keep and not FAILURES:
            shutil.rmtree(tmp, ignore_errors=True)
    print(f"{'FAILED: ' + str(len(FAILURES)) if FAILURES else 'all passed'}")
    return 1 if FAILURES else 0


if __name__ == "__main__":
    sys.exit(main())
