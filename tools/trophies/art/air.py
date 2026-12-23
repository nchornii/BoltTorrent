"""Air and network: found by a peer, a day, a week and a month on air, 25 and 100 peers at once. The pin
strikes the map that has just sprung open, the radio finds its song, the microphone is put up and goes on air, the
satellite unfolds as the moon grows full, two friends look out from behind the first one, a crowd tosses its king."""
from functools import cache

from space import *  # noqa: F403
from acting import _shear
from art import trophy

INK = "#2b1230"


# ---- helpers -----------------------------------------------------------------------------------------

class Beat(B):
    """Like B, but every stretch has a step of its own: Beat(fn, (0, 6), (24, 2), (100, 4)). The keys are
    what a file weighs, so the event gets them and the rest does not."""

    def __init__(self, fn, *spans):
        super().__init__(fn)
        self.spans = spans

    def map(self, f):
        return Beat(lambda t: f(self.fn(t)), *self.spans)

    def frames(self):
        for (a, step), (b, _) in zip(self.spans, (*self.spans[1:], (END, 1))):
            yield from range(a, b, step)
        yield END


class Flex(Morph):
    """The same for a path that changes."""

    def __init__(self, fn, *spans):
        super().__init__(fn)
        self.spans = spans

    def frames(self):
        return list(Beat(None, *self.spans).frames())

    def _with(self, f):
        return Flex(lambda t: f(self.fn(t)), *self.spans)


def trail(drive, k=0.04, c=0.12, gain=1.0, end=16):
    """What hangs loosely on something that moves by drive(f), degrees or pixels: how far it swings out of
    place, always late and past the mark. k: how stiff it is, c: how soon it stops."""
    x = v = 0.0
    table = [0.0]
    for f in range(END):
        v += -k * x - c * v - gain * (drive(f + 1) - 2 * drive(f) + drive(max(f - 1, 0)))
        x += v
        table.append(x)
    return lambda f: table[round(clamp(f, 0, END))] * (1 - smooth((f - END + end) / end))


def blinks(*at):
    """How far the eyes are shut, 0 to 1, with a blink at each of the frames."""
    return lambda f: max(smooth((f - a) / 4) * (1 - smooth((f - a - 6) / 6)) for a in at)


def eyes(g, c, gap, rx, ry, look, shut, glad=None, wide=None, ink=INK, w=6, step=2):
    """Two eyes round c. look(f): (dx, dy); shut(f): 0..1; wide(f): 1 = as drawn; glad(f): they are
    two happy arches while it is true."""
    wide = wide or (lambda f: 1.0)
    for s in (-1, 1):
        p = (c[0] + s * gap, c[1])
        e = g.group(pivot=p, d=B(look, 3), s=B(lambda f: (100 * wide(f), 100 * wide(f) * (1 - 0.92 * shut(f))), step),
                    o=B(lambda f: 0 if glad(f) else 100, 1) if glad else 100)
        e.fill(ell(*p, rx, ry), ink)
        e.fill(ell(p[0] - rx * 0.28, p[1] - ry * 0.42, rx * 0.40, ry * 0.33), "#ffffff")
        if glad:
            g.group(pivot=p, o=B(lambda f: 100 if glad(f) else 0, 1)).stroke(
                arc(p[0], p[1] + ry * 0.45, rx * 1.2, ry * 0.9, 200, 340, 4), ink, w)


def mouth_of(g, x, y, w, gape, narrow=None, ink=INK, line=5, spans=((0, 3),)):
    """A mouth that is a smiling line at gape 0 and a laugh at 1; narrow(f) draws the corners in (an «o»)."""
    narrow = narrow or (lambda f: 0.0)

    def lips(f):
        q, a = gape(f), w * (1 - 0.5 * narrow(f))
        top, low = lerp(0.72, 0.18 - 0.9 * narrow(f), q) * w, lerp(0.72, 2.0, q) * w
        in_, out = a * lerp(0.62, 0.55, q), a * lerp(0.62, 1.02, q)
        return Path([(x - a, y, x - out, y + low, x - in_, y + top), (x + a, y, x + in_, y + top, x + out, y + low)])
    m = Flex(lips, *spans)
    g.fill(m, ink, o=B(lambda f: 100 if gape(f) > 0.03 else 0, 1))
    g.fill(Flex(lambda f: ell(x, y + 1.16 * w * gape(f), 0.56 * w * (1 - 0.5 * narrow(f)) * gape(f), 0.30 * w * gape(f)), *spans), "#ff6f8e",
           o=B(lambda f: 100 if gape(f) > 0.25 else 0, 1))
    g.stroke(m, ink, line)


class Upright:
    """A thing built of upright planes (a set, a clock, a scroll, a letter box) that turns as one round the axis
    through c. Whatever lies in one plane goes into one group, which is turned and slanted as that plane is seen: the
    drawing itself is written once, and a hundred things on it weigh no more than one.

    Points are given as on paper: at rest, seen from the front, what stands on the plane z = `front` is where it
    was drawn. z goes towards the eye."""

    def __init__(self, yaw, pitch=None, c=(CX, 300), front=0.0, step=9, tilt=PITCH):
        self.yaw, self.pitch, self.c, self.front, self.step, self.tilt = yaw, pitch or (lambda f: tilt), c, front, step, tilt

    def at(self, f, x, y, z=None):
        """Where a point is seen."""
        a, p, x, z = self.yaw(f), self.pitch(f), x - self.c[0], self.front if z is None else z
        return (self.c[0] + x * cos(a) + z * sin(a),
                self.c[1] + (y - self.c[1]) * cos(p) / cos(self.tilt) + (z * cos(a) - x * sin(a)) * sin(p) - self.front * sin(self.tilt))

    def on(self, path, z=None, step=None):
        """A path in the plane z, point by point: for what changes its shape there."""
        return Morph(lambda f: path.at(f).map(lambda x, y: self.at(f, x, y, z)), step or self.step)

    def _moves(self, az, o):
        """The plane that stands at `az` degrees to the front, through the point o = (x, z) of the ground: how its
        middle goes, how it is slanted, how it is narrowed."""
        def go(f):
            x, y = self.at(f, self.c[0] + o[0], self.c[1], o[1])
            return x - self.c[0], y - self.c[1]

        def slant(f):
            return _shear(-math.tan(math.radians(self.yaw(f) + az)) * sin(self.pitch(f)))

        def narrow(f):
            return 100 * cos(self.yaw(f) + az), 100 * cos(self.pitch(f)) / cos(self.tilt)
        st = self.step
        return (dict(pivot=self.c, d=B(go, st), r=B(lambda f: -slant(f)[2], st), s=B(lambda f: (100 * slant(f)[1], 100 / slant(f)[1]), st)),
                dict(pivot=self.c, r=B(lambda f: -slant(f)[0], st), s=B(narrow, st)))

    def plane(self, g, z=None, az=0.0, o=None):
        """A group for all that is drawn on one plane. o: a point of the ground it goes through, z: how far it
        stands before that."""
        a, b = self._moves(az, self._foot(z, az, o))
        return g.group(**a).group(**b)

    def _foot(self, z, az, o):
        z = (self.front if z is None else z) if o is None else z or 0.0
        x0, z0 = o or (0.0, 0.0)
        return x0 + z * sin(az), z0 + z * cos(az)

    def sheet(self, t, name, parent, z=None, az=0.0, o=None, **kw):
        """The same as a layer of its own, for what needs a clip."""
        a, b = self._moves(az, self._foot(z, az, o))
        return t.layer(name, t.null(name + " plane", parent, **a), **b, **kw)

    def deep(self, g, z, z0=None, az=0.0):
        """A group in the plane group g, `z` before the axis where g itself stands at z0: what lies deeper slides."""
        z0 = self.front if z0 is None else z0

        def off(f):
            a, p = self.yaw(f) + az, self.pitch(f)
            return (z - z0) * math.tan(math.radians(a)), (z - z0) * sin(p) * cos(self.tilt) / cos(p) / cos(a)
        return g.group(d=B(off, self.step))

    def block(self, g, path, z0, z1, mat, side=None, w=15, n=7, at=None, az=0.0):
        """A flat shape with thickness, from z0 to z1, in the plane group g that stands at `at`: its dark edge and
        its sides. The face is drawn over it by the caller."""
        at = self.front if at is None else at
        zs = [lerp(z0, z1, i / (n - 1)) for i in range(n)]
        for z in zs[::2] if n > 4 and n % 2 else zs:
            self.deep(g, z, at, az).stroke(path, mat.dark, w)
        x0, y0, x1, y1 = (path[0] if isinstance(path, list) else path).bbox()
        for z in zs[:-1]:
            self.deep(g, z, at, az).fill(path, side or lin((x0, y0), (x1, y1), *mat.side))


def beats(t, a, b, n=3, calm=None):
    """The frames of something that has a move of its own from a to b on the way in, and only sways after that."""
    return sorted({0, *range(a, b, n), b, *range(b, END, 12), END}) if t.enters else calm or swing()


# ---- found by a peer ---------------------------------------------------------------------------------

