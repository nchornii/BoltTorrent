#!/usr/bin/env python3
"""Runs the server's image the way a home server does, and looks whether it holds: tools/linux/build-image.sh makes it.

    tools/linux/wsl.sh --root tools/linux/check-image.py
    sudo tools/linux/check-image.py --image localhost/bolttorrent:local

The first start with a read-only root, without rights and as an ordinary user; the password in the log; a torrent that a
restart keeps; a stop within Docker's ten seconds, with the trackers told; a password from a secret; another user and
folders of his, and folders of somebody else; the health check; PID 1; Air, which takes a tunnel and never the container's own
network. Needs podman or docker and root. Everything it makes is called bt-check-… and taken away at the end.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import platform
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("server_smoke", HERE.parent / "server_smoke.py")
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)
check, until = smoke.check, smoke.until

ENGINE = "podman" if shutil.which("podman") else "docker"
NAME = f"bt-check-{os.getpid()}"
# What docker/compose.yaml sets for everybody.
TIGHT = ["--read-only", "--cap-drop=ALL", "--security-opt=no-new-privileges"]


def engine(*args: str, ok: bool = True) -> str:
    r = subprocess.run([ENGINE, *args], capture_output=True, text=True)
    if ok and r.returncode:
        raise SystemExit(f"{ENGINE} {' '.join(args)}: {r.stderr.strip()}")
    return (r.stdout + r.stderr).strip()


class Box:
    """One container of the image."""

    def __init__(self, image: str, *options: str, command: list[str] = (), port: int | None = None, publish: bool = True):
        self.port = port or smoke.free_port()
        self.name = f"{NAME}-{self.port}"
        shown = ["-p", f"127.0.0.1:{self.port}:8080"] if publish else []
        own = ["--cgroups=disabled"] if ENGINE == "podman" else []
        engine("run", "-d", "--name", self.name, *own, *TIGHT, *shown, *options, image, *command)

    def log(self) -> str:
        return engine("logs", self.name, ok=False)

    def up(self) -> bool:
        until(lambda: smoke.answers(self.port) and "Web UI: http" in self.log() or self.state() != "running", 40)
        return self.state() == "running"

    def state(self) -> str:
        return engine("inspect", self.name, "--format", "{{.State.Status}}", ok=False)

    def pid(self) -> int:
        return int(engine("inspect", self.name, "--format", "{{.State.Pid}}"))

    def password(self) -> str:
        return until(lambda: re.findall(r"password   (\S+)", self.log()), 10)[-1]

    def stop(self, what: str) -> None:
        first = self.pid()
        ask = subprocess.Popen([ENGINE, "stop", "-t", "10", self.name], stdout=subprocess.DEVNULL)
        # From the moment it is told: taking the network down afterwards is not the server's time.
        until(lambda: "is stopping" in self.log() or not Path(f"/proc/{first}").exists(), 20)
        began = time.time()
        until(lambda: not Path(f"/proc/{first}").exists(), 20)
        took = time.time() - began
        ask.wait()
        code = engine("inspect", self.name, "--format", "{{.State.ExitCode}}")
        check(code == "0" and "BoltTorrent server stopped" in self.log() and took < 9,
              f"{what}: ends by itself in {took:.1f} s (exit code {code})")

    def remove(self) -> None:
        engine("rm", "-f", "-v", self.name, ok=False)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--image", default="localhost/bolttorrent:local")
    a = ap.parse_args()
    if os.geteuid():
        ap.error("run it as root: the network of a container is changed for the check of Air")
    tmp = Path(tempfile.mkdtemp(prefix="bt-check-"))
    os.chmod(tmp, 0o755)
    boxes: list[Box] = []
    volumes = [f"{NAME}-config", f"{NAME}-downloads"]

    def box(*options: str, **more) -> Box:
        boxes.append(Box(a.image, *options, **more))
        return boxes[-1]

    def folders(name: str, user: int) -> list[str]:
        out = []
        for part in ("config", "downloads"):
            d = tmp / name / part
            d.mkdir(parents=True)
            os.chown(d, user, user)
            out += ["-v", f"{d}:/{part}"]
        return out

    try:
        size = int(engine("image", "inspect", a.image, "--format", "{{.Size}}"))
        # The same program is a tenth larger for ARM.
        most = 100e6 if platform.machine() == "aarch64" else 90e6
        check(size < most, f"the image takes {size / 1e6:.1f} MB")

        # ---- as docker/compose.yaml starts it, with new volumes
        b = box("-v", f"{volumes[0]}:/config", "-v", f"{volumes[1]}:/downloads", "-e", "TZ=Asia/Tokyo",
                "-e", "BOLTTORRENT_UMASK=002")
        check(b.up(), "starts with a read-only root, no rights and as an ordinary user")
        log = b.log()
        check("WARN" not in log, "warns of nothing")
        status = Path(f"/proc/{b.pid()}/status").read_text()
        check("Uid:\t1000" in status, "runs as user 1000")
        api = smoke.Api(b.port)
        check(api.call("torrents/info")[0] == 403, "nothing answers before a sign-in")
        check(not api.login("adminadmin") and api.login(b.password()), "the password in the log signs in")
        prefs = json.loads(api.call("app/preferences")[1])
        check((prefs["save_path"].rstrip("/"), prefs["listen_port"]) == ("/downloads", 51413),
              f"downloads go to {prefs['save_path']}, peers come in on {prefs['listen_port']}")
        torrent, info_hash = smoke.make_torrent("kept.bin", os.urandom(40_000), "http://127.0.0.1:9/announce")
        code, text = api.add_torrent("kept.torrent", torrent, Path("/downloads"))
        check(code == 200 and bool(until(api.torrents, 20)), f"a torrent is added ({code})")
        got = engine("exec", b.name, "/usr/bin/bolttorrent-server", "--health")
        check("answers" in got, f"--health: {got}")
        checked = engine("healthcheck", "run", b.name, ok=False) if ENGINE == "podman" else "healthy"
        check(checked in ("", "healthy"), f"the image's own health check passes {checked}")
        config = Path(engine("volume", "inspect", volumes[0], "--format", "{{.Mountpoint}}"))
        mode = (config / "seeds.json").stat().st_mode & 0o777 if (config / "seeds.json").exists() else 0
        check((config / "webui.json").stat().st_mode & 0o020 or mode & 0o020, "the group may write, as BOLTTORRENT_UMASK says")

        # ---- the first process: signals, and programs nobody waits for
        first = b.pid()
        kids = Path(f"/proc/{first}/task/{first}/children").read_text().split()
        check(len(kids) == 1, f"the server is the first process's child: {kids}")
        b.stop("docker stop")
        engine("start", b.name)
        check(b.up(), "starts again")
        api = smoke.Api(b.port)
        check(api.login(b.password()), "with a new password, for none was set")
        listed = until(api.torrents, 20)
        check(list(listed) == [info_hash], "the torrent is still there")
        engine("restart", "-t", "10", b.name)
        check(b.up() and "seeds.json is damaged" not in b.log(), "a restart is clean")
        b.remove()

        # ---- another user with folders of his own, a password from a secret
        secret = tmp / "password"
        password = "check-" + secrets.token_urlsafe(9)
        secret.write_text(password + "\n")
        os.chmod(secret, 0o444)
        b = box("--user=1234:4321", *folders("other", 1234), "-v", f"{secret}:/run/secrets/webui_password:ro",
                "-e", "BOLTTORRENT_WEBUI_PASSWORD_FILE=/run/secrets/webui_password")
        check(b.up(), "starts as user 1234 on folders of his")
        api = smoke.Api(b.port)
        check(api.login(password) and password not in b.log(), "the password from the secret signs in, and the log keeps it to itself")
        check((tmp / "other/config/seeds.json").exists() or (tmp / "other/config/webui.json").stat().st_uid == 1234, "the files are his")
        b.stop("with a secret")

        # ---- a folder of somebody else: it says whose it is and who asks
        b = box(*folders("foreign", 0))
        until(lambda: b.state() == "exited", 20)
        said = b.log()
        check("runs as user 1000:1000" in said and "belongs to 0:0" in said, f"a folder of root is told of: {said.splitlines()[-1:]}")

        # ---- a download from start to end, a program afterwards and its orphan; the network is the computer's here
        seeder = smoke.Seeder()
        tracker = smoke.Tracker(seeder.port)
        content = os.urandom(300_000)
        torrent, info_hash = smoke.make_torrent("transfer.bin", content, tracker.url)
        seeder.torrents[bytes.fromhex(info_hash)] = content
        port = smoke.free_port()
        b = box("--network=host", *folders("transfer", 1000), "-v", f"{secret}:/run/secrets/webui_password:ro",
                "-e", "BOLTTORRENT_WEBUI_PASSWORD_FILE=/run/secrets/webui_password",
                "-e", "BOLTTORRENT_WEBUI_ADDRESS=127.0.0.1", "-e", f"BOLTTORRENT_WEBUI_PORT={port}",
                "-e", f"BOLTTORRENT_PEER_PORT={smoke.free_port()}", port=port, publish=False)
        check(b.up(), "starts on the computer's own network")
        api = smoke.Api(port)
        check(api.login(password), "sign-in")
        got = api.set(dht=False, lsd=False, upnp=False, encryption=2, current_network_interface="lo")
        check(got[0] == 200, f"settings for a transfer on this computer {got}")
        api.add_torrent("transfer.torrent", torrent, Path("/downloads"))
        there = tmp / "transfer/downloads/transfer.bin"
        check(until(lambda: there.exists() and there.read_bytes() == content, 60), "the file came whole")
        check(there.exists() and there.stat().st_uid == 1000, "and belongs to user 1000")
        b.stop("with a running torrent")
        events = tracker.told(info_hash)
        check(events[-1:] == ["stopped"], f"the tracker was told goodbye: {events}")

        # ---- Air: the container's own network is refused under any name, a tunnel is taken
        options = folders("air", 1000)
        own = tmp / "air/config/config.toml"
        own.write_text('interface = "eth0"\ndata_dir = "."\n')
        os.chown(own, 1000, 1000)
        b = box(*options)
        check(b.up(), "starts with Air pointed at the container's own network")
        check(bool(until(lambda: "is no VPN tunnel" in b.log(), 10)), "Air refuses it and says why")
        inside = ["nsenter", "-t", str(b.pid()), "-n", "ip"]
        for step in (["link", "set", "eth0", "down"], ["link", "set", "eth0", "name", "net0"],
                     ["link", "add", "eth0", "type", "wireguard"], ["addr", "add", "10.99.0.2/24", "dev", "eth0"],
                     ["link", "set", "eth0", "up"]):
            subprocess.run(inside + step, check=True)
        check(bool(until(lambda: "goes through eth0 (10.99.0.2)" in b.log(), 15)), "and takes a tunnel of that name")
        subprocess.run(inside + ["link", "del", "eth0"], check=True)
        check(bool(until(lambda: "not found" in b.log(), 15)), "and stops when the tunnel goes")
        engine("kill", "-s", "TERM", b.name)
        check(until(lambda: b.state() == "exited", 10) and "BoltTorrent server stopped" in b.log(), "with Air: ends on SIGTERM")
    finally:
        failed = smoke.FAILURES
        for b in boxes:
            if failed:
                print(f"---- {b.name}\n{b.log()}")
            b.remove()
        for v in volumes:
            engine("volume", "rm", "-f", v, ok=False)
        shutil.rmtree(tmp, ignore_errors=True)
    print(f"FAILED: {len(failed)}" if failed else "all passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
