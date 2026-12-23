"""THIRD-PARTY-NOTICES.md: every crate compiled into the shipped bolttorrent.exe,
bolttorrent-classic.exe and bolttorrent-setup.exe, BoltTorrent.app and the packages of Linux (no dev-only crates), its licence, and the licence texts the crates ship
with, plus the assets bundled outside Cargo. Licence texts are read from the crates' own
sources in the local Cargo registry, so run it after a build (or `cargo fetch`).

    cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --filter-platform aarch64-apple-darwin \
        --filter-platform x86_64-apple-darwin --filter-platform x86_64-unknown-linux-gnu \
        --filter-platform aarch64-unknown-linux-gnu > meta.json
    py -3.12 -I -X utf8 tools/third_party.py meta.json THIRD-PARTY-NOTICES.md
"""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

# The packages whose programs are shipped: bolttorrent.exe, bolttorrent-classic.exe, bolttorrent-setup.exe.
SHIPPED = ("bolttorrent-desktop", "bolttorrent", "bolttorrent-setup")
COPYRIGHT = re.compile(r"^\s*(copyright\b|\(c\)|©)", re.I)
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-_.].*)?$", re.I)

BUNDLED = """\
## Bundled outside Cargo

| What | Where | Licence |
| --- | --- | --- |
| Inter and Inter Display 4.001 (static cuts of InterVariable), © 2016 The Inter Project Authors | `crates/bolttorrent_desktop/assets/fonts/` (the window and the installer's window), cut to fewer letters in `crates/bolttorrent_services/src/webui/assets/fonts/` (the Web UI's page) | SIL Open Font License 1.1 (text in `crates/bolttorrent_desktop/assets/fonts/OFL.txt`) |
| with icons (line and solid, with small changes; https://github.com/withevergrow/withicons), © 2026 with icons contributors | `crates/bolttorrent_desktop/assets/icons/` (the window), `crates/bolttorrent_setup/assets/icons/` (the installer's window) | MIT (text in `crates/bolttorrent_desktop/assets/icons/LICENSE.txt`; the installer and the zip put it next to `bolttorrent.exe` as `LICENSE-with-icons.txt`) |
| Bungee 2.000, © 2023 The Bungee Project Authors (https://github.com/djrrb/Bungee) | `tools/trophies/fonts/`: the source of the numbers drawn on the trophies (outlines only; the font itself is not in the program) | SIL Open Font License 1.1 (text in `tools/trophies/fonts/OFL.txt`) |
| Lucide icons, © Lucide Icons and Contributors; the icons derived from Feather, © 2013-present Cole Bemis | GPUI Kit's own default icons, compiled in through the `gpui-kit-assets` crate | ISC; the Feather-derived icons MIT (texts below, under `gpui-kit-assets`) |
| Onest 2.001, weight 830, © 2021 The Onest Project Authors (https://github.com/simpals/onest) | the letters of the logo, as outlines: `tools/brand/letters.json` and what `tools/brand/make.py` draws from it (the font itself is not in the program) | SIL Open Font License 1.1 (https://openfontlicense.org) |
| BoltTorrent's logo and icons | `tools/brand/`, `crates/bolttorrent_desktop/icons/`, `crates/bolttorrent_desktop/assets/brand/`, `crates/bolttorrent_setup/assets/brand/`, `crates/bolttorrent_services/icons/`, `crates/bolttorrent_services/src/webui/assets/icon.svg`, `docs/media/logo-*.svg` | BoltTorrent's own work, GPL-3.0-or-later; the name and the logo are not licensed as trademarks (see `NOTICE`) |
| Search plugin helpers (`helpers.py`, `novaprinter.py`, `sbnova.py`) | `crates/bolttorrent_services/src/plugins/py/` | BoltTorrent's own work, GPL-3.0-or-later (written for BoltTorrent; not qBittorrent's files) |
| libxkbcommon and libxkbcommon-x11 1.9.2, © 2009-2012 Daniel Stone, 2012 Ran Benita, Intel Corporation and others (https://github.com/xkbcommon/libxkbcommon) | the AppImage and the archive for Linux, `lib/bolttorrent/`, unchanged, compiled by `tools/linux/pack/base.Containerfile` | MIT (text beside them, `share/doc/bolttorrent/LICENSE-libxkbcommon.txt`) |
| libxcb-xkb 1.13.1, © 2001-2006 Bart Massey, Jamey Sharp and Josh Triplett (https://gitlab.freedesktop.org/xorg/lib/libxcb) | the same | MIT (text in `tools/linux/pack/LICENSE-libxcb.txt`) |
| The AppImage runtime 20251108 (https://github.com/AppImage/type2-runtime), with squashfuse, libfuse, zstd, zlib and musl in it | the first part of the AppImage: a program of its own, which mounts the rest and starts BoltTorrent | MIT; squashfuse and zstd BSD, libfuse LGPL-2.1, zlib zlib, musl MIT (sources and how it is built: the same address) |

Downloaded at run time, not part of the repository or the installer:

| What | When | Licence |
| --- | --- | --- |
| "IP to Country Lite" database by [DB-IP](https://db-ip.com) | Monthly, only when peer countries are switched on (Settings → Connections) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| qBittorrent search plugins | Only the ones the user installs | Each plugin's own |
"""