@trophy("first_incoming", fit=(0.98, (256, -160)), acts=True)
def found(t):
    """A folded map falls and springs open, the way runs from the house to the target, and the pin strikes it like a dart."""
    down, opens, runs, hit = 12, 14, 36, 72
    LONG, D, LOOK, FAR = 131.6, 133, 27, 1200          # a leaf of the map, half its depth, how far from above it is seen
    yaw = add(come(t, (0, -74), (down, -46), (opens + 18, 5), (opens + 30, -2), (opens + 40, 0), (END, 0)), t.live(sway(11)))
    clap = come(t, (0, 0), (hit, 0, "out"), (hit + 6, 1), (hit + 17, -0.34), (hit + 28, 0.32), (hit + 40, -0.1), (hit + 52, 0), (END, 0))
    dent = come(t, (0, 0), (hit, 0, "out"), (hit + 4, 1), (hit + 15, -0.6), (hit + 26, 0.3), (hit + 38, 0), (END, 0))
    fold = come(t, (0, 85), (opens, 85, "io"), (opens + 14, 7), (opens + 22, 20), (opens + 31, 13), (opens + 39, 14.6), (END, 14.6))
    lift = t.live(sway(2.2, 1, 0.3))

    @cache
    def leaves(f):
        """The four edges of the zigzag from left to right: how far from the middle and how high each stands."""
        a, b, c = fold(f) - 24 * clap(f) - lift(f), fold(f) - 6 * dent(f), fold(f) + 24 * clap(f) + lift(f)
        x1, x2, h1 = -LONG * cos(b) / 2, LONG * cos(b) / 2, LONG * sin(b)
        return (x1 - LONG * cos(a), h1 - LONG * sin(a)), (x1, h1), (x2, 0.0), (x2 + LONG * cos(c), LONG * sin(c))

    def spot_(f, u, v, up=0.0):
        """Where a point of the map is seen: u along it, 0 to 3, a fold at each whole number; v from the far edge to the near one.
        Returns x, y and how large things are there."""
        i = min(max(int(u), 0), 2)
        (xa, ha), (xb, hb) = leaves(f)[i:i + 2]
        x, h, z = lerp(xa, xb, u - i), lerp(ha, hb, u - i) + up, (2 * v - 1) * D
        a, b = cos(yaw(f)), sin(yaw(f))
        x, z = x * a + z * b, z * a - x * b
        k = FAR / (FAR - z * cos(LOOK) - h * sin(LOOK))
        return 256 + x * k, 404 + (z * sin(LOOK) - h * cos(LOOK)) * k, k
    calmly = sorted({*range(0, opens + 40, 3), 60, *range(hit, hit + 20, 3), *range(hit + 20, hit + 54, 5), 134, 146, 158, 170, END}) if t.enters else swing()

    def on_map(draw):
        return Morph(lambda f: draw(lambda u, v: spot_(f, u, v)[:2]), calmly)
    size = come(t, (0, 0, "out"), (down - 3, 1), (END, 1))
    high = come(t, (0, -150), (down, 0, "out"), (down + 1, 0), (END, 0))
    root = pose(t, "map root", None, (256, 440), d=lambda f: (0, high(f)), k=size, squash=come(t, (0, 0), (down, 0, "out"), (down + 3, 0.07), (down + 9, -0.03), (down + 15, 0), (END, 0)), step=beats(t, 0, down + 15, 2))
    shadow_of(t, 474, 196, wide=(lambda f: 0.36 + 0.64 * smooth((f - opens) / 16) - 1) if t.enters else None, height=(lambda f: high(f)) if t.enters else None)
    m = t.layer("map", root)
    # Only the four outer corners are rounded: a fold that opens flat would lose its vertex.
    whole = on_map(lambda p: poly(*[(*p(i, 0), 5 if i in (0, 3) else 0) for i in range(4)], *[(*p(i, 1), 5 if i in (0, 3) else 0) for i in (3, 2, 1, 0)]))
    m.group(d=(0, 10)).paint(whole, ("#123a2a", 100, 17), "#c9b27c")
    m.stroke(whole, "#123a2a", 15)
    rest = (lambda u, v: spot_(0 if not t.enters else END, u, v)[:2])
    for i, cols in enumerate((("#a4ec9c", "#63cb7c"), ("#5cc075", "#37925a"), ("#a4ec9c", "#63cb7c"))):
        m.fill(on_map(lambda p, i=i: poly(p(i, 0), p(i + 1, 0), p(i + 1, 1), p(i, 1))), lin(rest(i, 0), rest(i + 1, 1), *cols))
    ink = t.layer("ink", root).clip(whole)

    def line(*uv):
        return on_map(lambda p: spline(*[p(*q) for q in uv], closed=False))
    for uv in (((2.08, 0.06), (2.92, 0.06), (2.92, 0.40), (2.08, 0.40)), ((0.10, 0.68), (0.62, 0.70), (0.66, 0.96), (0.08, 0.96)), ((1.10, 0.05), (1.62, 0.05), (1.60, 0.26), (1.10, 0.26))):
        ink.fill(on_map(lambda p, uv=uv: poly(*[p(*q) for q in uv], r=9)), "#fbeab2", o=88)
    ink.paint(line((-0.05, 0.42), (0.35, 0.34), (0.72, 0.60), (1.08, 0.62), (1.36, 0.88), (1.60, 1.06)), ("#2a7ad6", 100, 25), ("#6cc3ff", 100, 15))
    for i in (1, 2):
        ink.stroke(on_map(lambda p, i=i: poly(p(i, 0), p(i, 1), closed=False)), "#ffffff" if i == 2 else "#123a2a", 4, o=55)
    ink.stroke(on_map(lambda p: poly(*[p(u, 0.045) for u in (0.045, 1, 2, 2.955)], *[p(u, 0.955) for u in (2.955, 2, 1, 0.045)])), "#f3ffe9", 4, o=80)
    # The way to you, from the little house to the target.
    AIM = (1.5, 0.655)
    road = line((2.62, 0.70), (2.30, 0.88), (1.98, 0.70), (1.74, 0.80), AIM)
    trim = dict(trim=(0, K((0, 0, "hold"), (runs, 0, "io"), (runs + 20, 100, "hold"), (END, 100)))) if t.enters else {}
    for col, w in (("#ffffff", 14), ("#e8313d", 7.5)):
        g = ink.group(o=K((0, 0, "hold"), (runs, 0, "lin"), (runs + 1, 100, "hold"), (END, 100))) if t.enters else ink
        g.stroke(road, col, w, **trim)
    tip = (256, 408)

    def aim_at(f):
        x, y, _ = spot_(f, *AIM)
        return x - tip[0], y - tip[1]
    pops = (lambda f, h=come(t, (0, 0), (runs + 14, 0, "out"), (runs + 21, 1.2), (runs + 28, 1), (END, 1)): (100 * h(f),) * 2)
    ring_ = t.layer("spot", root, pivot=tip, d=B(aim_at, calmly), s=B(pops, beats(t, runs + 14, runs + 28, 2)))
    ring_.fill(ell(*tip, 50, 21), "#7a0f22")
    ring_.fill(ell(*tip, 43, 17), "#ffffff")
    ring_.fill(ell(*tip, 28, 11), "#e8313d")
    ring_.fill(ell(*tip, 13, 5), "#5c0a18")

    # What stands on the map pops up out of it, and jumps when the pin strikes.
    def standing(name, u, v, draw, born, lag, h):
        def hop_(f):
            if not t.enters:
                return 0.0
            q = (f - hit - lag) / 22
            if 0 < q < 1:
                return -h * 4 * q * (1 - q)
            q = (q - 1) / 0.6
            return -h * 0.3 * 4 * q * (1 - q) if 0 < q < 1 else 0.0
        up = come(t, (0, 0), (born, 0, "out"), (born + 8, 1.2), (born + 15, 0.94), (born + 21, 1), (END, 1))
        when = sorted({*calmly, *range(born, born + 21, 2), *range(hit, hit + 40, 3)}) if t.enters else calmly
        l = t.layer(name, root, pivot=(0, 0), ip=born if t.enters else 0, d=B(lambda f: (spot_(f, u, v)[0], spot_(f, u, v)[1] + hop_(f)), when),
                    s=B(lambda f: (100 * spot_(f, u, v)[2] * up(f) ** 0.5, 100 * spot_(f, u, v)[2] * up(f)), when),
                    r=B(add(lambda f: 12 * ring(f, hit + lag, 1, 30, 0.06) if t.enters else 0.0, t.live(sway(2.5, 1, 0.1 * u))), when))
        draw(l)

    def tree(k):
        def draw(l):
            green = enamel("#1f9e63")
            l.fill(ell(3, 1, 17 * k, 7 * k), "#0c2c1e", o=42)
            l.stroke(poly((0, 0), (0, -14 * k), closed=False), "#5b2a0c", 9 * k)
            crown = spline((0, -58 * k), (17 * k, -38 * k), (19 * k, -17 * k), (0, -9 * k), (-19 * k, -17 * k), (-17 * k, -38 * k))
            l.stroke(crown, green.dark, 11)
            body(l, crown, green, w=3, edge=3.4)
        return draw

    def house(l):
        """Four walls and a roof that turn with the map."""
        view = (lambda f: View(yaw(f) - 26, LOOK, c=(0, -3)))
        wall = Mat(["#5c1430"], ["#fff3dd", "#f7dfba", "#dcb07c"], "#ffffff", "#a4683c", ["#e9c79a", "#c99a66"], ["#a87646", "#e0b98a", "#fbe6c6", "#fff6e4"])
        tiles = Mat(["#5c1430"], ["#ffb36b", "#f0672c", "#c23a1c"], "#ffe0b8", "#8a2410", ["#d04a1e", "#9a2c12"], ["#9a2c12", "#d8491d", "#f7803f", "#ffb36b"])
        l.fill(ell(4, 2, 30, 11), "#0c2c1e", o=42)

        def door(i, h, lay):
            if i == 0:
                h.fill(lay(rrect(-6.5, -5, 13, 20, 3)), "#5c1430")
            elif i == 2:
                h.fill(lay(rrect(-6, -7, 12, 11, 2)), "#5c1430")
        solid3(l, box(-19, -30, -17, 19, 0, 17), view, wall, w=12, step=calmly, on=door, edge=0, gain=1.3, level=0.5)
        a, b, c, d, e, f_ = (-26, -27, 23), (26, -27, 23), (26, -27, -23), (-26, -27, -23), (0, -56, 23), (0, -56, -23)
        solid3(l, outward([[a, b, e], [d, c, f_], [a, e, f_, d], [b, c, f_, e], [a, b, c, d]], (0, -36, 0)), view, tiles, w=11, step=calmly, edge=2.4, gain=1.2, level=0.5, edge_o=80)
    standing("tree", 0.28, 0.20, tree(0.98), opens + 14, 3, 34)
    standing("house", 2.62, 0.62, house, opens + 18, 4, 30)
    standing("tree", 0.86, 0.94, tree(1.05), opens + 22, 6, 38)

    # The pin comes from far above, small, going round, and turns its point down.
    comes = hit - 26
    ip = comes if t.enters else 0
    away = come(t, (0, 1), (comes, 1, "out"), (hit - 13, 0.80, "in"), (hit, 0), (END, 0))
    turn = add(come(t, (0, -430), (comes, -430, "out"), (hit - 3, -8), (hit + 6, 5), (hit + 18, 0), (END, 0)), t.live(sway(15)))
    k_ = come(t, (0, 0), (comes, 0, "out"), (hit - 13, 0.50, "in"), (hit, 0.885), (END, 0.885))
    bend = add(come(t, (0, 0), (hit - 13, 0.04, "in"), (hit - 1, -0.07), (hit + 4, 0.09), (hit + 13, -0.04), (hit + 23, 0.015), (hit + 34, 0), (END, 0)), t.live(sway(0.013, 2, 0.1)))
    lean = come(t, (0, 0), (hit, 0), (END, 0)) if not t.enters else (lambda f: 0.15 * ring(f, hit + 1, 1, 13, 0.06))
    aim = add(come(t, (0, 40), (comes, 40), (hit - 13, 20, "in"), (hit, -5, "out"), (hit + 7, 0), (END, 0)), t.live(sway(1.6, 1, 0.04)))
    path = (lambda f: (aim_at(f)[0] + 118 * away(f), aim_at(f)[1] - 222 * away(f) + 9 * dent(f)))
    every = sorted({*range(comes, hit, 2), hit - 1, *range(hit, hit + 40, 2), *range(hit + 40, END, 10), END}) if t.enters else swing()
    sh = t.layer("pin shadow", root, pivot=tip, ip=ip, d=B(aim_at, calmly), s=B(lambda f: (100 - 72 * away(f),) * 2, every), o=B(lambda f: 70 - 58 * away(f), every))
    sh.fill(ell(264, 411, 25, 9), "#3a0712", o=75)
    if t.enters:
        burst(t, None, (256, 300), 6, hit, hearts(21), power=216, up=0.86, spread_=214, dur=62, seed=11, stagger=0.4, fall=0.16, turn=60)
    pin_ = pose(t, "pin", None, tip, d=path, r=aim, lean=lean if t.enters else None, squash=bend, k=k_, step=every)
    red = enamel("#f2323f")
    pin = t.layer("pin", pin_, pivot=tip, ip=ip)
    drop = Path([(256, 408, 244, 384, 268, 384), (388, 168, 388, 266, 388, 94), (256, 36, 330, 36, 182, 36), (124, 168, 124, 94, 124, 266)])
    pin.stroke(drop, red.dark, 16)
    body(pin, drop, red, w=7, edge=8)
    pin.fill(drop, rad((204, 108), 210, (0, "#ffffff", 0.35), (0.5, "#ffffff", 0), (1, "#5a0010", 0.45)))
    c, slow = (256, 168), sorted({*range(comes, hit + 18, 2), hit + 18, *range(hit + 26, END, 12), END}) if t.enters else swing()

    def on_ball(px, py, R=118.0, more=None, high=None, step=slow):
        """A group for what is drawn at (px, py) on the front: it slides over the ball of the pin and grows narrow at the far side."""
        az = math.degrees(math.asin((px - 256) / R))
        g = pin.group(pivot=(px, py), d=B(lambda f: (R * sin(az + turn(f)) - (px - 256) + (more(f)[0] if more else 0), more(f)[1] if more else 0), step),
                      s=B(lambda f: (100 * max(0.0, cos(az + turn(f)) / cos(az)), 100 * (high(f) if high else 1)), step),
                      o=B(lambda f: 100 if cos(az + turn(f)) > 0.03 else 0, 1) if t.enters else 100)
        return g
    if t.enters:
        # On its back is a heart; it is seen as the pin goes round.
        back = on_front(pin, 256, 168, 112, turn, 2, a0=180)
        love = Path([(0, 30, 0, 30, 0, 30), (-33, -8, -33, 10, -33, -30), (0, -14, -4, -32, 4, -32), (33, -8, 33, -30, 33, 10)]).scale(1.35, c=(0, 0)).move(256, 168)
        back.stroke(love, red.dark, 15)
        back.fill(love, lin((216, 130), (296, 212), "#ffffff", "#ffe3e6", "#ffb7c2"))
    on_ball(*c, 98).fill(ell(*c, 81), red.dark)
    face = on_ball(*c, 104)
    face.fill(ell(*c, 71), lin((206, 118), (306, 218), "#ffffff", "#f1f5fc", "#c3cfe2"))
    face.stroke(arc(*c, 84, 84, 25, 155), "#ffb378", 7)
    for side in (-1, 1):
        on_ball(256 + side * 45, 189, 112).fill(ell(256 + side * 45, 189, 12.5, 8.5), "#ff829c")
    wink_ = (hit - 1, 132) if t.enters else (38, 122)
    shut = blinks(*wink_)
    blink = sorted({*slow, *[f for a in wink_ for f in (a, a + 2, a + 4, a + 6, a + 9, a + 12)]})
    look = come(t, (0, 0), (comes, 0), (hit - 12, 9), (hit, 10), (hit + 9, 0), (END, 0))
    glad = (lambda f: hit + 12 <= f < hit + 46)
    wide = (lambda f: 1 + 0.26 * during(f, comes, hit, 6)) if t.enters else (lambda f: 1.0)
    for side in (-1, 1):
        px, py = 256 + side * 26, 165
        e = on_ball(px, py, 118, lambda f: (0, look(f)), lambda f: 1 - 0.92 * shut(f), blink)
        if t.enters:
            g = on_ball(px, py).group(o=B(lambda f: 100 if glad(f) else 0, 1))
            g.stroke(arc(px, py + 9, 15.6, 18, 200, 340, 4), INK, 7.5)
            e = e.group(pivot=(px, py), o=B(lambda f: 0 if glad(f) else 100, 1), s=B(lambda f: (100 * wide(f),) * 2, slow))
        e.fill(ell(px, py, 13, 20), INK)
        e.fill(ell(px - 3.6, py - 8.4, 5.2, 6.6), "#ffffff")
    mouth = on_ball(256, 196, 122)
    if t.enters:
        gape = come(t, (0, 0.5), (comes, 0.5), (hit - 2, 0.35), (hit + 6, 0.85), (hit + 40, 0.9), (hit + 54, 0), (END, 0))
        mouth_of(mouth, 256, 192, 15, gape, lambda f: 0.8 * during(f, comes - 8, hit + 2, 6), line=6.5, spans=((0, 50), (comes, 3), (hit + 8, 10), (hit + 38, 4), (hit + 56, 30)))
    else:
        mouth.stroke(Path([(241, 192, 241, 192, 246.7, 202.8), (271, 192, 265.3, 202.8, 271, 192)], False), INK, 6.5)
    pin.stroke(arc(256, 168, 112, 112, 194, 250, 4), "#ffffff", 11, o=85)
    if t.enters:
        spark(t, 168, 96, hit + 22, 42, parent=pin_, dur=38)
    else:
        shine(pin, drop, drop.bbox(), 56, 108, 0.5)
        spark(t, 172, 92, 6, 38, parent=pin_, dur=38)
        spark(t, 352, 232, 132, 34, parent=pin_, dur=38)


