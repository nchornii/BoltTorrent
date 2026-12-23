"""Things several trophies share: turning slabs, pedestals, laurels, ribbons, numbers, flames."""
import math
import os

from kit import *  # noqa: F403

FONTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fonts")
FONT = os.path.join(FONTS, "Bungee-Regular.ttf")
CX = 256


def keyed(*keys):
    """A function of the frame through (frame, value[, ease]) points, eased like K."""
    ks = [(k[0], k[1], k[2] if len(k) > 2 else "io") for k in keys]

    def bez(e, x):
        a, b, c, d = EASE[e]
        lo, hi = 0.0, 1.0
        for _ in range(24):
            m = (lo + hi) / 2
            if 3 * (1 - m) ** 2 * m * a + 3 * (1 - m) * m * m * c + m ** 3 < x:
                lo = m
            else:
                hi = m
        m = (lo + hi) / 2
        return 3 * (1 - m) ** 2 * m * b + 3 * (1 - m) * m * m * d + m ** 3

    def at(t):
        if t <= ks[0][0]:
            return ks[0][1]
        for (t0, v0, e), (t1, v1, _) in zip(ks, ks[1:]):
            if t <= t1:
                return lerp(v0, v1, bez(e, (t - t0) / (t1 - t0))) if EASE[e] else v0
        return ks[-1][1]
    return at


def turned(g, c, z, yaw, step=3):
    """A group on a slab's face: what is drawn in it (round the centre c) turns with the slab."""
    return g.group(pivot=c, d=B(lambda t: (z * math.sin(math.radians(yaw(t))), 0), step),
                   s=B(lambda t: (100 * math.cos(math.radians(yaw(t))), 100), step))


def slab(g, c, path, depth, yaw, mat, w=15, n=6, step=3):
    """A flat thing with thickness, turning round its upright axis; returns the group of its face.
    The face is the side toward the eye, so a whole turn shows the same face twice."""
    half = depth / 2
    sign = (lambda t: 1 if math.cos(math.radians(yaw(t))) >= 0 else -1)

    def slice_at(k):
        return g.group(pivot=c, d=B(lambda t: (k * half * sign(t) * math.sin(math.radians(yaw(t))), 0), step),
                       s=B(lambda t: (100 * max(abs(math.cos(math.radians(yaw(t)))), 0.02), 100), step))
    ks = [lerp(-1, 1, i / (n - 1)) for i in range(n)]
    for k in ks:
        slice_at(k).stroke(path, mat.dark, w)
    box = (path[0] if isinstance(path, list) else path).bbox()
    for i, k in enumerate(ks[:-1]):
        slice_at(k).fill(path, lin(*diag(box, 80), *(mat.side if i else [mix(s, mat.dark, 0.35) for s in mat.side])))
    return slice_at(1)


def relief(g, paths, mat, box=None, w=7, lift=True):
    """A raised sign on metal: its shadow, its face, its light edge."""
    if box is None:
        bs = [p.bbox() for p in paths]
        box = (min(b[0] for b in bs), min(b[1] for b in bs), max(b[2] for b in bs), max(b[3] for b in bs))
    if lift:
        g.stroke([p.move(2.5, 4) for p in paths], mat.dark, w + 6, o=38)
    g.stroke(paths, mix(mat.dark, "#000000", 0.16), w + 6)
    # Lighter than the metal round it, or it would not be read on a card.
    g.fill(paths, lin(*diag(box, 62), *[mix(c, mat.hi, 0.42) for c in mat.fill]))
    a, b = diag(box, 62)
    g.stroke(paths, lin(a, b, (0, mat.hi, 1), (0.45, mat.hi, 0.75), (1, mat.hi, 0.1)), 2.6)


def jewel(g, x, y, radius, colour, metal=GOLD, aspect=1):
    """A cabochon in a raised bezel with a bright patch in the lower half."""
    r = radius
    h = g.group(pivot=(x, y), s=(100, 100 * aspect))
    disc = ell(x, y, r)
    h.stroke(disc, metal.dark, r * 0.9)
    h.stroke(disc, lin((x, y - r), (x, y + r), metal.hi, metal.fill[1], metal.lo, metal.hi), r * 0.56)
    h.fill(disc, rad((x + 0.22 * r, y + 0.68 * r), r * 1.6,
                     mix(colour, "#ffffff", 0.64), colour, tone(colour, -0.24, 1, 16)))
    h.fill(ell(x - 0.32 * r, y - 0.42 * r, 0.41 * r, 0.24 * r, -26), "#ffffff")
    return h


