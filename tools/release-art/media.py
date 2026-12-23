"""What the pictures of the releases up to 2.6 share: the pointer drawn into a film of the window, cuts, PNG and ffmpeg (render.py)."""
import shutil
import sys
import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageStat


def rounded_mask(size, radius, scale=4):
    """An anti-aliased rounded-rectangle mask (drawn big, then shrunk)."""
    w, h = size
    big = Image.new("L", (w * scale, h * scale), 0)
    ImageDraw.Draw(big).rounded_rectangle((0, 0, w * scale - 1, h * scale - 1),
                                          radius * scale, fill=255)
    return big.resize(size, Image.Resampling.LANCZOS)


def ffmpeg():
    ff = shutil.which("ffmpeg")
    if not ff:
        sys.exit("ffmpeg is not on PATH: the GIF, WebP and MP4 need it")
    return ff


def ui_palette(images):
    """256 colours for pictures of the window. A plain median cut counts pixels, and the few of the accent
    (a toggle, a chart's line, the bolt in the name) end up in a neighbour's colour; here they get a share."""
    parts = []
    for im in images:
        a = np.asarray(im.convert("RGB"))
        flat = a.reshape(-1, 3)
        strong = flat[flat.max(1).astype(int) - flat.min(1) > 50]
        parts.append(flat)
        if len(strong):
            parts.append(np.resize(strong, (max(len(strong), len(flat) // 8), 3)))
    px = np.concatenate(parts)
    px = px[: len(px) // 512 * 512].reshape(-1, 512, 3)
    return Image.fromarray(px).quantize(256, method=Image.Quantize.MEDIANCUT, kmeans=4, dither=Image.Dither.NONE)


def save_png(im, path, full=False):
    """UI pictures have few colours: a 256-colour palette without dither keeps text clean and
    the file a third of the size. `full` keeps every colour (the trophies need them)."""
    if full:
        im.save(path, optimize=True)
        return im
    im = im.convert("RGB")
    q = im.quantize(palette=ui_palette([im]), dither=Image.Dither.NONE)
    q.save(path, optimize=True)
    return q


def diff_level(a, b):
    """How different two frames are (0..255), on small grey copies."""
    sa = a.convert("L").resize((160, 100))
    sb = b.convert("L").resize((160, 100))
    return ImageStat.Stat(ImageChops.difference(sa, sb)).mean[0]


def crossfade_cuts(frames, n_fade, cut_level=9.0):
    """Every hard cut (frame much unlike the one before) fades in over n_fade frames."""
    out = list(frames)
    i = 1
    while i < len(out):
        if diff_level(frames[i - 1], frames[i]) > cut_level:
            before = frames[i - 1]
            for k in range(n_fade):
                j = i + k
                if j >= len(out):
                    break
                a = (k + 1) / (n_fade + 1)
                out[j] = Image.blend(before, frames[j], a)
            i += n_fade
        i += 1
    return out


def parse_pointer(s):
    """"0 700,600; 1800 983,214 click" -> [(ms, x, y, click)]."""
    out = []
    for part in filter(None, (p.strip() for p in (s or "").split(";"))):
        at, xy, *click = part.split()
        x, y = xy.split(",")
        out.append((int(at), float(x), float(y), bool(click)))
    return out


def pointer_at(path, t, glide=620):
    """Where the pointer is at `t` ms, and how long ago it clicked (None: not lately). It stands at a
    point and sets off so as to be at the next one on time."""
    x, y = path[0][1:3]
    since = None
    for at, nx, ny, click in path:
        if t >= at:
            x, y = nx, ny
            if click and t - at < 420:
                since = t - at
        elif t > at - glide:
            k = (t - (at - glide)) / glide
            k = 4 * k**3 if k < 0.5 else 1 - (-2 * k + 2) ** 3 / 2
            x, y = x + (nx - x) * k, y + (ny - y) * k
            break
        else:
            break
    return x, y, since


def draw_pointer(im, x, y, since, scale=1.5, ring=(110, 231, 183)):
    """The arrow of Windows (and a ring that opens where it clicked), drawn big and shrunk."""
    k = 4
    box = 96
    ox, oy = round(x) - box // 2, round(y) - box // 2
    tile = im.crop((ox, oy, ox + box, oy + box)).convert("RGBA").resize((box * k, box * k), Image.Resampling.LANCZOS)
    over = Image.new("RGBA", tile.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(over)
    cx = (x - ox) * k
    cy = (y - oy) * k
    if since is not None:
        p = since / 420
        r = (8 + 18 * (1 - (1 - p) ** 2)) * k
        d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=(*ring, round(230 * (1 - p))), width=3 * k)
    arrow = [(0, 0), (0, 16.5), (3.8, 12.9), (6.3, 18.6), (8.8, 17.5), (6.4, 11.9), (11.6, 11.9)]
    pts = [(cx + px * scale * k, cy + py * scale * k) for px, py in arrow]
    d.polygon(pts, fill=(255, 255, 255, 255))
    d.line(pts + [pts[0], pts[1]], fill=(24, 24, 27, 255), width=round(1.5 * k), joint="curve")
    tile = Image.alpha_composite(tile, over).resize((box, box), Image.Resampling.LANCZOS)
    out = im.copy()
    out.paste(tile.convert("RGB"), (ox, oy))
    return out