# ---- a day on air ------------------------------------------------------------------------------------

def notes(k=1.0, colours=("#ffd23f", "#ff7fb0", "#7be8ff", "#b9f05a")):
    """Music: a single note or a pair, round (0, 0)."""
    def draw(g, i):
        c = colours[i % len(colours)]
        dark = tone(c, -0.42, 1.0)
        if i % 2:
            stem, heads = poly((-10, 13), (-10, -16), (14, -21), (14, 8), closed=False), [ell(-15, 14, 9, 7, -20), ell(9, 9, 9, 7, -20)]
        else:
            stem, heads = join(poly((2, 14), (2, -20), closed=False), Path([(2, -20, 2, -20, 6, -10), (15, -2, 17, -9, 15, -2)], False), closed=False), [ell(-4, 15, 10, 8, -20)]
        stem, heads = stem.scale(k, c=(0, 0)), [h.scale(k, c=(0, 0)) for h in heads]
        g.stroke([stem, *heads], dark, 15 * k)
        g.stroke(stem, c, 6.5 * k)
        g.fill(heads, c)
        g.fill([ell(h.pts[0][0] - 2 * k, h.pts[0][1] + 5 * k, 3 * k, 2 * k) for h in heads], "#ffffff", o=85)
    return draw


@trophy("air_day", fit=(0.98, (256, 492)), acts=True)
def radio(t):
    """It is put down on one foot and then the other, runs out its aerial, and a whole day goes by on its dial, sun,
    moon and sun again, before the needle finds the song."""
    down, up, day, song = 32, 62, 74, 116
    yaw = add(come(t, (0, 80, "go"), (down + 4, -16), (56, -4), (72, 0), (END, 0)), t.live(sway(14)))
    # It comes down slanting, knocks on its right foot, on its left one, and stands.
    roll = come(t, (0, -20), (down - 4, 9, "in"), (down, 9.5, "out"), (down + 7, 5.5, "in"), (down + 14, -5, "out"), (down + 19, -3, "in"), (down + 25, 1.6), (down + 32, 0), (END, 0))
    high = come(t, (0, -64, "out"), (14, -92, "in"), (down, 0), (END, 0))
    size = come(t, (0, 0, "out"), (18, 0.88), (down, 1), (END, 1))
    thump = (lambda f: settle(f, song, 1, 15, 0.13) * smooth((f - song) / 3) + 0.8 * settle(f, song + 16, 1, 15, 0.13) * smooth((f - song - 16) / 3) if t.enters else 0.0)
    squash = add(come(t, (0, 0), (down - 6, -0.03), (down, 0, "out"), (down + 5, 0.07), (down + 14, -0.02), (down + 22, 0.02), (down + 32, 0), (END, 0)), lambda f: 0.018 * thump(f))
    step = grid(t, yaw, 72)

    def place(f):
        # It stands on the foot it leans to.
        a, w = math.radians(roll(f)), 116
        return w * (1 - math.cos(a)) * (1 if a > 0 else -1), high(f) - w * math.sin(abs(a)) * (1 if f > 8 else f / 8)
    sh = shadow_of(t, 474, 190, height=lambda f: 1.1 * high(f) if t.enters else 0)
    if t.enters:
        dust(t, None, 372, 466, down, 0.8, 1, dur=26)
        dust(t, None, 140, 466, down + 14, 0.6, -1, dur=24)
    root = pose(t, "radio", None, (256, 464), d=place, r=roll, k=size, squash=squash, step=beats(t, 0, down + 34, 2) if t.enters else 9)
    F = 50.0
    s = Upright(yaw, c=(256, 317), front=F, step=step)
    if t.enters:
        # The song comes out from behind it.
        burst(t, root, (256, 250), 5, song, notes(1.5), power=236, up=0.86, spread_=176, dur=52, seed=4, stagger=2.2, fall=0.05, turn=26)

    # The aerial stands behind, in its own socket: three tubes, one out of the other.
    out = come(t, (0, 0.0), (up, 0.0, "out"), (up + 10, 1.0), (up + 14, 1.0, "out"), (up + 25, 2.09), (up + 32, 1.97), (up + 39, 2), (END, 2))
    whip = add(come(t, (0, 14), (18, -9), (down, 10, "out"), (down + 8, -13), (down + 17, 9), (down + 28, -5), (up, 0), (up + 26, 0, "out"), (up + 33, 4), (up + 42, -2), (up + 52, 0), (END, 0)), t.live(sway(2.2, 1, -0.12)))
    foot, L = (366, 192), 48
    ant = t.layer("aerial", root)
    back = s.plane(ant, -30)
    socket = rrect(foot[0] - 17, foot[1] - 16, 34, 30, 6)
    rod = back.group(pivot=foot, r=B(lambda f: 21 + whip(f), beats(t, 0, up + 54, 3)))
    tubes = [rod.group(pivot=foot, d=B(lambda f, i=i: (0, -L * min(out(f), i if i < 2 else 3)), beats(t, up, up + 40, 2)) if i else (0, 0)) for i in (2, 1, 0)]
    tip = tubes[0].group()
    x, y = foot
    glow(tip, (x, y - L - 8), 58, "#ff5a4a", 0.75, opacity=B(lambda f: 100 * (come(t, (0, 0), (up + 30, 0), (up + 40, 1), (END, 1))(f)) * (0.55 + 0.3 * math.sin(TAU * (2 * f / END - 0.25))), 6))
    tip.fill(ell(x, y - L - 8, 17), "#5c0a18")
    tip.fill(ell(x, y - L - 8, 11.5), rad((x - 4, y - L - 13), 16, (0, "#ffffff"), (0.45, "#ff6a5e"), (1, "#b3101f")))
    for i, w in ((1, 5.5), (2, 8.5), (3, 12)):
        p = poly((x, y - L), (x, y + 4), closed=False)
        g = tubes[i - 1]
        g.stroke(p, SILVER.dark, w + 12)
        g.stroke(p, lin((x - w / 2, 0), (x + w / 2, 0), "#a9bbd8", "#ffffff", "#c3d1e8", "#7f93b8"), w)
    for col, w in ((SILVER.dark, 14), (None, 0)):
        if col:
            back.stroke(socket, col, w)
        else:
            back.fill(socket, lin((x - 17, 0), (x + 17, 0), *round_bands(SILVER)))

    wood, l = enamel("#b5602c"), t.layer("case", root)
    f_ = s.plane(l)
    for side in (-1, 1):
        q = rrect(256 + side * 128 - 33, 436, 66, 30, 11)
        s.block(f_, q, -F + 8, F - 8, Mat(["#3b1408"], ["#8d4322"], "#8d4322", "#3b1408", ["#6b3018", "#4a1c0c"]), n=4)
        s.deep(f_, F - 8).fill(q, lin((0, 440), (0, 466), "#8d4322", "#5b2410"))
    case = rrect(64, 188, 384, 258, 54)
    s.block(f_, case, -F, F, wood, lin((200, 188), (262, 446), (0, "#eda56c"), (0.08, "#d98548"), (0.22, "#a9582a"), (0.6, "#7f3c1a"), (1, "#54220e")), n=9)
    # The handle stands in the middle of the lid.
    grip = s.deep(f_, 0)
    for side in (-1, 1):
        grip.fill(ell(256 + side * 108, 188, 27, 9), wood.dark)
    handle_ = arc(256, 186, 108, 62, 180, 360, 6)
    grip.stroke(handle_, BRONZE.dark, 33)
    grip.stroke(handle_.move(0, 3), "#8a3c18", 18)
    grip.stroke(handle_, lin((140, 130), (372, 190), *BRONZE.fill), 15)
    grip.stroke(handle_.move(-2, -4), BRONZE.hi, 3.6, o=90)
    for side in (-1, 1):
        q = rrect(256 + side * 108 - 16, 172, 32, 17, 6)
        grip.stroke(q, BRONZE.dark, 11)
        grip.fill(q, lin((256 + side * 108 - 16, 0), (256 + side * 108 + 16, 0), *round_bands(BRONZE)))
    f_ = s.plane(l)
    body(f_, case, wood, w=6, edge=7)
    # The grain of the wood in the frame round the front.
    for gy, a, b in ((198, 118, 236), (205, 262, 402), (434, 120, 300), (428, 330, 398)):
        f_.stroke(spline((a, gy + 3), ((a + b) / 2, gy), (b, gy + 3), closed=False), wood.dark, 3, o=42)
    front = rrect(90, 212, 332, 210, 34)
    f_.stroke(front, BRONZE.dark, 13)
    f_.fill(front, lin((90, 208), (422, 420), "#d1fff1", "#51d4c8", "#1c8892", "#146576"))
    f_.stroke(front.inset(7), lin((90, 212), (330, 420), (0, BRONZE.hi, 1), (1, BRONZE.hi, 0)), 4)
    c = (182, 316)
    f_.fill(ell(*c, 82), BRONZE.dark)
    f_.fill(ell(*c, 75), lin((120, 250), (240, 380), "#5b2c14", "#3a1809", "#2a1006"))
    # The cone goes down into the case: the further in, the less it goes along.
    for i, (r, col) in enumerate(((62, "#7a3c1a"), (46, "#a45a2c"), (30, "#c97b40"))):
        cone = s.deep(f_, F - 8 - 9 * i).group(pivot=c, s=B(lambda f, i=i: (100 + (5 + 3 * i) * thump(f) + (t.live(sway(1.1 + 0.5 * i, 2))(f)),) * 2, beats(t, song, song + 50, 2, 6)))
        cone.fill(ell(*c, r), rad((c[0] - 8, c[1] - 12), r * 1.3, tone(col, 0.13), col, tone(col, -0.14)))
        cone.stroke(ell(*c, r), "#2a1006", 4)
        if i == 2:
            cone.fill(ell(*c, 16), rad((177, 309), 19, (0, "#fff0df"), (0.5, "#dd9c67"), (1, "#7a3c1a")))
    for i in range(-3, 4):
        h = math.sqrt(75 ** 2 - (i * 21) ** 2) - 4
        f_.stroke(poly((c[0] + i * 21, c[1] - h), (c[0] + i * 21, c[1] + h), closed=False), "#2a1006", 9, o=80)
        f_.stroke(poly((c[0] - 2 + i * 21, c[1] - h), (c[0] - 2 + i * 21, c[1] + h), closed=False), "#f2bf92", 3.6, o=90)
    f_.stroke(ell(*c, 78), lin((139, 232), (214, 396), *BRONZE.fill), 8)
    for i in range(6):
        x = 299 + 17 * i
        f_.fill(rrect(x, 401, 11, 7, 3), "#0b465f")
        on_ = come(t, (0, 0), (song - 4, 0), (song + 8, 1), (END, 1))
        f_.fill(rrect(x, 401, 11, 7, 3), "#ffe782", o=B(lambda f, i=i: 100 * on_(f) * clamp(0.62 + 0.3 * math.sin(TAU * (2 * f / END - 0.13 * i)) + 0.5 * thump(f) - 0.13 * i + 0.3), 5))
    # The dial: a strip of day, night and day goes by behind the needle.
    win = rrect(282, 234, 122, 72, 14)
    f_.stroke(win, BRONZE.dark, 14)
    slide = come(t, (0, 0), (day - 4, 0), (day + 16, -122), (day + 24, -122), (song, -244), (END, -244))
    strip_ = s.sheet(t, "dial", root, F - 6).clip(win)
    sky_ = strip_.group(d=B(lambda f: (slide(f), 0), beats(t, day - 4, song, 2)))
    sky_.fill(rrect(272, 228, 386, 84, 0), lin((282, 0), (648, 0), (0, "#ffb84e"), (0.1667, "#fff0b8"), (0.3333, "#ffb84e"), (0.40, "#3a3f9c"), (0.5, "#1c2468"), (0.60, "#3a3f9c"), (0.6667, "#ffb84e"), (0.8333, "#fff0b8"), (1, "#ffb84e")))
    for k in (0, 244):
        sky_.group(pivot=(343 + k, 279), r=B(lambda f: 36 * (f - (END if t.enters else 0)) / END, END)).fill(star(343 + k, 279, 25, 18, 10, round_out=2, round_in=2), "#ff9d2e")
        sky_.fill(ell(343 + k, 279, 15), rad((338 + k, 273), 21, "#fff7c9", "#ffd23f", "#ff9d2e"))
    moon = Path([(455, 262, 455, 262, 432, 262), (455, 296, 432, 296, 455, 296), (455, 262, 443, 288, 443, 270)])
    sky_.fill(moon.move(12, 0), lin((440, 260), (470, 298), "#ffffff", "#c9d6ff"))
    for x, yy, r in ((420, 284, 8), (492, 262, 9), (504, 290, 6)):
        sky_.fill(spark_path(r, 0.2).move(x, yy), "#ffffff")
    top = t.layer("needle", root)
    dial = s.plane(top)
    for i in range(9):
        dial.stroke(poly((295 + i * 12, 243), (295 + i * 12, 256 if i % 4 == 0 else 250), closed=False), "#5b2a10", 3.6)
    needle = add(come(t, (0, -46), (day - 4, -46), (day + 16, 38), (day + 30, -14), (song - 6, 12), (song + 4, -4), (song + 14, 0), (END, 0)), t.live(sway(3, 2)))
    n = s.deep(dial, F - 3).group(pivot=(343, 270), d=B(lambda f: (needle(f), 0), beats(t, day - 4, song + 14, 2, swing(2))))
    n.stroke(poly((343, 247), (343, 297), closed=False), "#7a0f22", 9)
    n.stroke(poly((343, 247), (343, 297), closed=False), "#ff4a4a", 4.5)
    dial.fill(poly((284, 236), (344, 236), (316, 306), (284, 306)), "#ffffff", o=22)
    # The knobs stand out of the front.
    grey = Mat([BRONZE.dark], ["#fff6ea", "#e6c9ae", "#b98a66"], "#ffffff", "#8a5a38", ["#c79c78", "#8a5a38", "#6d3f22"])
    for x, sgn in ((314, 1), (374, -1)):
        o = (x, 358)
        q = ell(*o, 25)
        dial.fill(ell(x, 361, 33), "#0b465f", o=45)
        s.block(dial, q, F, F + 15, grey, w=11, n=5)
        knob = s.deep(dial, F + 15).group(pivot=o, r=B(lambda f, sgn=sgn: sgn * 2.4 * (needle(f)), beats(t, day - 4, song + 14, 3, swing(2))))
        knob.fill(q, lin((x - 20, 338), (x + 20, 380), "#fffaf2", "#ecd2ba", "#c69a78"))
        knob.stroke(ell(*o, 21), "#ffffff", 2.4, o=60)
        knob.stroke(poly((x, 339), (x, 354), closed=False), "#7a2c10", 6.5)
    if t.enters:
        spark(t, 108, 214, song + 12, 36, parent=root, dur=36)
    else:
        shine(dial, case, case.bbox(), 22, 86, 0.4)
        spark(t, 116, 214, 78, 34, parent=root, dur=40)
        spark(t, 408, 428, 132, 30, parent=root, dur=40)