def leaf(x, y, ang, l, wd):
    """A laurel leaf from its foot (x, y)."""
    p = Path([(0, 0, 0, 0, wd * 0.9, -l * 0.18), (0, -l, wd * 0.75, -l * 0.62, -wd * 0.75, -l * 0.62),
              ])
    p = Path([(0, 0, -wd * 0.95, -l * 0.2, wd * 0.95, -l * 0.2), (0, -l, wd * 0.7, -l * 0.66, -wd * 0.7, -l * 0.66)])
    return p.rot(ang, (0, 0)).move(x, y)


def laurel(g, c, r, mat, n=7, a0=96, a1=222, l=44, wd=21, w=6):
    """Two branches of leaves round a circle, from its foot up; angles of the left branch.
    Returns the leaves, left branch first."""
    every = []
    def branch(flip):
        items = []
        for i in range(n):
            k = i / (n - 1)
            a = math.radians(lerp(a0, a1, k))
            x, y = c[0] + r * math.cos(a), c[1] + r * math.sin(a)
            size = lerp(1.0, 0.78, k)
            head = math.degrees(a) + 180
            for out in (1, -1):
                items.append(leaf(x, y, head + out * 34 + (0 if out > 0 else 6), l * size, wd * size))
        items.append(leaf(c[0] + r * math.cos(math.radians(a1)), c[1] + r * math.sin(math.radians(a1)),
                          a1 + 180 + 10, l * 0.8, wd * 0.75))
        return [p.mirror(c[0]) for p in items] if flip else items
    for flip in (False, True):
        ls = branch(flip)
        every += ls
        g.stroke(ls, mat.dark, w * 2)
        for p in ls:
            box = p.bbox()
            g.fill(p, lin(*diag(box, 50), *mat.fill[:6]))
            g.stroke(p, mat.line[1], 2.4)
            g.stroke(p.inset(3.2), lin(*diag(box, 50), (0, mat.hi, 0.9), (0.6, mat.hi, 0)), 2.4)
    return every


def plinth(g, cx, y, w, h, mat, k=0.17, lip=10, r=0.0):
    """A round pedestal: its side and its top; y is the top's middle. `r`: how much wider at the foot."""
    rx, ry, bx = w / 2, w / 2 * k, w / 2 + r
    by = bx * k
    side = join(arc(cx, y, rx, ry, 180, 0, 4).reverse().reverse(), arc(cx, y + h, bx, by, 0, 180, 4))
    top = ell(cx, y, rx, ry)
    body(g, side, mat, ang=0, hi=0, lo=0, w=8)
    rim = arc(cx, y + h, bx - 5, by - 1, 12, 168, 4).move(0, -5)
    g.stroke(rim, mat.hi, 3.5, o=55)
    g.fill(top, lin((cx - rx, y - ry), (cx + rx, y + ry), *mat.fill[::-1]))
    g.stroke(top, lin((cx - rx, y), (cx + rx, y), *mat.line), 6)
    g.stroke(arc(cx, y, rx - 5, ry - 2.5, 20, 160, 4), mat.hi, 3, o=85)
    return side


def lathe(cx, profile, k=0.2, top=True):
    """The outline of a turned solid: `profile` is its right side from the top down, (radius, y[, 0: corner])."""
    right = spline(*[(cx + p[0], *p[1:]) for p in profile], closed=False)
    left = right.mirror(cx)
    r0, y0 = profile[0][:2]
    r1, y1 = profile[-1][:2]
    foot = arc(cx, y1, r1, r1 * k, 0, 180, 4)
    head = arc(cx, y0, r0, r0 * k * (1 if top else -1), 180, 360, 4)
    return join(right, foot, left, head)


