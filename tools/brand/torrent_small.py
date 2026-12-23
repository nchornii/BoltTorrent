"""The icon of a .torrent file at the small sizes, drawn to the pixels: there the render of `torrent_file.py` runs together,
and its dark sheet is lost on a dark Explorer. The same sheet and lightning, seen straight, the sheet lighter.
"""
from PIL import Image, ImageChops, ImageDraw, ImageFilter

import bolt

SS = 16
# size: the sheet (x0, x1, y0, y1, folded corner, radius), the lightning (left edge at its top, its width, where its left and
# right steps are, how far they stand out, where its left edge ends at the foot, the width there)
SHAPES = {
    16: ((2, 14, 0, 16, 4, 1.6), (6.0, 3.6, 9, 7, 4.6, 4.0, 3.0)),
    20: ((2, 18, 0, 20, 5, 2.0), (7.2, 4.4, 11, 9, 6.2, 4.8, 3.8)),
    24: ((3, 21, 0, 24, 6, 2.3), (9.2, 5.0, 13, 11, 7.0, 6.4, 4.4)),
    28: ((3, 25, 0, 28, 7, 2.6), (10.7, 5.9, 16, 12, 8.4, 7.3, 5.2)),
    32: ((3, 29, 0, 32, 8, 3.0), (12.2, 6.8, 18, 14, 9.8, 8.2, 6.0)),
    40: ((4, 36, 0, 40, 10, 3.6), (15.4, 8.6, 22, 17, 12.2, 10.2, 7.6)),
}


def draw(n):
    (x0, x1, y0, y1, f, r), (top, w, m2, m1, step, foot, wf) = SHAPES[n]

    def mask(*shapes):
        im = Image.new("L", (n * SS, n * SS))
        d = ImageDraw.Draw(im)
        for s in shapes:
            d.polygon([(x * SS, y * SS) for x, y in (bolt.flat(s, 16) if len(s[0]) == 3 else s)], fill=255)
        return im.resize((n, n), Image.Resampling.BOX)

    def shade(a, b):
        """From the upper edge to the lower."""
        im = Image.new("RGB", (1, n))
        ca, cb = ([int(h[i:i + 2], 16) for i in (1, 3, 5)] for h in (a, b))
        for y in range(n):
            im.putpixel((0, y), tuple(round(p + (q - p) * y / (n - 1)) for p, q in zip(ca, cb)))
        return im.resize((n, n))
    sheet = [(x0, y0, r), (x1 - f, y0, .4), (x1, y0 + f, .4), (x1, y1, r), (x0, y1, r)]
    # its left edge falls from `top` at the upper edge to the step at m2, then from there to `foot`
    lean = (top - foot + step) / (y1 - y0)
    ax = top - lean * (m2 - y0)
    bx = top + w - lean * (m1 - y0)
    q = n * .018
    lightning = [(top, y0, 0), (top + w, y0, 0), (bx, m1, q), (bx + step, m1, q * 1.4), (foot + wf, y1, 0), (foot, y1, 0), (ax + step, m2, q), (ax, m2, q * 1.4)]
    whole, bright = mask(sheet), mask(lightning)
    out = shade("#5C5C61", "#414145")
    if n >= 24:  # the lit edge
        e = 1
        inner = mask([(x0 + e, y0 + e, r - e), (x1 - f - .4, y0 + e, .3), (x1 - e, y0 + f + .4, .3), (x1 - e, y1 - e, r - e), (x0 + e, y1 - e, r - e)])
        out.paste(shade("#85858B", "#56565B"), mask=ImageChops.subtract(whole, inner))
    # the light on the sheet
    near = bright.filter(ImageFilter.GaussianBlur(n * .07)).point(lambda v: min(255, int(v * .5)))
    out.paste(Image.new("RGB", (n, n), "#8D9713"), mask=near)
    # the folded corner, a pixel of shadow under it
    fold = [(x1 - f, y0, .2), (x1, y0 + f, .2), (x1 - f, y0 + f, n * .05)]
    under = mask([(x - (.9 if n >= 24 else .7), y + (.9 if n >= 24 else .7), k) for x, y, k in fold])
    out.paste(Image.new("RGB", (n, n), "#232326"), mask=under.point(lambda v: int(v * .75)))
    out.paste(shade("#B4B4BA", "#4C4C52"), mask=mask(fold))
    out.paste(Image.new("RGB", (n, n), bolt.LEMON), mask=bright)
    if n >= 24:  # hot in its middle
        core = ImageChops.multiply(bright.filter(ImageFilter.GaussianBlur(n * .035)), bright).point(lambda v: max(0, int((v - 190) * 3)))
        out.paste(Image.new("RGB", (n, n), "#F3FC62"), mask=core)
    out = out.convert("RGBA")
    out.putalpha(whole)
    return out