# ---- a week on air -----------------------------------------------------------------------------------

def bolts(r=17, colours=("#ffe14a", "#5fe0ff", "#ffb13d")):
    """Small flashes of lightning, the sign of the house, round (0, 0)."""
    def draw(g, i):
        c = colours[i % len(colours)]
        p = poly((3, -20), (-11, 3), (-2, 3), (-5, 20), (11, -5), (2, -5), (8, -20), r=1.5).scale(r / 20, c=(0, 0))
        g.stroke(p, "#272c78", r * 0.46)
        g.fill(p, lin((0, -r), (0, r), "#ffffff", c, tone(c, -0.08)))
    return draw


@trophy("air_week", fit=(0.95, (256, 486)), acts=True)
def mic(t):
    """It is put up piece by piece, foot, neck, yoke and head; its seven lamps light up, then the sign, letter by letter."""
    down, grows, clicks, first, letters_at, boom = 14, 17, 50, 56, (82, 86, 90, 95, 99), 104
    yaw = add(come(t, (0, -40), (down, -24), (clicks, 7), (clicks + 14, -3), (clicks + 26, 0), (END, 0)), t.live(sway(14)))
    turn = add(come(t, (0, -76), (grows + 12, -76, "out"), (clicks, 16), (clicks + 11, -7), (clicks + 22, 3), (clicks + 34, 0), (END, 0)), t.live(sway(15, 1, -0.03)))
    step, quick = grid(t, yaw, clicks + 34), grid(t, turn, clicks + 34)
    s, face = Upright(yaw, c=(256, 254), step=step), Upright(turn, c=(256, 254), front=118, step=quick)
    foot_y, SIN = 446, sin(PITCH)
    # The foot drops first.
    high = come(t, (0, -120, "in"), (down, 0, "out"), (down + 5, -9, "in"), (down + 10, 0), (END, 0))
    if t.enters:
        shadow_of(t, 484, 122, height=lambda f: 1.3 * high(f))
        for q in (-1, 1):
            dust(t, None, 256 + q * 96, 478, down, 0.8, q, dur=24)
    else:
        shadow_of(t, 484, 122)
    base = pose(t, "base", None, (256, 480), d=lambda f: (0, high(f)), k=come(t, (0, 0, "out"), (down - 3, 1), (END, 1)),
                squash=come(t, (0, 0), (down, 0, "out"), (down + 3, 0.09), (down + 9, -0.03), (down + 15, 0), (clicks, 0, "out"), (clicks + 4, 0.05), (clicks + 12, -0.015), (clicks + 20, 0), (END, 0)), step=beats(t, 0, clicks + 20, 2))
    stand = t.layer("stand", base)
    plinth(stand, 256, foot_y, 166, 22, SILVER, r=11)
    # Seven lamps stand round it, one for each day.
    for i in range(7):
        az, a = -63 + 21 * i, first + 4 * i
        rest = (256 + 88 * sin(az), foot_y + 12 + 88 * cos(az) * SIN)
        g = stand.group(pivot=rest, d=B(lambda f, az=az, rest=rest: (256 + 88 * sin(az + yaw(f)) - rest[0], foot_y + 12 + 88 * cos(az + yaw(f)) * SIN - rest[1]), step),
                        s=B(lambda f, az=az: (100 * max(0.3, cos(0.8 * (az + yaw(f)))), 100), step))
        g.fill(ell(*rest, 7.4, 6.8), "#27345c")
        on_ = g
        if t.enters:
            g.fill(ell(*rest, 4.8, 4.4), "#6d7ca6")
            on_ = g.group(o=K((0, 0, "hold"), (a, 0, "lin"), (a + 2, 100, "hold"), (END, 100))).group(pivot=rest, s=B(lambda f, a=a: (100 + 90 * settle(f, a, 1, 18, 0.16),) * 2, beats(t, a - 1, a + 26, 2)))
        on_.fill(ell(*rest, 4.8, 4.4), "#ffe45c")
        on_.fill(ell(rest[0] - 1.4, rest[1] - 1.4, 1.7), "#ffffff")

    # The neck comes up out of it, and the yoke opens like two arms.
    up_ = come(t, (0, 74), (grows, 74, "out"), (grows + 11, -7), (grows + 17, 2), (grows + 23, 0), (END, 0))
    neck = t.layer("neck", base, ip=grows if t.enters else 0).clip(poly((180, 300), (332, 300), (332, foot_y - 1), (292, foot_y + 6), (220, foot_y + 6), (180, foot_y - 1)))
    ng = neck.group(d=B(lambda f: (0, up_(f)), beats(t, grows, grows + 23, 2))) if t.enters else neck
    tube = poly((256, foot_y - 4), (256, 384), closed=False)
    ng.stroke(tube, SILVER.dark, 34)
    ng.stroke(tube, lin((246, 0), (266, 0), *SILVER.fill[:6]), 19)
    ng.stroke(poly((256, 412), (256, 402), closed=False), SILVER.dark, 19, o=40)
    # What carries the head: it gives a little when the head clicks in.
    root = pose(t, "root", base, (256, 442), d=lambda f: (0, up_(f)), step=beats(t, grows, grows + 23, 2), r=add(come(t, (0, 0), (clicks, 0, "out"), (clicks + 6, 4), (clicks + 16, -2.4), (clicks + 26, 1), (clicks + 36, 0), (END, 0)), t.live(sway(0.7, 1, 0.1))))
    # Behind it all, what goes out on the air.
    if t.enters:
        for q in (-1, 1):
            burst(t, None, (256 + q * 84, 196), 3, boom, lambda g, i: bolts(36)(g, i), power=150, up=0.9, spread_=104, dur=46, seed=8 + q, stagger=1, fall=0.0, turn=50, lead=-90 + q * 68)
    yl = t.layer("yoke", root, ip=grows if t.enters else 0)
    yk = s.plane(yl, 0)
    arms = come(t, (0, 0), (grows + 6, 0, "out"), (grows + 20, 1.0), (END, 1))
    trim = dict(trim=(B(lambda f: 50 - 50 * arms(f), 1), B(lambda f: 50 + 50 * arms(f), 1))) if t.enters else {}
    y = arc(256, 258, 130, 122, 0, 180, 6)
    yk.stroke(y, SILVER.dark, 32, **trim)
    yk.stroke(y, lin((128, 250), (384, 380), *SILVER.fill), 17, **trim)
    yk.stroke(y.move(-2, -4), SILVER.hi, 4, o=85, **trim)
    for i, x in enumerate((126, 386)):
        k = yk.group(pivot=(x, 254), s=B(lambda f, h=come(t, (0, 0), (grows + 17, 0, "out"), (grows + 24, 1.25), (grows + 32, 1), (clicks, 1, "out"), (clicks + 4, 1.2), (clicks + 14, 1), (END, 1)): (100 * h(f),) * 2, beats(t, grows + 17, clicks + 14, 2))) if t.enters else yk
        k.fill(ell(x, 254, 21), SILVER.dark)
        k.fill(ell(x, 254, 14), lin((x - 12, 242), (x + 12, 268), *SILVER.fill[:6]))
    collar = rrect(229, 364, 54, 36, 11)
    s.block(yk, collar, -14, 14, SILVER, w=15, n=5, at=0)
    body(s.deep(yk, 14, 0), collar, SILVER, w=1, edge=6)

    # The head comes from afar, turning, and clicks into the yoke; it rocks there on its two pins.
    size = come(t, (0, 0), (grows + 12, 0, "out"), (grows + 24, 0.72, "io"), (clicks - 4, 1.015), (clicks, 1), (END, 1))
    rock = add(come(t, (0, 14), (grows + 12, 14), (clicks, 7, "out"), (clicks + 8, -8), (clicks + 18, 5), (clicks + 28, -2.4), (clicks + 38, 0), (boom, 0), (END, 0)), t.live(sway(1.3, 1, -0.14)))
    beat = (lambda f: sum(settle(f, a, 1, 14, 0.2) * smooth((f - a + 1) / 3) for a in letters_at) + 2.2 * settle(f, boom, 1, 18, 0.12) * smooth((f - boom + 1) / 4)) if t.enters else (lambda f: 0.0)
    head_ = t.null("head", root, pivot=(256, 254), d=B((lambda f, h=come(t, (0, 24), (grows + 12, 24, "io"), (clicks - 5, -14, "in"), (clicks, 0), (END, 0)): (0, h(f))), beats(t, grows + 12, clicks, 2)),
                   r=B(rock, beats(t, clicks, clicks + 38, 2)), s=B(lambda f: (100 * size(f) * (1 + 0.012 * beat(f)), 100 * size(f) * (1 + 0.010 * beat(f))), beats(t, grows + 12, boom + 30, 2)))
    ip = grows + 11 if t.enters else 0
    prof = ((0, 28), (70, 48), (101, 104), (110, 178), (102, 250), (74, 316), (0, 344))
    head = spline(*[(256 + r, yy) for r, yy in prof], *[(256 - r, yy) for r, yy in reversed(prof[1:-1])])
    light = (lambda f: clamp(0.5 * sum(during(f, a, a + 9, 4) for a in letters_at) + during(f, boom - 2, boom + 26, 9))) if t.enters else (lambda f: 0.0)
    l = t.layer("mic", head_, ip=ip)
    l.stroke(head, SILVER.dark, 17)
    l.fill(head, lin((146, 40), (366, 340), "#26356e", "#101a44", "#0a1030"))
    if t.enters:
        l.group(o=B(lambda f: 85 * light(f), beats(t, letters_at[0], boom + 28, 2))).fill(head, rad((256, 186), 190, (0, "#d8ffff", 1), (0.35, "#43e6ff", 0.95), (0.75, "#2f6bff", 0.55), (1, "#2f6bff", 0.12)))

    # The cage goes round with it: every rib on its own meridian, seen a little from above.
    def bar(f, a):
        def edge(d):
            b = clamp(a + turn(f) + d, -90, 90)
            return [(256 + 0.985 * r * sin(b), yy + (r * SIN * 1.2 - 14) * cos(b)) for r, yy in prof[1:-1]]
        return Path([*spline(*edge(-4.8), closed=False).pts, *spline(*edge(4.8), closed=False).reverse().pts])
    for i in range(-9 if t.enters else -6, 10 if t.enters else 7):
        a = 17 * i
        if min(abs(a + turn(f)) for f in range(0, END, 2)) > 92:
            continue
        k = B(lambda f, a=a: mix(SILVER.shade(0.35 + 0.65 * clamp(0.80 - 0.0075 * abs(a + turn(f) + 22))), "#ffffff", 0.12), quick)
        l.fill(Morph(lambda f, a=a: bar(f, a), quick), k)
    l.fill(head, lin((256, 28), (256, 344), (0, "#ffffff", 0.34), (0.3, "#ffffff", 0), (0.62, "#1d2740", 0), (1, "#1d2740", 0.5)))
    # Chrome caps close it above and below, a chrome belt holds the sign.
    caps = t.layer("caps", head_, ip=ip).clip(head)
    for yy, r, away in ((60, 92, -80), (296, 96, 80)):
        edge_ = arc(256, yy, r, 19, 0, 180, 6)
        cap = join(edge_, Path([(100, yy + away) * 3, (412, yy + away) * 3], False))
        caps.stroke(cap, SILVER.dark, 14)
        caps.fill(cap, lin((164, 0), (348, 0), *round_bands(SILVER)))
        caps.fill(cap, lin((0, yy - 40), (0, yy + 44), (0, "#ffffff", 0.35), (0.5, "#ffffff", 0), (1, SILVER.dark, 0.35)))
        caps.stroke(arc(256, yy, r, 19, 16, 164, 6).move(0, -5 if away < 0 else 6), SILVER.hi, 3.6, o=95)
    # Four rivets on each cap show how it goes round.
    for yy, r in ((49, 84), (312, 84)):
        for az in (-70, -35, 0, 35, 70):
            at = (lambda f, az=az, yy=yy, r=r: (256 + r * sin(az + turn(f)), yy + r * cos(az + turn(f)) * 0.2))
            g = caps.group(pivot=(256, yy), d=B(lambda f, at=at, yy=yy: (at(f)[0] - 256, at(f)[1] - yy), quick), s=B(lambda f, az=az: (100 * max(0.12, cos(clamp(az + turn(f), -89, 89))), 100), quick))
            g.fill(ell(256, yy, 5.4), SILVER.dark)
            g.fill(ell(255, yy - 1, 3), "#ffffff")
    top = t.layer("belt", head_, ip=ip)
    belt = join(arc(256, 146, 113, 21, 180, 0, 6), arc(256, 196, 112, 24, 0, 180, 6))
    top.stroke(belt, SILVER.dark, 14)
    top.fill(belt, lin((143, 0), (369, 0), *round_bands(SILVER)))
    top.stroke(arc(256, 151, 107, 20, 172, 8, 6), SILVER.hi, 3.6, o=95)
    top.stroke(head, lin((150, 40), (360, 330), *SILVER.line), 8)
    top.stroke(arc(256, 150, 90, 104, 198, 246, 4), "#ffffff", 8, o=85)

    # The sign stands on the front of the belt; dark at first, then lit a letter at a time.
    sign = t.layer("sign", head_, ip=ip)
    pl = face.plane(sign, 118)
    dead = come(t, (0, 1), (letters_at[0], 1), (letters_at[-1], 0.45), (boom - 2, 0.4), (boom + 3, 0), (END, 0))
    on = beats(t, letters_at[0], boom + 30, 2)
    hum = t.live(lambda f: 9 * math.sin(TAU * 2 * f / END))
    glow(pl, (256, 190), 150, "#ff3b3b", 0.75, opacity=B(lambda f: clamp(58 * (1 - dead(f)) + 40 * light(f) + hum(f), 0, 100), on))
    plate = rrect(170, 158, 172, 64, 17)
    s2 = Mat(["#4a0712"], ["#8c2232", "#4a0a18"], "#ff9a8a", "#4a0712", ["#a01a2c", "#5a0a18"])
    face.block(pl, plate, 100, 118, s2, w=16, n=4, at=118)
    if t.enters:
        pl.fill(plate, lin((188, 160), (324, 222), "#8c2232", "#6a1222", "#4a0a18"))
    pl.fill(plate, lin((180, 158), (332, 222), "#ff7a6a", "#f0263a", "#b80f25"), o=B(lambda f: 100 * (1 - 0.72 * dead(f)), on) if t.enters else 100)
    pl.stroke(plate.inset(6.5), lin((180, 158), (320, 222), (0, "#ffe0da", 0.95), (1, "#ffe0da", 0)), 4)
    x = 188.0
    order_ = 0
    for ch, w in (("O", 32), ("N", 31), (" ", 11), ("A", 32), ("I", 14), ("R", 31)):
        if ch != " ":
            a = letters_at[order_]
            order_ += 1
            glyph = text(ch, FONT, 41, x + w / 2 - 6, 191)
            if t.enters:
                g = pl.group(pivot=(x + w / 2 - 6, 191), s=B(lambda f, a=a: (100 + 34 * settle(f, a, 1, 18, 0.14) * smooth((f - a + 1) / 3),) * 2, beats(t, a - 1, a + 30, 2)))
                g.fill(glyph, "#d98c8c")
                g.fill(glyph, "#ffffff", o=K((0, 0, "hold"), (a, 0, "lin"), (a + 3, 100, "hold"), (END, 100)))
            else:
                pl.fill(glyph, "#ffffff")
        x += w
    if t.enters:
        spark(t, 330, 96, boom + 8, 42, parent=head_, dur=36)
    else:
        shine(top, head, head.bbox(), 30, 84, 0.55)
        spark(t, 190, 78, 92, 38, parent=head_, dur=38)
        spark(t, 382, 250, 138, 34, parent=root, dur=38)