def aurora(t, cy, r, colour):
    """Two curtains of polar light, moving independently behind the subject."""
    sky = t.layer("aurora").clip(ell(256, cy, r))
    for i, tint in enumerate((colour, "#9373ff")):
        def curtain(f, i=i):
            points = [(40 + 43 * j, cy - 10 + 56 * math.sin(j * 0.62 + 2.1 * i + TAU * f / END)
                       + 30 * math.cos(j + i + TAU * 2 * f / END)) for j in range(11)]
            return join(spline(*points, closed=False), poly((470, cy - r), (40, cy - r), closed=False))
        sky.fill(Morph(curtain, 9), lin((214, cy-r), (302, cy+57), (0, tint, 0), (0.72, tint, 0.46), (1, tint, 0.14)))


def flame_path(cx, y, w, h, t, seed=0.0, lean=0.0, lick=1.0, cycles=3):
    """A flame standing on (cx, y); it sways and licks, and closes its loop."""
    def s(c, ph):
        return math.sin(TAU * (c * t / END + ph + seed))
    tip = (cx + lean + w * (0.13 * s(cycles, 0) + 0.05 * s(cycles * 2, 0.3)) * lick,
           y - h * (1 + 0.07 * s(cycles + 1, 0.1) * lick))
    bl, br = 0.5 + 0.03 * s(cycles + 1, 0.4) * lick, 0.5 + 0.03 * s(cycles + 1, 0.9) * lick
    waist = w * 0.06 * s(cycles, 0.75) * lick
    return Path([
        (*tip, tip[0] - w * 0.02, tip[1] + h * 0.10, tip[0] + w * 0.04, tip[1] + h * 0.14),
        (cx + w * 0.30 + waist + lean * 0.5, y - h * 0.56, cx + w * 0.20 + waist + lean * 0.6, y - h * 0.72,
         cx + w * 0.40 + waist + lean * 0.4, y - h * 0.42),
        (cx + w * br, y - h * 0.24, cx + w * br, y - h * 0.35, cx + w * br, y - h * 0.09),
        (cx, y, cx + w * 0.30, y, cx - w * 0.30, y),
        (cx - w * bl, y - h * 0.24, cx - w * bl, y - h * 0.09, cx - w * bl, y - h * 0.37),
        (cx - w * 0.25 + waist + lean * 0.5, y - h * 0.60, cx - w * 0.38 + waist + lean * 0.4, y - h * 0.47,
         cx - w * 0.12 + waist + lean * 0.6, y - h * 0.73),
    ])


FIRE = ("#c93814", ["#ff3438", "#ff7b00", "#ffbc0a"], ["#ffe01e", "#fff681"], "#fffde6")
BLUE_FIRE = ("#2140b8", ["#3f6bff", "#4fa8ff", "#8be4ff"], ["#9ff0ff", "#e8fdff"], "#ffffff")


def flame(g, cx, y, w, h, fire=FIRE, seed=0.0, lean=0.0, step=5, line=8, halo=True, cycles=3):
    """A whole flame: halo, outline, body, heart."""
    dark, outer, inner, core = fire
    if halo:
        glow(g, (cx, y - h * 0.42), h * 0.95, outer[1], 0.42)
    m = Morph(lambda t: flame_path(cx, y, w, h, t, seed, lean, cycles=cycles), step)
    g.stroke(m, dark, line * 2 - 1)
    g.fill(m, lin((cx, y - h), (cx, y), *outer))
    g.stroke(m.inset(line * 0.6), lin((cx - w / 2, y - h), (cx + w / 2, y), (0, inner[1], 0.9), (0.6, inner[0], 0.2),
                                      (1, inner[0], 0)), 4)
    m2 = Morph(lambda t: flame_path(cx, y - h * 0.045, w * 0.62, h * 0.60, t, seed + 0.17, lean * 0.6, 1.2, cycles), step)
    g.fill(m2, lin((cx, y - h * 0.62), (cx, y), *inner))
    m3 = Morph(lambda t: flame_path(cx, y - h * 0.07, w * 0.32, h * 0.30, t, seed + 0.4, lean * 0.3, 1.3, cycles), step)
    g.fill(m3, core)


def hop(h=26, t0=14, air=34, squash=7, settle=True):
    """A hop with weight: crouch, flight, landing, a small ring after. Returns (offset, scale) as B."""
    up, land = t0, t0 + air

    def y(t):
        if t < up or t > land:
            return 0.0
        k = (t - up) / air
        return -h * 4 * k * (1 - k)

    # Keep launch, stretch and recovery on the same curve. A late squash after
    # take-off used to make the rim of a large cup jump several pixels in a frame.
    bend = keyed((0, 0), (max(5, up - 5), 0.46), (up + 5, -0.32),
                 (up + air / 2, 0), (land - 4, -0.31), (land + 5, 0.71),
                 (land + 16, -0.21 if settle else 0), (land + 32, 0))
    def s(t):
        v = squash * bend(t)
        return 100 + v, 100 - v
    return B(lambda t: (0, y(t)), 2), B(s, 2)


