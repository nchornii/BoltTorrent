"""Contact sheets of the trophies, drawn by rlottie (Telegram's own renderer).

    py -3.12 sheet.py OUT.png key [key ...]          one row of frames for each
    py -3.12 sheet.py --grid OUT.png                 the first frame of all, large and at the window's size
    py -3.12 sheet.py --film OUT.png key [@a @b]     one trophy: 24 frames in reading order, from the resting one
                                                     (or the frames from a to b, to look at one move closely)
                                                     key:in is how it comes, if it is drawn in two acts
"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw
from rlottie_python import LottieAnimation

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import art  # noqa: E402
from kit import END  # noqa: E402

DARK, LIGHT = (24, 24, 26), (244, 242, 236)


def frames(data, at, size):
    a = LottieAnimation.from_data(data.decode())
    return [a.render_pillow_frame(frame_num=t, width=size, height=size).convert("RGBA").copy() for t in at]


def on(img, bg):
    """On a plain ground. rlottie gives colours already multiplied by their alpha."""
    a = np.asarray(img, dtype=np.float32)
    out = a[..., :3] + np.array(bg, dtype=np.float32) * (1 - a[..., 3:] / 255)
    return Image.fromarray(np.clip(out + 0.5, 0, 255).astype(np.uint8), "RGB")


def strip(out, keys, size=256, n=8):
    rows = []
    for k in keys:
        tr = art.build(k)
        row = [on(f, DARK) for f in frames(tr.data(), [(tr.poster + round(180 * i / n)) % 180 for i in range(n)], size)]
        rows.append((k, row))
    im = Image.new("RGB", (n * size, len(rows) * size))
    d = ImageDraw.Draw(im)
    for y, (k, row) in enumerate(rows):
        for x, f in enumerate(row):
            im.paste(f, (x * size, y * size))
        d.text((6, y * size + 4), k, fill=(150, 150, 150))
    im.save(out)


def big(out, keys, at=(0,), size=512, cols=3):
    made = [(k, art.build(*(k.split(":") + [None])[:2])) for k in keys]
    cells = [(k, on(f, DARK)) for k, tr in made for f in frames(tr.data(), [(tr.poster + a) % 180 for a in at], size)]
    rows = -(-len(cells) // cols)
    im = Image.new("RGB", (min(cols, len(cells)) * size, rows * size))
    d = ImageDraw.Draw(im)
    for i, (k, f) in enumerate(cells):
        im.paste(f, (i % cols * size, i // cols * size))
        d.text((i % cols * size + 6, i // cols * size + 4), k, fill=(150, 150, 150))
    im.save(out)


def grid(out, size=190, cols=9):
    keys = list(art.ALL)
    rows = -(-len(keys) // cols)
    im = Image.new("RGB", (cols * size, rows * (size + 16) + 2 * 92 * -(-len(keys) // (cols * 2))), DARK)
    d = ImageDraw.Draw(im)
    made = {k: art.build(k) for k in keys}
    datas, rest = {k: m.data() for k, m in made.items()}, {k: m.poster for k, m in made.items()}
    for i, k in enumerate(keys):
        x, y = i % cols * size, i // cols * (size + 16)
        im.paste(on(frames(datas[k], [rest[k]], size)[0], DARK), (x, y))
        d.text((x + 6, y + size), k, fill=(150, 150, 150))
    y0 = rows * (size + 16)
    for half, bg in enumerate((DARK, LIGHT)):
        per = cols * 2
        for i, k in enumerate(keys):
            x, y = i % per * (size // 2), y0 + (half * -(-len(keys) // per) + i // per) * 92
            im.paste(Image.new("RGB", (size // 2, 92), bg), (x, y))
            im.paste(on(frames(datas[k], [rest[k]], 76)[0], bg), (x + 8, y + 8))
    im.save(out)


def film(out, key, a=0, b=END, size=250, cols=8, n=24, act=None):
    tr = art.build(key, act)
    at = [a + (b - a) * i / n for i in range(n)]
    im = Image.new("RGB", (cols * size, -(-n // cols) * size), DARK)
    d = ImageDraw.Draw(im)
    for i, (t, f) in enumerate(zip(at, frames(tr.data(), [(tr.poster + round(t)) % END for t in at], size))):
        x, y = i % cols * size, i // cols * size
        im.paste(on(f, DARK), (x, y))
        d.text((x + 6, y + 4), f"{key if not i else ''} {round(t)}", fill=(150, 150, 150))
    im.save(out)


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[0] == "--film":
        name, _, act = a[2].partition(":")
        film(a[1], name, *[int(k[1:]) for k in a[3:]], act=act or None)
        sys.exit()
    if a[0] == "--grid":
        grid(a[1])
    elif a[0] == "--big":
        big(a[1], [k for k in a[2:] if not k.startswith("@")], [int(k[1:]) for k in a[2:] if k.startswith("@")] or (0,))
    else:
        strip(a[0], a[1:])