# ---- a month on air ----------------------------------------------------------------------------------

@trophy("air_month", fit=(0.95, (256, 256)), acts=True)
def satellite(t):
    """It comes round from behind the new moon, brakes, unfolds its wings and its dish and calls home, and the moon is full."""
    brake, opens, runs, send = 44, 48, 84, 104
    yaw = add(come(t, (0, -76), (8, -74), (brake - 6, 34), (brake + 8, -12), (opens + 26, 5), (opens + 42, 0), (END, 0)), t.live(sway(15)))
    step = grid(t, yaw, opens + 42)
    C, SIN = (256, 270), sin(PITCH)
    s = Upright(yaw, c=C, step=step)
    # A month: the moon grows from new to full.
    mc, R = (384, 126), 74
    grow = come(t, (0, 0), (18, 1.05), (27, 1), (END, 1))
    roll = add(come(t, (0, -26), (send, 0), (END, 0)), t.live(sway(13, 1, 0.08)))
    slow = beats(t, 0, send, 6)
    moon = t.layer("moon", pivot=mc, d=(0, 0) if t.enters else B(lambda f: (0, 3 * math.sin(TAU * f / END)), 9), s=B(lambda f: (100 * grow(f),) * 2, beats(t, 0, 28, 3)))
    age = come(t, (0, 0.52), (14, 0.55), (send + 10, 1), (END, 1))      # 0.5 new, 1 full
    glow(moon, mc, 150, "#cfe0ff", 0.42, opacity=B(lambda f: 100 * abs(math.cos(math.pi * age(f))), slow) if t.enters else B(lambda f: 92 + 8 * math.sin(TAU * f / END), 18))
    moon.fill(ell(*mc, R + 8), "#39446a")
    moon.fill(ell(*mc, R), rad((mc[0] - 26, mc[1] - 28), 116, (0, "#ffffff"), (0.45, "#e6ecfa"), (1, "#8d9cc4")))
    for x, y, r in ((-24, -16, 14), (22, -36, 9), (26, 14, 18), (-14, 28, 10), (-48, 16, 7), (52, -8, 7)):
        # The hollows lie on a ball: they slide over it and grow narrow at its edge.
        q = math.sqrt(R * R - y * y)
        az = math.degrees(math.asin(x / q))
        g = moon.group(pivot=(mc[0] + x, mc[1] + y), d=B(lambda f, q=q, az=az, x=x: (q * sin(az + roll(f)) - x, 0), slow), s=B(lambda f, az=az: (100 * max(0.15, cos(az + roll(f)) / cos(az)), 100), slow))
        g.fill(ell(mc[0] + x, mc[1] + y, r), "#9aa8cc", o=80)
        g.stroke(arc(mc[0] + x, mc[1] + y, r - 1, r - 1, 20, 160, 3), "#ffffff", 3, o=80)
    if t.enters:
        def night(f):
            x, y, e, lim = *mc, R + 1, -(R + 1)
            term, k = -R * math.cos(TAU * age(f)), 0.5523
            return Path([(x, y - e, x + term * k, y - e, x + lim * k, y - e), (x + lim, y, x + lim, y - e * k, x + lim, y + e * k),
                         (x, y + e, x + lim * k, y + e, x + term * k, y + e), (x + term, y, x + term, y + e * k, x + term, y - e * k)])
        moon.fill(Morph(night, beats(t, 0, send + 10, 5)), "#27315a", o=K((0, 95), (send + 4, 95, "lin"), (send + 11, 0), (END, 0)))
    for i, (x, y, r, t0) in enumerate(((60, 96, 20, 104), (462, 352, 22, 84), (120, 440, 24, 126), (408, 452, 20, 62)) if t.enters else ((462, 352, 22, 24), (120, 440, 24, 72), (60, 96, 20, 124))):
        spark(t, x, y, t0, r, 50, 90, (0, 0), "#fff4cf")

    # It swings in on an arc, from the edge of the moon.
    fx, fy = come(t, (0, 92), (8, 92, "out"), (brake - 8, -30, "io"), (brake + 8, 8), (brake + 22, 0), (END, 0)), come(t, (0, -96), (8, -96, "in"), (brake - 8, 34, "out"), (brake + 8, -8), (brake + 22, 0), (END, 0))
    root = pose(t, "root", None, (256, 256), d=lambda f, u=t.live(lambda f: 1.0): (fx(f) + 4 * u(f) * math.sin(TAU * f / END), fy(f) - 7 * u(f) * math.sin(TAU * f / END + 0.9) + 7 * u(f) * math.sin(0.9)),
                r=add(lambda f: -24, come(t, (0, 96), (8, 96), (brake - 6, -16), (brake + 8, 9), (brake + 24, -3), (brake + 38, 0), (send, 0, "out"), (send + 7, 3), (send + 20, -1), (send + 32, 0), (END, 0)), t.live(sway(2.4, 1, -0.1))),
                k=come(t, (0, 0), (8, 0, "lin"), (brake - 6, 0.97, "out"), (brake + 6, 1.03), (brake + 20, 1), (END, 1)), step=beats(t, 6, send + 32, 2))

    # The wings: three leaves each, hinged. Shut they lie on each other, open they still stand a little in folds.
    FAR = 1000

    def at(f, x, y, z=0.0):
        a, b = cos(yaw(f)), sin(yaw(f))
        x, z = x * a + z * b, z * a - x * b
        k = FAR / (FAR - z * cos(PITCH) + y * SIN)
        return C[0] + x * k, C[1] + (y + z * SIN) * k
    keys = [come(t, (0, 1), (a, 1, "io"), (a + 13, -0.06), (a + 22, 0.24), (a + 32, 0.11), (a + 42, 0.14), (END, 0.14)) for a in (opens, opens + 6, opens + 12)]
    long, half = 48, 64

    def hinge(f, j, side):
        x, z = 90.0, 0.0
        for i in range(j):
            a = (86 * keys[i](f) + t.live(sway(3.5, 1, -0.1 * i - 0.05))(f)) * (1 if i % 2 == 0 else -1)
            x, z = x + long * cos(a), z + long * sin(a)
        return side * x, z
    act = beats(t, 6, opens + 56, 2, step)
    if t.enters:
        act = sorted({*range(8, opens, 5), *range(opens, opens + 40, 2), *range(opens + 40, opens + 56, 4), *range(opens + 56, END, 16), END})
    wing = t.layer("wings", root)
    for side in (-1, 1):
        rod_ = Morph(lambda f, side=side: poly(at(f, side * 40, 0), at(f, side * 98, 0), closed=False), act)
        wing.stroke(rod_, GOLD.dark, 24)
        wing.stroke(rod_, lin((0, 264), (0, 277), *GOLD.fill[:4]), 10)

        def cut(f, i, u0, u1, v0=-1.0, v1=1.0, side=side):
            (xa, za), (xb, zb) = hinge(f, i, side), hinge(f, i + 1, side)
            return Path([(*at(f, lerp(xa, xb, u), v * half, lerp(za, zb, u)),) * 3 for u, v in ((u0, v0), (u1, v0), (u1, v1), (u0, v1))])

        def light(f, i, side=side):
            (xa, za), (xb, zb) = hinge(f, i, side), hinge(f, i + 1, side)
            n = View(yaw(f), PITCH).turn(-(zb - za) * side, 0, (xb - xa) * side)
            return lit(n)
        leaves = [Morph(lambda f, i=i: cut(f, i, 0, 1), act) for i in range(3)]
        wing.stroke(leaves, GOLD.dark, 19)
        for i, p in enumerate(leaves):
            wing.stroke(p, lin((256 + side * 92, 206), (256 + side * 236, 334), *GOLD.fill), 8)
            wing.fill(p, lin((256 - 164 * (side < 0), 200), (256 + 164 * (side > 0), 340), "#6be6ff", "#2660f1", "#3736c5", "#62bfff", "#19257d"))
            wing.stroke([Morph(lambda f, i=i: Path(cut(f, i, 0.5, 0.5).pts[1:3], False), act), *[Morph(lambda f, i=i, v=v: Path(cut(f, i, 0.03, 0.97, v, v).pts[:2], False), act) for v in (-0.34, 0.34)]], "#0c1f66", 4.6)
            wing.stroke(Morph(lambda f, i=i: Path(cut(f, i, 0.12, 0.88, -0.9, -0.9).pts[:2], False), act), "#cfe6ff", 4, o=85)
            # Each leaf takes the light as it stands.
            wing.fill(p, "#070c38", o=B(lambda f, i=i: 100 * clamp((0.76 - light(f, i)) * 1.9, 0, 0.7), act))
            wing.fill(p, "#e6fbff", o=B(lambda f, i=i: 100 * clamp((light(f, i) - 0.80) * 2.6, 0, 0.55), act))
            if t.enters:
                for h in (0, 1):
                    a = runs + 4 * (2 * i + h)
                    wing.fill(cut(END, i, h / 2, h / 2 + 0.5), "#e2ffff", o=K((a, 0, "out"), (a + 5, 80, "soft"), (a + 20, 0)))

    # The dish, on its neck: a turned bowl whose struts go round with everything.
    nod = add(come(t, (0, 74), (opens + 8, 74, "io"), (opens + 24, -11), (opens + 36, 6), (opens + 48, 0), (send - 10, 0), (send - 3, 9, "out"), (send + 5, -7), (send + 16, 3), (send + 28, 0), (END, 0)), t.live(sway(3, 1, -0.18)))
    size = come(t, (0, 0.5), (opens + 8, 0.5, "io"), (opens + 24, 1.04), (opens + 36, 1), (END, 1))
    dish = t.layer("dish", root, pivot=(256, 214), r=B(nod, beats(t, opens + 8, send + 28, 2)), s=B(lambda f: (100 * size(f),) * 2, beats(t, opens + 8, opens + 36, 2)))
    body(dish, poly((246, 170), (266, 170), (272, 236), (240, 236), r=3), SILVER, w=8)
    bowl = join(arc(256, 118, 92, 26, 180, 0, 6), spline((348, 118, 0), (316, 164), (256, 184), (196, 164), (164, 118, 0), closed=False))
    dish.stroke(bowl, SILVER.dark, 16)
    dish.fill(bowl, lin((164, 110), (348, 150), *round_bands(SILVER)))
    for i in range(12):
        az = 30 * i + 15
        if max(cos(az + yaw(f)) for f in range(0, END, 3)) > 0.05:
            dish.stroke(Morph(lambda f, az=az: spline(*[(256 + r * sin(clamp((az + yaw(f) + 180) % 360 - 180, -90, 90)), y + 0.26 * r * max(cos(az + yaw(f)), 0)) for r, y in ((90, 120), (66, 146), (24, 172))], closed=False), step), SILVER.line[1], 3.4,
                        o=B(lambda f, az=az: 55 * clamp(3 * cos(az + yaw(f))), step))
    rim = ell(256, 118, 92, 26)
    dish.fill(rim, lin((170, 100), (340, 140), "#8b99b2", "#d5deea", "#ffffff", "#c3cedd"))
    dish.fill(ell(256, 124, 60, 14), lin((200, 110), (312, 138), "#66748f", "#b9c6da", "#ffffff"), o=70)
    dish.stroke(rim, SILVER.dark, 6)
    dish.stroke(arc(256, 118, 86, 22, 20, 160, 5), "#ffffff", 4, o=90)
    for az in (180, 60, -60):
        dish.stroke(Morph(lambda f, az=az: poly((256 + 78 * sin(az + yaw(f)), 118 + 21 * cos(az + yaw(f))), (256, 84), closed=False), step), SILVER.dark, 6.5)
    call = (lambda f: during(f, send - 3, send + 26, 6)) if t.enters else (lambda f: 0.0)
    lamp = dish.group(pivot=(256, 80), s=B(lambda f: (100 + 45 * call(f),) * 2, beats(t, send - 4, send + 28, 2))) if t.enters else dish
    glow(lamp, (256, 80), 56, "#ffd45a", 0.8, opacity=B(lambda f: 100 * call(f), beats(t, send - 4, send + 28, 3)) if t.enters else B(lambda f: 30 + 30 * math.sin(TAU * 2 * f / END), 7.5))
    lamp.fill(ell(256, 80, 15), GOLD.dark)
    lamp.fill(ell(256, 80, 10), rad((252, 76), 13, (0, "#ffffff"), (0.5, "#ffd45a"), (1, "#c9771a")))
    if t.enters:
        # It calls home: three rings go up from the dish.
        for i in range(3):
            a = send + 6 * i
            w = dish.group(pivot=(256, 80), s=K((a, (24, 24), "out"), (a + 34, (100 + 6 * i, 100 + 6 * i))), o=K((a - 1, 0, "lin"), (a + 4, 100, "lin"), (a + 18, 100, "soft"), (a + 34, 0)))
            q = arc(256, 80, 78, 78, 234, 306, 4)
            w.stroke(q, GOLD.dark, 17)
            w.stroke(q, "#ffe45c", 8)

    # The body: a block with bevelled edges, wrapped in foil.
    def ring_(k, y):
        return [(x * k, y, z * k) for x, z in ((-46, 60), (46, 60), (64, 42), (64, -42), (46, -60), (-46, -60), (-64, -42), (-64, 42))]
    a, b, c, e = ring_(0.80, -68), ring_(1, -52), ring_(1, 52), ring_(0.80, 68)
    faces = outward([a, e, *[[p[i], p[(i + 1) % 8], q[(i + 1) % 8], q[i]] for p, q in ((a, b), (b, c), (c, e)) for i in range(8)]])
    l = t.layer("body", root)
    solid3(l, faces, lambda f: View(yaw(f), PITCH, c=C), GOLD, w=17, step=step, gain=0.95, level=0.42, edge=2.4, edge_o=60)
    front = s.plane(l, 60)
    pane = poly((212, 220), (300, 220), (300, 320), (212, 320), r=3)
    front.fill(pane, lin((210, 218), (302, 322), *GOLD.fill))
    front.stroke(pane, GOLD.hi, 3, o=80)
    for p in (svg("M212 246 L232 234 L262 250 L300 230")[0], svg("M212 300 L238 288 L276 310 L300 298")[0], svg("M232 234 L238 288 L224 320")[0], svg("M262 250 L276 310 L268 320")[0]):
        front.stroke(p, GOLD.lo, 3.4, o=55)
        front.stroke(p.move(1.5, 3), GOLD.hi, 2.6, o=70)
    for i, (x, col) in enumerate(((228, "#ff4d4d"), (256, "#5dff9b"), (284, "#58c4ff"))):
        front.fill(ell(x, 309, 8), GOLD.dark)
        front.fill(ell(x, 309, 5.2), B(lambda f, col=col, i=i: mix(mix(col, "#301000", 0.45), col, 0.5 + 0.5 * math.sin(TAU * (2 * f / END - i / 3))), 9))
    for z in (62, 66, 70):
        s.deep(front, z, 60).fill(ell(256, 262, 36), GOLD.dark)
    jewel(s.deep(front, 73, 60), 256, 262, 27, "#1ecdf5")
    if t.enters:
        spark(t, 214, 216, brake + 6, 40, parent=root, dur=34)
    else:
        spark(t, 398, 216, 44, 38, parent=root, dur=38)
        spark(t, 100, 212, 100, 34, parent=root, dur=38)