def ground(t, cx=256, y=486, r=120, o=34):
    """A soft shadow on the floor."""
    l = t.layer("shadow", pivot=(cx, y), s=(100, 14))
    l.fill(ell(cx, y, r), rad((cx, y), r, (0, "#000000", o / 100), (0.55, "#000000", o / 180), (1, "#000000", 0)))
    return l


# ---- things turned on a lathe, round the axis x = CX ------------------------------------------------

def flutes(g, prof, n, yaw, colour, o=40, w=3.5, step=4, phase=0.0):
    """Lines down a turned solid that travel as it turns. `prof`: (radius, y) from the top down."""
    for i in range(n):
        def at(t, a0=360 * i / n + phase):
            s = math.sin(math.radians(a0 + yaw(t)))
            return spline(*[(CX + r * s, y) for r, y in prof], closed=False)

        def show(t, a0=360 * i / n + phase):
            return o * clamp(math.cos(math.radians(a0 + yaw(t))) * 4)
        g.stroke(Morph(at, step), colour, w, o=B(show, step))


def on_front(g, cx, cy, r, yaw, step=4, a0=0.0):
    """A group that rides on the front of a turned solid of radius r."""
    a = (lambda t: math.radians(yaw(t) + a0))
    return g.group(pivot=(cx, cy), d=B(lambda t: (r * math.sin(a(t)), 0), step),
                   s=B(lambda t: (100 * max(math.cos(a(t)), 0), 100), step),
                   o=B(lambda t: 100 if math.cos(a(t)) > 0.02 else 0, 1))


def round_bands(mat):
    """A turned metal side, from its left edge to its right one."""
    f, lo = mat.fill, mat.lo
    if len(f) < 8:
        return [mix(f[-1], lo, 0.35), f[0], mix(f[0], mat.hi, 0.55), f[0], f[1], f[2], mix(f[2], lo, 0.5), f[2]]
    return [mix(f[0], lo, 0.45), f[1], f[3], f[2], f[4], f[5], f[7], f[2], f[1], f[7]]


def turnedsolid(g, prof, mat, k=0.2, up=0.35, down=0.6, dark=15):
    shape = lathe(CX, prof, k)
    x0, y0, x1, y1 = shape.bbox()
    g.stroke(shape, mat.dark, dark)
    g.fill(shape, lin((x0, y0), (x1, y0 + 30), *round_bands(mat)))
    g.fill(shape, lin((CX, y0), (CX, y1), (0, mat.hi, up), (0.3, mat.hi, 0), (0.6, mat.lo, 0), (1, mat.lo, down)))
    # The long strip lights follow the taper of the bowl and stem.
    g.fill(shape, lin((x0, y0), (x1, y0 + 14), (0, mat.hi, 0), (0.17, mat.hi, 0),
                      (0.18, mat.hi, 0.83), (0.21, mat.hi, 0.83), (0.22, mat.hi, 0),
                      (0.69, mat.lo, 0), (0.7, mat.lo, 0.48), (0.78, mat.lo, 0.18),
                      (0.79, mat.hi, 0.45), (0.81, mat.hi, 0.45), (0.82, mat.hi, 0)))
    return shape


def mouth(g, y, r, mat, k=0.2, inside="#7a3a04", lip=13):
    e = ell(CX, y, r, r * k)
    g.stroke(e, mat.dark, 15)
    g.fill(e, lin((CX - r, y), (CX + r, y), *mat.fill[::-1]))
    i = ell(CX, y + 1, r - lip, r * k - lip * 0.42)
    g.fill(i, lin((CX - r, y - r * k), (CX + r, y + r * k), mix(inside, "#000000", 0.3), inside, mix(inside, mat.fill[1], 0.4)))
    g.stroke(i, mat.line[1], 3)
    g.stroke(arc(CX, y, r - lip * 0.45, r * k - lip * 0.2, 25, 165, 4), mat.hi, 3.6, o=95)
