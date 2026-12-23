"""Check every frame for clipping, sudden loss of the subject and flashes.

    py -3.12 edges.py                  every trophy whose edge pixels are drawn on in some frame
    py -3.12 edges.py whale ant        only these

Measure the silhouette using opaque pixels, so a glow cannot hide a missing object. A scene may squash
or hide its hero for a while, but not from one frame to the next: that is a hole in the drawing.
The flash check looks for pixels which change sharply and immediately change back.
"""
import os
import sys

import numpy as np
from rlottie_python import LottieAnimation

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import art  # noqa: E402
from kit import END  # noqa: E402

SIZE, LIMIT = 256, 24


def inspect(data, enters=False):
    """`enters`: it comes out of nothing, so the first frames may be empty."""
    a = LottieAnimation.from_data(data.decode())
    out = {}
    area, samples = [], []
    for t in range(END):
        image = a.render_pillow_frame(frame_num=t, width=SIZE, height=SIZE).convert("RGBA")
        alpha = np.asarray(image)[..., 3]
        area.append(np.count_nonzero(alpha > 160))
        # rlottie gives premultiplied colours. Downsample before measuring to
        # avoid counting moving antialiased edges as flickering highlights.
        samples.append(np.asarray(image.convert("RGB").resize((96, 96)), dtype=np.int16))
        for side, line in (("top", alpha[0]), ("bottom", alpha[-1]), ("left", alpha[:, 0]), ("right", alpha[:, -1])):
            v = int(line.max())
            if v > out.get(side, (0, 0))[0]:
                out[side] = (v, t)
    for side, (v, t) in out.items():
        if v > LIMIT:
            yield f"{side} alpha {v} at frame {t}"
    begin = 30 if enters else 0
    smallest = begin + int(np.argmin(area[begin:]))
    if area[smallest] < np.median(area) * 0.12:
        yield f"nothing left at frame {smallest}"
    usual = np.median(area)
    drops = [(area[t] - area[t - 1]) / usual if t or not enters else 0 for t in range(END)]
    worst = int(np.argmax(np.abs(drops)))
    if abs(drops[worst]) > 0.25:
        yield f"silhouette jumps by {drops[worst]:+.0%} at frame {worst}"
    flash = []
    for t, frame in enumerate(samples):
        before, after = samples[t - 1], samples[(t + 1) % END]
        changed = np.minimum(abs(frame - before), abs(frame - after)).max(axis=2) > 58
        restored = abs(before - after).max(axis=2) < 16
        flash.append(np.mean(changed & restored))
    # A fast shake or spin gives some of this by itself: two to four percent in Telegram's own gifts.
    if max(flash) > 0.045:
        yield f"check flash at frame {np.argmax(flash)} ({max(flash):.2%})"


if __name__ == "__main__":
    bad = 0
    keys = sys.argv[1:] or art.ALL
    for key in keys:
        got = [x for act in art.files(key).values() for x in inspect(art.build(key, act).data(), act == "in")]
        if got:
            bad += 1
            print(f"{key:15}", "  ".join(got))
    print(f"{bad} of {len(keys)} need review ({len(keys) * END} frames)")
    sys.exit(bool(bad))