# ---- people of the board -----------------------------------------------------------------------------

class Act:
    """What one person does: functions of the frame, everything at rest unless told otherwise."""

    def __init__(self, **fns):
        rest = dict(y=0.0, x=0.0, q=0.0, r=0.0, lean=0.0, arms=0.0, look=(0.0, 0.0), shut=0.0, gape=0.0, narrow=0.0, wide=1.0, glad=False)
        for name, value in rest.items():
            setattr(self, name, fns.pop(name, lambda f, v=value: v))
        assert not fns, fns


def tiara(l, x, y, k=1.0):
    """The king's crown, its foot at (x, y)."""
    c = poly((x - 42, y + 14), (x - 52, y - 34), (x - 24, y - 12), (x, y - 48), (x + 24, y - 12), (x + 52, y - 34), (x + 42, y + 14), r=4)
    c = c.scale(k, c=(x, y))
    l.stroke(c, GOLD.dark, 14)
    body(l, c, GOLD, w=5, edge=4)
    l.stroke(poly((x - 36 * k, y + 6 * k), (x + 36 * k, y + 6 * k), closed=False), GOLD.line[1], 3, o=70)
    for dx, dy, col in ((-52, -38, "#ff4d63"), (0, -52, "#4fb6ff"), (52, -38, "#ff4d63")):
        p = (x + dx * k, y + dy * k)
        l.fill(ell(*p, 11 * k), GOLD.dark)
        l.fill(ell(*p, 7 * k), rad((p[0] - 2, p[1] - 2), 9 * k, (0, "#ffffff"), (0.5, col), (1, tone(col, -0.2))))
    jewel(l, x, y - 2 * k, 7 * k, "#ff3d58")


def pawn(t, parent, x, y, k, mat, act, name="pawn", tie=None, small=False, floor=True, spans=((0, 6), (8, 2), (150, 5)), step=2):
    """A person of the board with two arms and a face; (x, y) is the middle of the foot, k the size.
    `small`: one of many, drawn with fewer paints. Returns (the null it hangs on, its layer)."""
    if floor:
        sh = t.layer("shade", parent, pivot=(x, y), s=B(lambda f: (100 * clamp(1 + act.y(f) / 210, 0.3),) * 2, 4))
        sh.fill(ell(x, y, 68 * k, 15 * k), "#000000", o=30)
    root = pose(t, name, parent, (x, y + 6 * k), d=lambda f: (act.x(f), act.y(f)), r=act.r, lean=None if small else act.lean, squash=act.q, step=step)
    l = t.layer(name, root, pivot=(x, y), s=(100 * k, 100 * k))
    shoulder, long = (31, -106), 84
    sleeve, palm = mix(mat.fill[1], mat.fill[2], 0.35), mix(mat.fill[0], mat.fill[1], 0.5)
    # 0: the arm hangs at the side, 1: straight up. On the way it swings past the front, so it looks shorter.
    near = (lambda u: 1 - (0.46 if small else 0.62) * math.sin(math.pi * clamp(u)) ** 0.7)
    if small:
        # One stiff arm that turns: a hundredth of the bytes of a bending one.
        for s in (-1, 1):
            p = (x + s * shoulder[0], y + shoulder[1])
            g = l.group(pivot=p, r=B(lambda f, s=s: s * lerp(56, -74, act.arms(f)), step), s=B(lambda f: (100 * near(act.arms(f)), 100), step))
            a = spline(p, (p[0] + s * long * 0.5, p[1] + 5), (p[0] + s * long, p[1]), closed=False)
            g.stroke(a, mat.dark, 37)
            g.stroke(a, sleeve, 22)
            g.fill(ell(p[0] + s * long, p[1], 11.5), palm)
    else:
        def arm(f, side):
            # The elbow follows a little behind the hand.
            u, v = act.arms(f), act.arms(max(0, f - 3))
            a, b, half = math.radians(lerp(56, -74, u)), math.radians(lerp(66, -74, v)), side * long * 0.5 * near(u)
            s = (x + side * shoulder[0], y + shoulder[1])
            e = (s[0] + half * math.cos(b), s[1] + long * 0.5 * math.sin(b))
            return s, e, (e[0] + half * math.cos(a), e[1] + long * 0.5 * math.sin(a))
        arms = [Flex(lambda f, s=s: spline(*arm(f, s), closed=False), *spans) for s in (-1, 1)]
        hands = [Flex(lambda f, s=s: ell(*arm(f, s)[2], 13.5), *spans) for s in (-1, 1)]
        l.stroke(arms, mat.dark, 35)
        l.stroke(hands, mat.dark, 13)
        l.stroke(arms, sleeve, 20)
        l.fill(hands, palm)
    b = spline((x - 26, y - 128), (x + 26, y - 128), (x + 34, y - 92), (x + 62, y - 26), (x + 62, y - 4), (x + 30, y + 10),
               (x - 30, y + 10), (x - 62, y - 4), (x - 62, y - 26), (x - 34, y - 92))
    head = ell(x, y - 168, 52)
    l.stroke([b, head], mat.dark, 15 / max(k, 0.7))
    body(l, b, mat, w=6, edge=6, ang=50, lo=0 if small else 0.55)
    if not small:
        base = arc(x, y - 20, 60, 15, 14, 166, 4)
        l.stroke(base, mat.dark, 5, o=60)
        l.stroke(base.move(0, 5), mat.hi, 3.4, o=70)
    col = ell(x, y - 124, 38, 11)
    l.stroke(col, mat.dark, 12)
    l.fill(col, lin((x - 38, y - 130), (x + 38, y - 116), mat.hi, mat.fill[0], mat.fill[-1]))
    body(l, head, mat, w=6, edge=6, lo=0 if small else 0.55)
    l.fill(head, rad((x - 18, y - 190), 82, (0, "#ffffff", 0.55), (0.4, "#ffffff", 0), (1, mat.dark, 0.4)))
    if tie:
        bow = poly((x - 28, y - 118), (x, y - 105), (x + 28, y - 118), (x + 33, y - 82), (x, y - 94), (x - 33, y - 82), r=6)
        body(l, bow, enamel(tie[0]), w=5, edge=3)
        jewel(l, x, y - 100, 8, tie[1])
    face = l.group(d=B(lambda f: (1.1 * act.look(f)[0], 0.9 * act.look(f)[1]), 3))
    face.fill([ell(x + s * 33, y - 150, 8.5, 5.5) for s in (-1, 1)], "#ff91ac", o=82)
    eyes(face, (x, y - 167), 18, 8, 12.5, act.look, act.shut, act.glad, act.wide, ink="#1d1426", w=5)
    if not small:
        mouth_of(face, x, y - 149, 10.5, act.gape, act.narrow, ink="#39112d", line=4.8, spans=spans)
    else:
        open_ = (lambda f: act.gape(f) > 0.12)
        face.stroke(arc(x, y - 151, 10, 9, 25, 155, 3), "#39112d", 4.8, o=B(lambda f: 0 if open_(f) else 100, 1))
        m = face.group(pivot=(x, y - 151), o=B(lambda f: 100 if open_(f) else 0, 1), s=B(lambda f: (100 - 34 * act.narrow(f), 100 * max(act.gape(f), 0.15)), step))
        m.fill(Path([(x - 13, y - 152, x - 13, y - 126, x - 8, y - 149), (x + 13, y - 152, x + 8, y - 149, x + 13, y - 126)]), "#39112d")
        m.fill(ell(x, y - 138.5, 6.6, 4), "#ff6f8e")
    return root, l


