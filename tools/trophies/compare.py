"""Holds the window's own player against rlottie (Telegram's): the same frames, side by side.

    $env:BOLTTORRENT_TROPHY_DUMP = "<dir>"
    cargo test --release -p bolttorrent-desktop dump_trophies -- --ignored --nocapture
    py -3.12 tools\\trophies\\compare.py <dir> [OUT.png]
"""
import glob
import gzip
import os
import sys

import numpy as np
from PIL import Image
from rlottie_python import LottieAnimation

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "bolttorrent_desktop", "assets", "trophies")
SIDE, BG = 256, np.array([24, 24, 26], np.float32)


def main(folder, out=None):
    rows, worst = [], []
    for path in sorted(glob.glob(os.path.join(ASSETS, "*.tgs"))):
        key = os.path.basename(path)[:-4]
        a = LottieAnimation.from_data(gzip.open(path, "rb").read().decode())
        row = []
        for t in (0, 37, 74, 111, 148, 179):
            raw = np.fromfile(os.path.join(folder, f"{key}-{t}.bgra"), np.uint8).reshape(SIDE, SIDE, 4).astype(np.float32)
            ours = raw[..., 2::-1] * raw[..., 3:] / 255 + BG * (1 - raw[..., 3:] / 255)
            ref = np.asarray(a.render_pillow_frame(frame_num=t, width=SIDE, height=SIDE).convert("RGBA"), np.float32)
            theirs = ref[..., :3] + BG * (1 - ref[..., 3:] / 255)
            diff = np.abs(ours - theirs).mean(axis=2)
            worst.append((diff.mean(), (diff > 48).mean() * 100, key, t))
            row += [ours, theirs]
        rows.append(np.hstack(row))
    worst.sort(reverse=True)
    for mean, share, key, t in worst[:12]:
        print(f"{key} @{t}: mean {mean:.2f} of 255, {share:.2f} % of pixels differ a lot")
    if out:
        names = [w[2] for w in worst]
        order = sorted(range(len(rows)), key=lambda i: names.index(sorted(set(names))[i]))[:8]
        Image.fromarray(np.vstack([rows[i] for i in order]).clip(0, 255).astype(np.uint8)).save(out)


if __name__ == "__main__":
    main(*sys.argv[1:])
