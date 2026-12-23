"""How much a trophy lives, in numbers that can be held against other animations.

    py -3.12 measure.py [key ...]                 every trophy (or those), the quietest first
    py -3.12 measure.py --files a.tgs b.tgs ...   the same for any Lottie files
    py -3.12 measure.py --json OUT.json           the numbers for a page

For each: `fill`, the longer side of the resting picture as a share of the canvas; `story`, how far the
silhouette goes from the resting one at its furthest (0: never leaves it, 1: nothing in common); `life`,
the share of the loop in which the picture moves visibly; `jolt`, the biggest single step between two
frames against the usual one (a cut or a flash stands out).
"""
import gzip
import json
import os
import sys

import numpy as np
from rlottie_python import LottieAnimation

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
SIDE, STEP = 128, 2


def look(data, rest=0):
    """The numbers of one animation (Lottie JSON as bytes)."""
    a = LottieAnimation.from_data(data.decode())
    count = a.lottie_animation_get_totalframe()
    shots = []
    for t in range(0, count, STEP):
        im = a.render_pillow_frame(frame_num=(rest + t) % count, width=SIDE, height=SIDE).convert("RGBA")
        shots.append(np.asarray(im, np.float32) / 255)
    solid = [s[..., 3] > 0.62 for s in shots]
    ys, xs = np.nonzero(shots[0][..., 3] > 0.62)
    fill = max(np.ptp(xs), np.ptp(ys)) / (SIDE - 1) if len(xs) else 0
    apart = [1 - (s & solid[0]).sum() / max((s | solid[0]).sum(), 1) for s in solid]
    steps = np.array([np.abs(shots[i] - shots[i - 1]).mean() for i in range(len(shots))])
    return dict(fill=round(float(fill), 3), story=round(float(max(apart)), 3), life=round(float((steps > 0.0035).mean()), 3),
                jolt=round(float(steps.max() / (np.percentile(steps, 80) + 1e-3)), 2), move=round(float(steps.mean() * 100), 2))


def main(args):
    if args[:1] == ["--files"]:
        rows = {os.path.basename(p): look(gzip.open(p, "rb").read()) for p in args[1:]}
    else:
        import art
        out = args[1] if args[:1] == ["--json"] else None
        keys = [] if out else args
        made = {k: art.build(k) for k in keys or art.ALL}
        rows = {k: look(t.data(), t.poster) for k, t in made.items()}
        if out:
            with open(out, "w") as f:
                json.dump(rows, f)
    for k, r in sorted(rows.items(), key=lambda kv: kv[1]["story"]):
        print(f"{k:28}" + "  ".join(f"{n} {v:5.2f}" for n, v in r.items()))
    mid = {n: np.median([r[n] for r in rows.values()]) for n in next(iter(rows.values()))}
    print(f"{'median of ' + str(len(rows)):28}" + "  ".join(f"{n} {v:5.2f}" for n, v in mid.items()))


if __name__ == "__main__":
    main(sys.argv[1:])