def fellow(t, name, x, y, k, mat, turn, act, tie=None, ip=0, busy=130):
    """A person of the board who can turn round: the face slides over the ball of the head, the arms stand at the two
    ends of the shoulders, the tie sits on the front of the neck. (x, y): the middle of the foot, k: the size."""
    every = beats(t, ip, busy, 3)
    fine = beats(t, ip, busy, 2)
    slow = grid(t, turn, busy)
    sh = t.layer("shade", pivot=(x, y), ip=ip, d=B(lambda f: (act.x(f), 0), fine), s=B(lambda f: (100 * act.size(f) * clamp(1 + act.y(f) / 210, 0.3),) * 2, fine))
    sh.fill(ell(x, y, 68 * k, 15 * k), "#000000", o=30)
    root = pose(t, name, None, (x, y + 6 * k), d=lambda f: (act.x(f), act.y(f)), r=act.r, squash=act.q, k=act.size, step=fine)
    l = t.layer(name, root, pivot=(x, y), s=(100 * k, 100 * k), ip=ip)
    long, sleeve, palm = 84, mix(mat.fill[1], mat.fill[2], 0.35), mix(mat.fill[0], mat.fill[1], 0.5)

    # The arms: 0 hangs at the side, 1 is straight up; the elbow follows a little behind the hand.
    def arm(f, side):
        u, v, a = act.arms(f), act.arms(max(0, f - 3)) if t.enters else act.arms(f), turn(f)
        lo, up, half = math.radians(lerp(66, -58, v)), math.radians(lerp(56, -60, u)), long * 0.5 * (1 - 0.62 * math.sin(math.pi * clamp(u)) ** 0.7)

        def out(r, h):
            """r from the axis of the body, h above the foot; one arm comes nearer as he turns, the other goes back."""
            return x + side * r * cos(a), y - h - side * r * sin(a) * 0.3
        e = (31 + half * math.cos(lo), 106 - long * 0.5 * math.sin(lo))
        return out(31, 106), out(*e), out(e[0] + half * math.cos(up), e[1] - long * 0.5 * math.sin(up))
    arms = [Morph(lambda f, s=s: spline(*arm(f, s), closed=False), every) for s in (-1, 1)]
    hands = [Morph(lambda f, s=s: ell(*arm(f, s)[2], 13.5), every) for s in (-1, 1)]
    l.stroke(arms, mat.dark, 35)
    l.stroke(hands, mat.dark, 13)
    l.stroke(arms, sleeve, 20)
    l.fill(hands, palm)
    b = spline((x - 26, y - 128), (x + 26, y - 128), (x + 34, y - 92), (x + 62, y - 26), (x + 62, y - 4), (x + 30, y + 10),
               (x - 30, y + 10), (x - 62, y - 4), (x - 62, y - 26), (x - 34, y - 92))
    head = ell(x, y - 168, 52)
    l.stroke([b, head], mat.dark, 15 / max(k, 0.7))
    body(l, b, mat, w=6, edge=6, ang=50)
    base = arc(x, y - 20, 60, 15, 14, 166, 4)
    l.stroke(base, mat.dark, 5, o=60)
    l.stroke(base.move(0, 5), mat.hi, 3.4, o=70)
    col = ell(x, y - 124, 38, 11)
    l.stroke(col, mat.dark, 12)
    l.fill(col, lin((x - 38, y - 130), (x + 38, y - 116), mat.hi, mat.fill[0], mat.fill[-1]))
    if tie:
        g = l.group(pivot=(x, y - 100), d=B(lambda f: (40 * sin(turn(f)), 0), slow), s=B(lambda f: (100 * max(0.1, cos(turn(f))), 100), slow))
        bow = poly((x - 28, y - 118), (x, y - 105), (x + 28, y - 118), (x + 33, y - 82), (x, y - 94), (x - 33, y - 82), r=6)
        g.stroke(bow, enamel(tie[0]).dark, 9)
        body(g, bow, enamel(tie[0]), w=5, edge=3)
    # The head nods on the neck by itself.
    hd = l.group(pivot=(x, y - 124), r=B(act.tilt, every))
    body(hd, head, mat, w=6, edge=6)
    hd.fill(head, rad((x - 18, y - 190), 82, (0, "#ffffff", 0.55), (0.4, "#ffffff", 0), (1, mat.dark, 0.4)))
    if tie:
        jewel(g, x, y - 100, 8, tie[1])

    def on_ball(px, py, more=lambda f: (0.0, 0.0), high=lambda f: 1.0, step=slow):
        """A group for a feature drawn at (px, py) on the front of the head: it slides, and grows narrow at the far side."""
        r = math.sqrt(52 ** 2 - (py - y + 168) ** 2)
        az = math.degrees(math.asin((px - x) / r))
        return hd.group(pivot=(px, py), d=B(lambda f: (r * sin(az + turn(f)) - (px - x) + more(f)[0], more(f)[1]), step),
                        s=B(lambda f: (100 * max(0.0, cos(clamp(az + turn(f), -90, 90)) / cos(az)), 100 * high(f)), step))
    look = sorted({*every, *slow})
    for s in (-1, 1):
        on_ball(x + s * 33, y - 150).fill(ell(x + s * 33, y - 150, 8.5, 5.5), "#ff91ac", o=82)
    blink = sorted({*look, *[f for a in act.blinks for f in (a, a + 2, a + 4, a + 6, a + 9, a + 12)]})
    shut = blinks(*act.blinks)
    for s in (-1, 1):
        px, py = x + s * 18, y - 167
        e = on_ball(px, py, act.look, lambda f: 1 - 0.92 * shut(f), blink)
        if t.enters:
            g = on_ball(px, py).group(o=B(lambda f: 100 if act.glad(f) else 0, 1))
            g.stroke(arc(px, py + 5.6, 9.6, 11, 200, 340, 4), "#1d1426", 5)
            e = e.group(o=B(lambda f: 0 if act.glad(f) else 100, 1))
        e.fill(ell(px, py, 8, 12.5), "#1d1426")
        e.fill(ell(px - 2.2, py - 5.2, 3.2, 4.1), "#ffffff")
    m = on_ball(x, y - 145)
    if t.enters:
        mouth_of(m, x, y - 149, 10.5, act.gape, ink="#39112d", line=4.8, spans=((0, 6), (max(ip, 6), 3), (busy, 25)))
    else:
        m.stroke(Path([(x - 10.5, y - 149, x - 10.5, y - 149, x - 6.5, y - 141.4), (x + 10.5, y - 149, x + 6.5, y - 141.4, x + 10.5, y - 149)], False), "#39112d", 4.8)
    return root


@trophy("crowd_25", fit=(0.935, (256, 484)), acts=True)
def company(t):
    """The first one hops in from afar, two friends look out from behind him and jump to his sides, and all three cheer."""
    shadow_of(t, 474, 200, wide=(lambda f: smooth((f - 30) / 45) - 1) if t.enters else None)
    lands, cheer = 22, 82

    class Act:
        pass

    def one(name, x, y, k, mat, side, ip, wink_, tie=None):
        a = Act()
        a.blinks = wink_
        # Up with a jump at `up`, down again at `down`.
        up, down = cheer + 3 * abs(side) + (2 if side > 0 else 0), cheer + 22 + 3 * abs(side) + (2 if side > 0 else 0)
        hop = 58 if side else 74
        if side:
            peek, go = (28, 48) if side < 0 else (37, 58)
            there = go + 16
            a.x = come(t, (0, -side * 135), (peek, -side * 135, "out"), (peek + 10, -side * 70), (go, -side * 74, "lin"), (there, 0), (END, 0))
            a.y = come(t, (0, 0), (go, 0, "out"), (go + 8, -44, "in"), (there, 0), (up, 0, "out"), (up + 11, -hop, "in"), (down, 0), (END, 0))
            a.r = come(t, (0, 0), (peek, 0, "out"), (peek + 11, side * 15), (go - 5, side * 13), (go + 6, side * 5), (there, -side * 3), (there + 10, 0), (END, 0))
            a.r = add(a.r, t.live(sway(1.7, 1, 0.05 - 0.13 * side)))
            a.q = add(come(t, (0, 0), (go - 7, 0), (go - 1, 0.08, "out"), (go + 5, -0.07), (there, 0, "out"), (there + 4, 0.08), (there + 11, -0.03), (up - 8, 0), (up - 1, 0.09, "out"), (up + 6, -0.07), (down - 1, -0.03, "out"),
                           (down + 4, 0.085), (down + 12, -0.03), (down + 21, 0.01), (down + 29, 0), (END, 0)), t.live(sway(0.022, 2, 0.12 * side)))
            turn = add(come(t, (0, side * 30), (peek, side * 30), (peek + 11, side * 8), (go, side * 8), (there, -side * 30), (up, -side * 26), (up + 8, 0), (down + 6, -side * 4), (down + 22, -side * 7), (END, -side * 7)), t.live(sway(16, 1, -0.10 if side < 0 else 0.12)))
            a.size = (lambda f: 1.0)
        else:
            a.x = come(t, (0, 0), (END, 0))
            a.y = come(t, (0, -60, "out"), (9, -128, "in"), (lands, 0, "out"), (up, 0, "out"), (up + 11, -hop, "in"), (down, 0), (END, 0))
            a.r = come(t, (0, -16), (9, -10), (lands, 0), (34, 0), (42, 4), (52, -4), (66, 0), (END, 0))
            a.r = add(a.r, t.live(sway(1.5, 1, 0.02)))
            a.q = add(come(t, (0, -0.06), (lands - 2, -0.08), (lands, 0, "out"), (lands + 4, 0.09), (lands + 12, -0.03), (lands + 20, 0), (up - 8, 0), (up - 1, 0.09, "out"), (up + 6, -0.07), (down - 1, -0.03, "out"),
                           (down + 4, 0.085), (down + 12, -0.03), (down + 21, 0.01), (down + 29, 0), (END, 0)), t.live(sway(0.022, 2, 0.25)))
            turn = add(come(t, (0, -70, "out"), (lands, 6), (lands + 8, 0), (34, 0), (43, -30), (49, -30), (58, 32), (68, 30), (up, 0), (END, 0)), t.live(sway(18)))
            a.size = come(t, (0, 0), (lands - 3, 0.97), (lands, 1), (END, 1))
        a.tilt = add(come(t, (0, 0), (up, 0), (up + 6, 5 * (side or 1)), (down, -4 * (side or 1)), (down + 9, 2 * (side or 1)), (down + 20, 0), (END, 0)), t.live(sway(2.2, 1, 0.3 + 0.2 * side)))
        a.arms = add(come(t, (0, 0.55 if not side else 0), (9 if not side else 1, 0.5 if not side else 0), (lands, 0.42 if not side else 0), (lands + 9, -0.05 if not side else 0), (lands + 16, 0), (up - 6, -0.06, "out"), (up + 4, 1.04), (down + 2, 1.0),
                          (down + 16, -0.07), (down + 26, 0), (END, 0)) if not side else
                     come(t, (0, 0), (go, 0, "out"), (go + 7, 0.40), (there, 0.3), (there + 8, -0.04), (up - 5, -0.05, "out"), (up + 5, 1.04), (down + 2, 1.0), (down + 16, -0.07), (down + 26, 0), (END, 0)), t.live(sway(0.03, 1, 0.2 * side - 0.1)))
        gaze = come(t, (0, 0), (34, 0), (42, 0 if side else -4), (50, 0 if side else -4), (58, 0 if side else 4), (68, 0 if side else 4), (up, 0), (END, 0))
        a.look = (lambda f: (gaze(f), 0.0))
        a.glad = (lambda f: up + 3 <= f < down + 12)
        a.gape = come(t, (0, 0.5 if not side else 0), (lands, 0.35 if not side else 0), (lands + 10, 0), (up - 4, 0, "out"), (up + 4, 1), (down + 8, 0.9), (down + 20, 0), (END, 0))
        if t.enters:
            for when in ([lands] if not side else [there]) + [down]:
                dust(t, None, x, y + 6, when, 0.75 * k, side, dur=24)
        return fellow(t, name, x, y, k, mat, turn, a, tie, ip, down + 30)
    if t.enters:
        burst(t, None, (256, 200), 6, cheer + 3, confetti(w=24, h=14), power=226, up=0.82, spread_=170, dur=66, seed=5, stagger=0.7, fall=0.75, flip=True)
    one("left", 121, 440, 1.10, enamel("#2f8cff"), -1, 27 if t.enters else 0, (56, 150) if t.enters else (34, 128))
    one("right", 391, 440, 1.10, enamel("#34c77b"), 1, 36 if t.enters else 0, (52, 158) if t.enters else (70, 160))
    mid = one("mid", 256, 466, 1.40, BRONZE, 0, 0, (32, 140) if t.enters else (12, 104), ("#2d62ca", "#1acde8"))
    if not t.enters:
        spark(t, 212, 196, 44, 34, parent=mid, dur=38)
        spark(t, 330, 434, 138, 32, parent=mid, dur=36)


