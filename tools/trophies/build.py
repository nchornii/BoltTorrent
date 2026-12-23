"""Writes every trophy into the window's assets as `<key>.tgs` (Lottie JSON, gzip: Telegram's own
format), and `<key>_in.tgs` beside it for one that has an entrance of its own; and checks what the
window's small player and Telegram expect of them.

    py -3.12 tools\\trophies\\build.py              all of them
    py -3.12 tools\\trophies\\build.py whale ant    only these
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import art  # noqa: E402
from kit import END, FPS, SIZE  # noqa: E402

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "bolttorrent_desktop", "assets", "trophies")
LIMIT = 64 * 1024       # Telegram's limit for an animated sticker
KNOWN = {"gr", "sh", "fl", "gf", "st", "gs", "tm", "tr"}


def kinds(items):
    for i in items:
        yield i["ty"]
        yield from kinds(i.get("it", []))


def check(key, doc, size):
    bad = []
    if size > LIMIT:
        bad.append(f"{size} bytes, more than {LIMIT}")
    if (doc["fr"], doc["op"], doc["w"], doc["h"]) != (FPS, END, SIZE, SIZE):
        bad.append("not 512 x 512, 60 fps, 180 frames")
    for l in doc["layers"]:
        if l["ty"] not in (3, 4):
            bad.append(f"layer type {l['ty']}")
        strange = set(kinds(l.get("shapes", []))) - KNOWN
        if strange:
            bad.append(f"shapes {strange}")
        if not 0 <= l["ip"] < l["op"] <= END:
            bad.append(f"layer {l['nm']} lives {l['ip']}..{l['op']}")
    return [f"{key}: {b}" for b in bad]


def main():
    only = sys.argv[1:]
    missing = [k for k in [*art.ORDER, *only] if k not in art.ALL]
    problems = [f"{k}: not drawn" for k in missing]
    os.makedirs(OUT, exist_ok=True)
    output = {}
    for key in only or art.ALL:
        if key not in art.ALL:
            continue
        for name, act in art.files(key).items():
            t = art.build(key, act)
            data = t.tgs()
            problems += check(name, t.lottie(), len(data))
            output[name] = data
    known = {name for key in art.ALL for name in art.files(key)}
    for name in os.listdir(OUT):
        if name.endswith(".tgs") and name[:-4] not in known:
            problems.append(f"{name}: no such trophy")
    # Validate the entire set before replacing anything. A failed morph must
    # leave the working collection intact for the running build.
    if problems:
        sys.exit("\n".join(problems))
    for key, data in output.items():
        with open(os.path.join(OUT, key + ".tgs"), "wb") as f:
            f.write(data)
    print(f"{len(output)} trophies, {sum(map(len, output.values())) // 1024} KB")


if __name__ == "__main__":
    main()