def main():
    meta = json.load(open(sys.argv[1], encoding="utf-8-sig"))
    out = Path(sys.argv[2])
    pk = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    ws = set(meta["workspace_members"])
    roots = [i for i in ws if pk[i]["name"] in SHIPPED]
    seen, stack = set(), list(roots)
    while stack:
        i = stack.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if {k["kind"] for k in d["dep_kinds"]} - {"dev"}:
                stack.append(d["pkg"])

    # A crate kept in vendor/ with a small change is still somebody else's.
    theirs = lambda p: p["source"] is not None or "vendor" in Path(p["manifest_path"]).parts
    crates = sorted((pk[i] for i in seen if theirs(pk[i])),
                    key=lambda p: (p["name"].lower(), p["version"]))
    local = sorted((pk[i] for i in seen if not theirs(pk[i])), key=lambda p: p["name"])

    by_text = collections.OrderedDict()   # sha -> (text, [crate names])
    missing = []
    for p in crates:
        root = Path(p["manifest_path"]).parent
        files = sorted(f for f in root.iterdir() if f.is_file() and LICENSE_FILE.match(f.name))
        if p.get("license_file"):
            lf = root / p["license_file"]
            if lf.is_file() and lf not in files:
                files.append(lf)
        if not files:
            missing.append(p)
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            # Same licence, different copyright lines: the text is kept once and each crate's
            # own copyright lines are listed with it, so every notice is still reproduced.
            lines = text.split("\n")
            own = [ln.strip() for ln in lines if COPYRIGHT.match(ln)]
            body = "\n".join(ln for ln in lines if not COPYRIGHT.match(ln)).strip()
            key = hashlib.sha256(re.sub(r"\s+", " ", body).encode()).hexdigest()
            entry = by_text.setdefault(key, [body, []])
            who = f"{p['name']} {p['version']}"
            entry[1].append(who + (": " + "; ".join(own) if own else ""))

    lic_count = collections.Counter(p.get("license") or "see licence file" for p in crates)
    L = []
    L.append("# Third-party notices\n")
    L.append("BoltTorrent is licensed under the GNU General Public License, version 3 or later (see `LICENSE` "
             "and `NOTICE`); the engine crates that come from rqbit stay under the Apache License 2.0 "
             "(`LICENSE-APACHE`, and among the licence texts below). The "
             "programs built from this repository include the third-party components below, "
             "each under its own licence. This file is generated by `tools/third_party.py` from "
             "`cargo metadata`; regenerate it when dependencies change.\n")
    L.append(BUNDLED)
    L.append("## BoltTorrent's own crates and the rqbit fork\n")
    L.append("| Crate | Licence | Origin |\n| --- | --- | --- |")
    for p in local:
        origin = p.get("repository") or "BoltTorrent"
        L.append(f"| {p['name']} {p['version']} | {p.get('license')} | {origin} |")
    L.append("")
    L.append(f"## Crates from crates.io ({len(crates)})\n")
    L.append("By licence expression (as each crate declares it):\n")
    L.append("| Licence | Crates |\n| --- | --- |")
    for lic, n in lic_count.most_common():
        L.append(f"| {lic} | {n} |")
    L.append("")
    L.append("<details>\n<summary>Every crate, its version and licence</summary>\n")
    L.append("| Crate | Version | Licence | Repository |\n| --- | --- | --- | --- |")
    for p in crates:
        L.append(f"| {p['name']} | {p['version']} | {p.get('license') or 'see licence file'} | "
                 f"{p.get('repository') or ''} |")
    L.append("\n</details>\n")
    if missing:
        L.append("Crates that ship no licence file of their own (their licence is the SPDX "
                 "expression above; the standard texts are in this file): " +
                 ", ".join(f"{p['name']} {p['version']}" for p in missing) + ".\n")
    L.append("## Licence texts\n")
    L.append("Each licence text as the crates ship it, given once, followed by the crates that "
             "carry it and their own copyright lines.\n")
    for n, (text, names) in enumerate(by_text.values(), 1):
        first = text.split("\n", 1)[0].strip()[:70] or "Licence"
        names = sorted(set(names))
        L.append(f"### {n}. {first}\n")
        L.append(f"Used by {len(names)} crate(s), with their copyright lines:\n")
        L.extend(f"- {x}" for x in names)
        L.append("")
        L.append("```text\n" + text.replace("```", "'''") + "\n```\n")
    out.write_text("\n".join(L), encoding="utf-8", newline="\n")
    print(f"{out}: {len(crates)} crates, {len(local)} local, {len(by_text)} distinct licence texts, "
          f"{len(missing)} crates without a licence file, {out.stat().st_size / 1e3:.0f} KB")


if __name__ == "__main__":
    main()