def coronet(g, x, y, k, yaw, keys, tilt=17):
    """The king's crown as a ring with ten points, seen from a little above: the far half, the velvet, the near half.
    It may turn by less than 18 degrees either way: then no point goes round the edge."""
    pick = math.radians(tilt)

    def at(a, r, h):
        return x + k * r * sin(a), y + k * (h * math.cos(pick) + r * cos(a) * math.sin(pick))

    def rim(a):
        """Radius and height of the upper edge at an angle of the crown itself."""
        u = abs(((a / 36) % 1) - 0.5) * 2             # 1 at a point, 0 in the valley between two
        return 45 + 11 * u, -9 - 40 * u

    def half(f, far):
        turn_, mid = yaw(f), 180 if far else 0
        # The points and valleys of this half, held at the edge when they would go round it.
        ang = [clamp(18 * i + (turn_ if not far else turn_), -90, 90) for i in range(-6, 7)]
        top = [at(mid + a, *rim(mid + a - turn_)) for a in ang]
        low = [at(mid + a, 43, 15) for a in (90, 45, 0, -45, -90)]
        return top, low

    def near(f):
        top, low = half(f, False)
        return spline(*[(*p, 0) for p in top], (*low[0], 0), *low[1:-1], (*low[-1], 0))

    def far(f):
        top, low = half(f, True)
        return spline(*[(*p, 0) for p in top], (*low[0], 0), *low[1:-1], (*low[-1], 0))
    back, front = Morph(far, keys), Morph(near, keys)
    gems_ = ("#ff4d63", "#4fb6ff")

    def balls(which):
        for i in which:
            a = 36 * i
            b = g.group(d=B(lambda f, a=a: at(a + yaw(f), 56, -52), keys))
            b.fill(ell(0, 0, 10.5 * k), GOLD.dark)
            b.fill(ell(0, 0, 6.6 * k), rad((-2, -2), 9 * k, (0, "#ffffff"), (0.5, gems_[i % 2]), (1, tone(gems_[i % 2], -0.25))))
    g.paint(back, (GOLD.dark, 100, 14), lin((x - 50 * k, y - 50 * k), (x + 50 * k, y), "#c8780f", "#8f4706", "#e09a33"))
    balls((4, 5, 6))
    dome = spline(at(-90, 43, 4), (x - 33 * k, y - 27 * k), (x, y - 38 * k), (x + 33 * k, y - 27 * k), at(90, 43, 4), at(0, 43, 4))
    g.paint(dome, ("#6d0a2a", 100, 9), rad((x - 12 * k, y - 26 * k), 56 * k, "#ff6a86", "#d81f4b", "#8c0f34"))
    balls((3, 7))
    g.paint(front, (GOLD.dark, 100, 14), lin((x - 52 * k, y - 30 * k), (x + 52 * k, y + 20 * k), *GOLD.fill), (GOLD.hi, 90, 3.4))
    band = spline(*[at(a, 45, 3) for a in (-84, -42, 0, 42, 84)], closed=False)
    g.stroke(band, GOLD.line[0], 3.4, o=75)
    balls((8, 9, 0, 1, 2))
    for i in range(-2, 3):
        c = ("#ff3d58", "#35d9c4")[i % 2]
        s = g.group(d=B(lambda f, a=36 * i: at(a + yaw(f), 46, 6), keys), s=(100 * cos(34 * i), 100))
        s.fill(ell(0, 0, 8 * k), GOLD.dark)
        s.fill(ell(0, 0, 5.4 * k), rad((-2, -2), 8 * k, (0, "#ffffff"), (0.45, c), (1, tone(c, -0.25))))


@trophy("crowd_100", fit=(0.92, (256, 492)), acts=True)
def crowd(t):
    """They pop up one after another, the king last; his crown drops from above, sits askew, and he puts it straight."""
    ground(t, y=476, r=222)
    cols = ("#ff5a6b", "#ffb52e", "#9a6bff", "#2fc2d6", "#ff7d3c", "#34c77b", "#2f8cff", "#ff6ab0")
    kx, ky, kk = 256, 442, 1.24
    crowned, nudge = 88, 112
    # The eye goes slowly round them: the near ones pass before the far ones.
    turn = t.live(sway(5.6))
    keys = swing()
    cheer = (lambda f, a, n=30: during(f, a, a + n, 9)) if t.enters else (lambda f, a, n=30: 0.0)

    def stand(name, x, y, k, z, t0, hop, side):
        """The null one of them stands on: up out of the floor with a hop, then moved with the eye."""
        rise = come(t, (0, 0.0), (t0, 0.0, "out"), (t0 + 9, 1.06), (t0 + 20, 1), (END, 1))
        up = come(t, (0, 0), (t0, 0, "out"), (t0 + 10, -hop, "in"), (t0 + 20, 0), (END, 0))
        slide = come(t, (0, side * 60), (t0, side * 60, "out"), (t0 + 20, 0), (END, 0))
        give = come(t, (0, 0), (t0 + 2, -0.12), (t0 + 16, -0.05), (t0 + 20, 0.0, "out"), (t0 + 25, 0.13), (t0 + 34, -0.05), (t0 + 44, 0.02), (t0 + 54, 0), (END, 0))
        return pose(t, name, None, (x, y + 6 * k), d=lambda f: (slide(f) + z * sin(turn(f)), up(f)), k=lambda f: max(rise(f), 0.001), squash=give, step=3)

    def one(i, x, y, k, z, t0, hop=34, side=0, waves=None):
        to_king = 1 if x < 256 else -1
        root = stand("stand", x, y, k, z, t0, hop, side)
        a = nudge + 6 + (i * 5) % 13
        jump, bend = leap(20 * k, a - 4, 20, wind=7, crouch=0.07, stretch=0.05, land=0.08) if t.enters else ((lambda f: 0.0),) * 2
        wave = (lambda f: during(f, waves, waves + 62, 12) * (0.93 + 0.1 * math.sin(TAU * (f - waves) / 17))) if waves is not None and not t.enters else (lambda f: 0.0)
        glance = t.live(sway(2.6, 1, 0.13 * i))
        gaze = come(t, (0, 0.0), (crowned - 34, 0.0, "io"), (crowned - 16, 1), (nudge + 6, 1, "io"), (nudge + 26, 0.0), (END, 0))
        act = Act(y=jump, q=add(bend, t.live(sway(0.016, 2, 0.17 * i))),
                  arms=lambda f: 0.92 * cheer(f, a - 6, 32) + wave(f),
                  look=lambda f: (to_king * 4.0 * gaze(f) + glance(f) + 0.62 * turn(f), -6.5 * during(f, crowned - 30, crowned, 9) * gaze(f) - 1.5 * gaze(f)),
                  shut=blinks(*((118 + (i * 7) % 20 + 30,) if t.enters else (12 + (i * 37) % 120, 28 + (i * 37 + 60) % 130))),
                  glad=lambda f: (t.enters and a - 2 <= f < a + 24) or (not t.enters and waves is not None and waves + 6 <= f < waves + 60),
                  gape=lambda f: 0.9 * cheer(f, a - 4, 30) + (0.8 * during(f, waves, waves + 62, 9) if waves is not None and not t.enters else 0),
                  narrow=lambda f: 0.2)
        mat = enamel(cols[i])
        _, l = pawn(t, root, x, y, k, mat, act, small=True, step=3 if t.enters else 5)
        base = arc(x, y - 19, 59, 14, 16, 164, 4)
        l.stroke(base, mat.dark, 5, o=55)
        l.stroke(base.move(0, 5), mat.hi, 3.4, o=65)
    for i, (x, y, t0) in enumerate(((66, 312, 2), (170, 292, 12), (342, 292, 7), (446, 312, 17))):
        one(i, x, y, 0.64, -190, t0, 26)
    one(4, 94, 398, 0.82, -70, 24)
    one(5, 418, 398, 0.82, -70, 30, waves=46)
    if t.enters:
        burst(t, None, (256, 220), 16, nudge + 8, confetti(w=17, h=11), power=230, up=0.6, spread_=250, dur=56, seed=21, stagger=0.6, fall=0.5, flip=True)

    # ---- the king
    root = stand("king's place", kx, ky, kk, 0, 38, 46, 0)
    weight = come(t, (0, 0), (crowned - 2, 0, "out"), (crowned + 5, 0.10), (crowned + 16, -0.04), (crowned + 28, 0.015), (crowned + 40, 0), (END, 0))
    arms = come(t, (0, 0), (nudge - 12, 0), (nudge, 1.0), (nudge + 16, 0.96), (nudge + 34, 0), (END, 0))
    up_ = come(t, (0, 0.0), (crowned - 32, 0.0), (crowned - 18, 1), (nudge + 4, 0.8), (nudge + 20, 0), (END, 0))
    aside = t.live(sway(3.6, 1, 0.06))
    act = Act(q=add(weight, t.live(sway(0.013, 2))), lean=lambda f: 0.05 * during(f, crowned + 2, nudge - 2, 8) if t.enters else 0.0, arms=arms,
              look=lambda f: (aside(f) + 0.8 * turn(f), -8 * up_(f)), shut=blinks(*((crowned, 158) if t.enters else (34, 126, 134))),
              glad=lambda f: t.enters and nudge + 8 <= f < nudge + 36,
              gape=lambda f: 0.75 * during(f, crowned - 24, crowned, 7) + 0.9 * during(f, nudge + 4, nudge + 40, 9) if t.enters else 0.0,
              narrow=lambda f: 0.8 * during(f, crowned - 24, crowned, 6) if t.enters else 0.0)
    spans = ((0, 30), (60, 4), (150, 10)) if t.enters else ((0, 60),)
    king, _ = pawn(t, root, kx, ky, kk, SILVER, act, name="king", tie=("#df154d", "#ec3d50"), step=3 if t.enters else 5, spans=spans)
    tx, ty = kx, ky - 217 * kk
    drop = come(t, (0, -66), (crowned - 24, -66, "out"), (crowned - 12, -76, "in"), (crowned, 0, "out"), (crowned + 9, -20, "in"), (crowned + 18, 0), (END, 0))
    askew = add(come(t, (0, -20), (crowned - 26, -20), (crowned - 12, -8, "in"), (crowned, 15), (crowned + 9, 21), (crowned + 18, 15), (nudge, 16, "out"), (nudge + 7, -5), (nudge + 16, 2), (nudge + 25, 0), (END, 0)), t.live(sway(0.9, 2, 0.2)))
    spun = add(come(t, (0, -15), (crowned - 26, -15), (crowned + 12, 12), (nudge, 12), (nudge + 14, 0), (END, 0)), lambda f: 2.2 * turn(f))
    there = B(lambda f: 100 if f >= crowned - 25 else 0, 1) if t.enters else 100
    size = come(t, (0, 0.02), (crowned - 26, 0.02, "out"), (crowned - 17, 1.1), (crowned - 10, 1), (END, 1))
    crown = t.layer("crown", king, pivot=(tx, ty + 14), o=there, d=B(lambda f: (0.35 * turn(f), drop(f)), 2) if t.enters else B(lambda f: (0.35 * turn(f), 0), keys), r=B(askew, 2 if t.enters else swing(2)),
                    s=B(lambda f: (100 * size(f),) * 2, 3))
    coronet(crown, tx, ty, kk * 0.96, spun, Glide([*range(crowned - 25, crowned + 14, 6), nudge, nudge + 7, nudge + 14, 140, 160], spun, 0) if t.enters else keys)
    for i, x in enumerate((150, 362)):
        one(6 + i, x, 466, 0.96, 110, 50 + 7 * i, 30, side=-1 if i == 0 else 1)
    if t.enters:
        spark(t, 300, 96, nudge + 10, 46)
    else:
        spark(t, 206, 140, 8, 40, dur=36)
        spark(t, 316, 108, 104, 40, dur=36)
