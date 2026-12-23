"""What grows and what is saved: the first copy, the old-timer, the rescuer, the last seed. A sprout comes up
with its shell for a hat, an oak grows, blossoms and bears acorns, a lifebuoy is thrown into the sea, the last
seed opens under its glass. Afterwards they stand, turn a little and sway."""
from space import *  # noqa: F403
from art import trophy

LEAF = enamel("#41c942")


# ---- shapes that go from one drawing to the next -------------------------------------------------------

def few(rows, tol, most):
    """The frames that are enough: straight lines between them stay within `tol` of every row."""
    keep, i, n = [0], 0, len(rows)
    while i < n - 1:
        best = i + 1
        for j in range(i + 2, min(n, i + most + 1)):
            a, b, w = rows[i], rows[j], j - i
            if all(abs(u + (v - u) * (m - i) / w - x) <= tol for m in range(i + 1, j) for u, v, x in zip(a, b, rows[m])):
                best = j
            else:
                break
        keep.append(best)
        i = best
    return keep


class Sparse(Morph):
    """A Morph that keeps only the frames it needs: `tol` is how far, in pixels, a point may be from its place.
    A shape that rests costs nothing, one that flies gets a key for every two frames."""

    def __init__(self, fn, tol=0.9, t0=0, t1=END, most=15):
        super().__init__(fn, 1, t0, t1)
        self.tol, self.most, self.seen, self.kept = tol, most, {}, None

    def at(self, t):
        if t not in self.seen:
            self.seen[t] = self.fn(t)
        return self.seen[t]

    def frames(self):
        if self.kept is None:
            rows = [[v for p in self.at(t).pts for v in p] for t in range(self.t0, self.t1 + 1)]
            self.kept = [self.t0 + i for i in few(rows, self.tol, self.most)]
        return self.kept

    def _with(self, f):
        return Sparse(lambda t: f(self.at(t)), self.tol, self.t0, self.t1, self.most)


class Few(B):
    """A value with only the keys it needs, as `Sparse` for paths."""

    def __init__(self, fn, tol=0.3, t0=0, t1=END, most=20):
        super().__init__(fn, 1, t0, t1)
        self.tol, self.most = tol, most

    def map(self, f):
        return Few(lambda t: f(self.fn(t)), self.tol, self.t0, self.t1, self.most)

    def frames(self):
        rows = [v if isinstance(v, (tuple, list)) else (v,) for v in map(self.fn, range(self.t0, self.t1 + 1))]
        return [self.t0 + i for i in few(rows, self.tol, self.most)]


def between(a, b, k):
    """The path on the way from a to b; both have the same number of vertices."""
    return Path([tuple(lerp(u, v, k) for u, v in zip(p, q)) for p, q in zip(a.pts, b.pts)], a.closed)


def tween(*keys):
    """A path for every frame through (frame, path[, ease]) drawings, as `keyed` does for numbers."""
    way = keyed(*[(k[0], i, k[2] if len(k) > 2 else "io") for i, k in enumerate(keys)])

    def at(f):
        v = clamp(way(f), 0, len(keys) - 1)
        i = min(int(v), len(keys) - 2)
        return between(keys[i][1], keys[i + 1][1], v - i)
    return at


def okmix(a, b, k):
    """Between two colours without going through mud."""
    from kit import _from_oklab, _oklab
    (L0, a0, b0), (L1, a1, b1) = _oklab(a), _oklab(b)
    c0, c1 = math.hypot(a0, b0), math.hypot(a1, b1)
    h0, h1 = math.atan2(b0, a0), math.atan2(b1, a1)
    if min(c0, c1) < 0.035:         # white and grey have no hue of their own
        return _from_oklab(lerp(L0, L1, k), lerp(a0, a1, k), lerp(b0, b1, k))
    turn = (h1 - h0 + math.pi) % TAU - math.pi
    h, c = h0 + turn * k, lerp(c0, c1, k)
    return _from_oklab(lerp(L0, L1, k), c * math.cos(h), c * math.sin(h))


class Skin:
    """A drawing laid on something that bends and turns: `at(f, x, y)` says where a point of it is at a frame.
    Call it with a path (or a list of them); `lin` is a gradient that goes along."""

    def __init__(self, at, step=9):
        self.at, self.step = at, step

    def __call__(self, path):
        if isinstance(path, (list, tuple)):
            return [self(p) for p in path]
        return Morph(lambda f: path.map(lambda x, y: self.at(f, x, y)), self.step)

    def lin(self, a, b, *stops):
        return Grad(1, B(lambda f: self.at(f, *a), self.step), B(lambda f: self.at(f, *b), self.step), spread(stops))


def deep(s, z, step=None):
    """The skin of a drawing with depth: `z` is how far each point of it stands out to the eye, a number or a
    function of (x, y). It is as drawn when the solid `s` looks at us, and turns with it."""
    far = z if callable(z) else (lambda x, y: z)
    k = sin(PITCH)

    def at(f, x, y):
        a, b, p, h = cos(s.yaw(f)), sin(s.yaw(f)), sin(s.pitch(f)), far(x, y)
        return s.cx + (x - s.cx) * a + h * b, s.y(f, y) + (h * a - (x - s.cx) * b) * p - h * k
    return Skin(at, step or s.step)


def riding(g, s, x, y, z, step=None, **kw):
    """A group that goes where the point (x, y) of a drawing, `z` in front of its middle, is taken by the turn."""
    at = deep(s, z).at
    return g.group(pivot=(x, y), d=B(lambda f: tuple(round(p - q, 1) for p, q in zip(at(f, x, y), (x, y))), step or s.step), **kw)


def beside(s, r, y, az, step=None):
    """Where a layer stands that sits on the round side of `s`, as `Turned.spot` places a group: pivot, d, s."""
    def at(f):
        p = s.at(f, r, y, az)
        return round(p[0] - s.cx, 1), round(p[1] - y - r * sin(PITCH), 1), max(p[2], 0.02)
    return dict(pivot=(s.cx, y), d=B(lambda f: at(f)[:2], step or s.step), s=B(lambda f: (round(100 * at(f)[2]), 100), step or s.step))


def blade(g, skin, l, w, mat, curl=0.0, light=60, line=8, dew=True):
    """`big_leaf` on a skin: its foot at (0, 0), its tip at (0, -l)."""
    p = Path([(0, 0, -w * 0.25, -l * 0.08, w * 0.25, -l * 0.08), (w * 0.52, -l * 0.48, w * 0.56, -l * 0.22, w * 0.48, -l * 0.78),
              (curl * w, -l, w * 0.16 + curl * w, -l * 0.94, -w * 0.16 + curl * w, -l * 0.94),
              (-w * 0.52, -l * 0.48, -w * 0.48, -l * 0.78, -w * 0.56, -l * 0.22)])
    vein = spline((0, -l * 0.04), (curl * w * 0.2, -l * 0.45), (curl * w * 0.8, -l * 0.86), closed=False)
    a, b = diag(p.bbox(), light)
    g.paint(skin(p), (mat.dark, 100, line * 2 - 1), skin.lin(a, b, *mat.fill))
    g.stroke(skin(p.inset(5.5)), skin.lin(a, b, (0, mat.hi, 0.95), (0.3, mat.hi, 0.7), (0.62, mat.hi, 0)), 5)
    # A broad light along one fold of the leaf, its side veins and a bead of dew.
    side = 1 if math.cos(math.radians(light)) < 0 else -1
    fold = join(vein, Path([p.pts[2], p.pts[3], p.pts[0]] if side < 0 else [p.pts[2], (*p.pts[1][:2], *p.pts[1][4:6], *p.pts[1][2:4]), p.pts[0]], False))
    g.fill(skin(fold), skin.lin(a, b, (0, "#ffff92", 0.55), (1, "#b3ff4b", 0.04)))
    ribs = []
    for k in (0.26, 0.44, 0.62):
        for s in (-1, 1):
            u, v = (curl * w * k * 0.5, -l * k), (s * w * 0.36 * (1.12 - k * 0.7), -l * (k + 0.15))
            ribs.append(Path([(*u, *u, lerp(u[0], v[0], 0.5), u[1] - l * 0.03), (*v, *v, *v)], False))
    g.stroke(skin(ribs), mat.dark, 3.4, o=34)
    g.stroke(skin(vein), mat.dark, 5, o=70)
    g.stroke(skin(vein.move(2, 0)), mat.hi, 2.6, o=55)
    if dew:
        x, y, q = w * 0.27, -l * 0.27, w * 0.098
        h = g.group(d=B(lambda f: tuple(round(v, 1) for v in skin.at(f, x, y)), skin.step))
        h.fill(ell(0, 1, q, q * 0.92), rad((0, -q * 0.6), q * 1.6, "#d8ffff", "#3cae8c", "#dbff84"))
        h.fill(ell(-q * 0.27, -q * 0.35, q * 0.38, q * 0.25, -25), "#ffffff")
    return p


def in_air(yaw, root, side, l, a, lean, step, size=None, shut=None, flap=None, droop=None, far=sin(PITCH)):
    """The skin of a leaf in space, for `blade`: it grows from root(f) at the angle `a` (0 up, to the right of it
    where `side` is 1) and comes to the eye by `lean` of its length. shut(f): 1 folded along its vein and upright,
    0 open; flap(f) lifts it, droop(f) bends its tip, both in degrees. `far`: how far from above it is seen."""
    zero = (lambda f: 0.0)
    size, shut, flap, droop = size or (lambda f: 1.0), shut or zero, flap or zero, droop or zero

    def at(f, x, y):
        q, k = shut(f), size(f)
        ang = lerp(a, side * 5, q) + flap(f) + (droop(f) - side * 22 * max(0.0, -q)) * -y / l
        wide = x * (1 - 0.56 * clamp(q, -0.1, 1))
        X, Y = k * (-y * sin(ang) + wide * cos(ang)), k * (y * cos(ang) + wide * sin(ang))
        # The fold: the vein lies lower than the edges, and the lower edge nearer than the upper one.
        Z = k * (-y * lean + side * wide * 0.55 + 0.10 * abs(wide))
        c, d, (x0, y0) = cos(yaw(f)), sin(yaw(f)), root(f)
        return x0 + X * c + Z * d, y0 + Y + (Z * c - X * d) * far - Z * far
    return Skin(at, step)


def big_leaf(g, x, y, l, w, ang, mat=LEAF, curl=0.0, line=8, light=None):
    """A leaf from its foot, with its vein; `ang` 0 points up. `light`: where the light comes from in the
    leaf's own drawing, when its layer turns it."""
    p = Path([(0, 0, -w * 0.25, -l * 0.08, w * 0.25, -l * 0.08), (w * 0.52, -l * 0.48, w * 0.56, -l * 0.22, w * 0.48, -l * 0.78),
              (curl * w, -l, w * 0.16 + curl * w, -l * 0.94, -w * 0.16 + curl * w, -l * 0.94),
              (-w * 0.52, -l * 0.48, -w * 0.48, -l * 0.78, -w * 0.56, -l * 0.22)]).rot(ang, (0, 0)).move(x, y)
    vein = spline((0, -l * 0.04), (curl * w * 0.2, -l * 0.45), (curl * w * 0.8, -l * 0.86), closed=False).rot(ang, (0, 0)).move(x, y)
    light = ang * 0.4 + 60 if light is None else light
    g.stroke(p, mat.dark, line * 2 - 1)
    body(g, p, mat, w=line - 2, edge=5, ang=light)
    if l > 90:
        # A broad highlight along one fold of the leaf, its side veins and a bead of dew.
        side = 1 if math.cos(math.radians(light)) < 0 else -1
        fold = join(vein, Path([p.pts[2], p.pts[3], p.pts[0]] if side < 0 else [p.pts[2], (*p.pts[1][:2], *p.pts[1][4:6], *p.pts[1][2:4]), p.pts[0]], False))
        g.fill(fold, lin(*diag(p.bbox(), light), (0, "#ffff92", 0.55), (1, "#b3ff4b", 0.04)))
        ribs = []
        for k in (0.26, 0.44, 0.62):
            for s in (-1, 1):
                a, b = (curl * w * k * 0.5, -l * k), (s * w * 0.36 * (1.12 - k * 0.7), -l * (k + 0.15))
                ribs.append(Path([(*a, *a, lerp(a[0], b[0], 0.5), a[1] - l * 0.03), (*b, *b, *b)], False).rot(ang, (0, 0)).move(x, y))
        g.stroke(ribs, mat.dark, 3.4, o=34)
        px, py = p.pts[1][:2]
        dx, dy = lerp(x, px, 0.54), lerp(y, py, 0.54)
        q = w * 0.098
        g.fill(ell(dx, dy + 1, q, q * 0.92), rad((dx, dy - q * 0.6), q * 1.6, "#d8ffff", "#3cae8c", "#dbff84"))
        g.fill(ell(dx - q * 0.27, dy - q * 0.35, q * 0.38, q * 0.25, -25), "#ffffff")
    g.stroke(vein, mat.dark, 5, o=70)
    g.stroke(vein.move(2, 2), mat.hi, 2.6, o=55)
    return p


@trophy("first_copy", fit=(1.10, (256, 494)), acts=True)
def sprout(t):
    """The first seed: a pot drops in, and the sprout comes up with half of the seed on its head like a hat, opens
    its leaves and throws the hat off."""
    up, open_, off, down_ = 50, 71, 73, 101
    clay = enamel("#137f90")
    yaw = add(come(t, (0, -215, "go"), (44, 6), (66, 0), (END, 0)), t.live(sway(16)))
    s = Turned(yaw, lambda f: 14.2, step=grid(t, yaw, 46))
    far = sin(14.2)
    # The pot falls from above, turning, hits the floor with its edge and hops once.
    high = come(t, (0, -168, "out"), (12, -182, "in"), (31, 0, "out"), (39, -15, "in"), (47, 0), (END, 0))
    size = come(t, (0, 0.0, "out"), (16, 0.86), (30, 1), (END, 1))
    tilt = come(t, (0, -34), (12, -20), (31, 7), (39, -3), (47, 1.5), (58, 0), (END, 0))
    press = come(t, (0, 0), (24, -0.04), (31, -0.05, "out"), (35, 0.08), (42, -0.02), (49, 0.035), (58, 0), (up + 1, 0.03, "out"), (up + 8, -0.035), (up + 20, 0.01), (up + 32, 0), (END, 0))
    shadow_of(t, 482, 124, height=lambda f: high(f) - 120 * (1 - size(f)))
    root = pose(t, "root", None, (256, 478), d=lambda f: (0, high(f)), r=tilt, k=size, squash=press)

    back = t.layer("pot back", root)
    e = ell(256, 322, 112, 27)
    back.stroke(e, clay.dark, 16)
    back.fill(e, lin((144, 300), (368, 346), "#6a2c12", "#8d4320", "#b45c30"))
    earth = lin((160, 306), (352, 346), "#5a3420", "#7a4a2c", "#42241a")
    back.fill(ell(256, 326, 96, 20), earth)

    def crumbs(g, front):
        """Clods in the soil: they go round with the pot."""
        for r, az, k in ((58, 24, 6), (72, 74, 5), (50, 122, 6), (76, 168, 5), (46, 216, 7), (74, 252, 6), (52, 300, 5), (78, 330, 6)):
            shows = B(lambda f, az=az: 100 if (cos(az + s.yaw(f)) > 0.12) == front else 0, 1)
            if any(shows.fn(f) for f in range(0, END + 1, 3)):
                h = g.group(d=B(lambda f, r=r, az=az: tuple(round(v, 1) for v in s.at(f, r, 327, az)[:2]), s.step), o=shows)
                h.fill(ell(0, 0, k, k * 0.55), "#a06a44", o=80)
    crumbs(back, False)

    # The plant. Where its head is: below the soil, up past its height, and down on it.
    sunk = come(t, (0, 178), (up, 178, "out"), (up + 13, 22), (up + 22, 36), (off, 34, "in"), (off + 13, -9), (off + 25, 6), (off + 38, -2), (off + 50, 0), (END, 0))
    grown = come(t, (0, 0.44), (up, 0.44, "out"), (up + 18, 0.6, "io"), (open_ + 14, 1.02), (open_ + 27, 0.99), (open_ + 40, 1), (END, 1))
    swing = add(come(t, (0, 0), (up, 0), (up + 9, -7), (up + 20, 5), (off + 5, -9, "out"), (off + 17, 6), (off + 31, -3), (off + 46, 0), (END, 0)), t.live(sway(6, 1, -0.06)))
    frames = [0, up, *range(up + 2, 104, 3), *range(108, 150, 7), *range(150, END, 10), END] if t.enters else 9

    def head(f):
        return 256 + swing(f), 176 + sunk(f)

    def stalk(f, dx=0.0):
        """It is a curve in space as well: seen from its side it leans to the eye."""
        x, y = head(f)
        y = min(y, 346)
        b = 13 * sin(yaw(f)) if f > 40 or not t.enters else 0
        return spline((256 + dx, 352), (262 + dx + (x - 256) * 0.1 + b, lerp(352, y, 0.36)), (250 + dx + (x - 256) * 0.55 + 0.4 * b, lerp(352, y, 0.72)), (x + dx, y), closed=False)
    plant = t.layer("plant", root, ip=up if t.enters else 0)
    thick = B(lambda f: 17 * clamp(1 + sunk(f) / 210, 0.72, 1.1), frames)
    stem = Morph(stalk, frames)
    plant.stroke(stem, LEAF.dark, thick.map(lambda v: v + 14))
    plant.stroke(stem, lin((246, 180), (270, 330), *LEAF.fill), thick)
    plant.stroke(Morph(lambda f: stalk(f, -4), frames), LEAF.hi, 4, o=85)

    # Two leaves and the bud between them. Shut, they stand upright, folded along the vein.
    shut = come(t, (0, 1), (open_ - 1, 1, "in"), (open_ + 9, 0.1, "out"), (open_ + 15, -0.17), (open_ + 27, 0.09), (open_ + 39, -0.03), (open_ + 50, 0), (END, 0))

    for side, l, w, a, late, lean, ph in ((1, 178, 112, 58, 4, 0.20, -0.05), (-1, 196, 122, -54, 0, 0.26, -0.12)):
        skin = in_air(yaw, lambda f: (head(f)[0], head(f)[1] + 31 * grown(f)), side, l, a, lean, frames, grown, lambda f, late=late: shut(max(0.0, f - late)),
                      t.live(sway(2.2, 1, ph)), t.live(sway(5, 1, ph - 0.14)), far)
        blade(plant, skin, l, w, LEAF, curl=side * 0.12, light=60 - a)

    def bud(f, x, y):
        k = grown(f) * lerp(1, 0.94, shut(f))
        ang = 4 + 0.5 * swing(f) + t.live(sway(1.6, 1, -0.16))(f)
        x *= 1 - 0.30 * clamp(shut(f), -0.1, 1)
        z = 20 * math.sqrt(max(0.0, 1 - (x / 36) ** 2)) + 8          # it is round, and nearer than the leaves
        x0, y0 = head(f)
        X, Y = k * (x * cos(ang) - y * sin(ang)), k * (y * cos(ang) + x * sin(ang))
        return x0 + X * cos(yaw(f)) + z * k * sin(yaw(f)), y0 + 16 * k + Y
    blade(plant, Skin(bud, frames), 97, 63, enamel("#9fea38"), light=61, line=8)

    if t.enters:
        def clod(g, i):
            k = 5 + 3.2 * (i % 3)
            c = poly((-k, -k * 0.5), (-k * 0.1, -k), (k, -k * 0.35), (k * 0.6, k * 0.8), (-k * 0.6, k * 0.7), r=k * 0.35)
            g.stroke(c, "#2c140c", 6)
            g.fill(c, ("#8d5836", "#6d4028", "#b07c52")[i % 3])
        burst(t, root, (256, 320), 3, 31, clod, power=96, up=0.6, spread_=110, dur=24, fall=1.7, seed=3, stagger=0.6)
        burst(t, root, (256, 322), 6, up + 1, clod, power=112, up=0.5, spread_=120, dur=36, fall=1.35, seed=7, stagger=0.5)

    # The near half of the soil hides what is still below; it heaves before the sprout breaks through.
    heap = come(t, (0, 0), (36, 0), (43, 13), (46, 8), (up, 26, "out"), (up + 12, 6), (up + 24, 5), (END, 5))
    soil_step = [0, 36, *range(38, up + 14, 2), up + 24, END] if t.enters else 9

    def near(f):
        m = heap(f)
        top = spline((352, 326), (309, 328 - 0.35 * m), (277, 331 - m), (256, 332 - 1.12 * m), (235, 331 - m), (203, 328 - 0.35 * m), (160, 326), closed=False)
        return join(arc(256, 322, 104, 27, 176, 4, 4), top)
    soil = t.layer("soil", root)
    soil.fill(Morph(near, soil_step), earth)
    soil.stroke(Morph(lambda f: spline((309, 329 - 0.35 * heap(f)), (277, 333 - heap(f)), (256, 334 - 1.12 * heap(f)), (235, 333 - heap(f)), (203, 329 - 0.35 * heap(f)), closed=False), soil_step), "#b07c52", 4,
                o=B(lambda f: 26 + 50 * clamp((heap(f) - 6) / 14), soil_step))
    crumbs(soil, True)

    # Half of the seed it came from: its hat on the way up, then it lies on the soil and goes round with the pot.
    lies = (62, 326, 98)
    way = come(t, (0, 0.0), (off, 0.0, "lin"), (down_, 1.0), (END, 1))
    skip = come(t, (0, 0), (down_, 0, "out"), (down_ + 5, -9, "in"), (down_ + 10, 0), (END, 0))

    def hat(f):
        x, y, _ = s.at(f, *lies)
        y += skip(f) - 12
        q = way(f)
        if q >= 1:
            return x - 318, y - 314
        x0, y0 = head(f)
        x0, y0 = x0 + 2 + 4 * swing(f) / 14, y0 + 20 * grown(f) - 168 * grown(f)
        return lerp(x0, x, q) + 150 * q * (1 - q) - 318, lerp(y0, y, q) - 4 * 46 * q * (1 - q) - 314
    turn = add(come(t, (0, -4), (up, -4), (up + 9, 6), (off, -8, "lin"), (down_, 374, "out"), (down_ + 9, 354), (down_ + 19, 364), (down_ + 29, 359), (down_ + 38, 360), (END, 360)), lambda f: 6 * way(f))
    hat_step = [up, *range(up + 1, down_ + 40, 2), *[f for f in s.step if f > down_ + 40], END] if t.enters else s.step
    shell = t.layer("seed", root, pivot=(318, 314), ip=up if t.enters else 0, d=B(hat, hat_step), r=B(turn, hat_step if t.enters else 9),
                    s=B(lambda f: (100 * lerp(0.94, 1, way(f)),) * 2, hat_step if t.enters else 9))
    nut = enamel("#e8b25a")
    half = spline((286, 318), (300, 292), (326, 288), (350, 304), (352, 322, 0), (318, 328), (288, 326, 0))
    shell.stroke(half, nut.dark, 14)
    body(shell, half, nut, w=5, edge=4)
    shell.stroke(spline((300, 312), (314, 300), (334, 300), closed=False), "#fff6d6", 4, o=80)

    # The pot. Turned on a wheel: its outline stands still, what is on it goes round.
    front = t.layer("pot", root)
    prof = [(103, 344, 0), (82, 440), (73, 460, 0)]
    pot = lathe(256, prof, far, top=False)
    front.stroke(pot, clay.dark, 16)
    front.fill(pot, lin((150, 360), (362, 380), "#0e7993", "#25d1cb", "#87fff1", "#1bbeba", "#08718f", "#074473"))
    front.fill(pot, lin((256, 350), (256, 474), (0, "#14255c", 0.7), (0.38, "#14255c", 0), (1, "#14255c", 0.38)))
    front.stroke(poly((172, 372), (184, 442), closed=False), "#dffffb", 5, o=80)
    front.stroke(arc(256, 456, 68, 15, 24, 156, 4), "#4fd8e6", 4, o=45)
    r = radius(prof)
    for i in range(12):
        # Lozenges all the way round, and between them the two medals.
        az = 30 * i
        if i % 6 == 0:
            continue
        h = s.spot(front, r(414), 412, az)
        big_ = i % 6 in (1, 5)
        p = poly((256, 392), (269, 412), (256, 432), (243, 412), r=3) if big_ or i % 6 == 3 else ell(256, 412, 6)
        h.paint(p, (clay.dark, 60, 5), "#ffe2a6")
    rim = join(arc(256, 322, 118, 29, 0, 180, 8), arc(256, 356, 112, 26, 180, 0, 8))
    front.stroke(rim, GOLD.dark, 16)
    front.fill(rim, lin((138, 330), (374, 350), *round_bands(GOLD)))
    front.stroke(arc(256, 327, 112, 28, 14, 166, 8), "#ffe6d0", 5, o=90)
    for i in range(18):
        h = s.spot(front, 116, 341, 20 * i + 10)
        h.paint(ell(256, 342, 4.6), ("#b5520a", 100, 3), "#fff3b8")
    for az in (0, 180):
        # An arrow up: it was given, not taken.
        badge = s.spot(front, r(414), 412, az)
        if t.enters and az == 180:
            badge.fill(ell(256, 414, 41), GOLD.dark)
        jewel(badge, 256, 414, 29, "#036995")
        sign = poly((256, 384), (286, 416), (268, 416), (268, 446), (244, 446), (244, 416), (226, 416), r=5).scale(0.73, c=(256, 416)).move(0, -3)
        badge.stroke(sign, clay.dark, 8, o=80)
        badge.fill(sign, lin((226, 384), (286, 446), "#fff3e4", "#ffe0c2"))
        if t.enters and az == 0:
            wink(badge, [ell(256, 414, 27)], up, 30, 55, "#fff6c0")
    if t.enters:
        spark(t, 396, 128, 118, 36, parent=root, dur=40)
    else:
        spark(t, 118, 118, 24, 36, parent=root, dur=44)
        spark(t, 362, 330, 112, 32, parent=root, dur=44)


# ---- trees ---------------------------------------------------------------------------------------------

def cloud(cx, cy, rx, ry, n=9, seed=0, puff=0.56, a0=0.0):
    """The outline of a heap of leaves (or of a cloud): round bulges that meet in sharp nicks."""
    rnd = random.Random(seed)
    nicks = []
    for i in range(n):
        a = TAU * (i + rnd.uniform(-0.16, 0.16)) / n + a0
        q = 0.87 + rnd.uniform(-0.035, 0.035)
        nicks.append((cx + rx * q * math.cos(a), cy + ry * q * math.sin(a)))
    out = []
    for i in range(n):
        p, b, z = nicks[i - 1], nicks[i], nicks[(i + 1) % n]

        def bulge(u, v):
            dx, dy = v[0] - u[0], v[1] - u[1]
            return dy * puff, -dx * puff        # outward, for a path that runs clockwise on the screen
        i0, o0 = bulge(p, b), bulge(b, z)
        out.append((*b, b[0] - (b[0] - p[0]) * 0.02 + i0[0], b[1] - (b[1] - p[1]) * 0.02 + i0[1],
                    b[0] + (z[0] - b[0]) * 0.02 + o0[0], b[1] + (z[1] - b[1]) * 0.02 + o0[1]))
    return Path(out)


SUMMER = ("#0f6428", "#2b9440", "#52c044", "#a9ec5c")


def clump(l, cx, cy, rx, ry, seed=0, n=9, paint=SUMMER, line=16, yaw=None, step=9):
    """A heap of leaves with light on its upper left and shade below. `paint`: outline, shade, middle, light;
    each a colour or a B of colours. `yaw`: how far it is turned; a heap is a ball, so its outline stays and what is
    on its near side goes round."""
    dark, low, mid, high = paint
    whole = cloud(cx, cy, rx, ry, n, seed)
    box = whole.bbox()
    l.stroke(whole, dark, line)
    l.fill(whole, low)
    # The deeper it lies, the less light falls: a cold shade from below, over any colour of leaves.
    l.fill(whole, lin((cx - rx * 0.5, cy - ry), (cx + rx * 0.45, cy + ry), (0, "#1a0f4a", 0), (0.5, "#1a0f4a", 0.02), (1, "#1a0f4a", 0.36)))
    inner = near = l
    if yaw:
        inner, near = (l.group(d=B(lambda f, k=k: (round(k * rx * sin(yaw(f)), 1), 0), step)) for k in (0.34, 0.62))
    middle = cloud(cx - 0.07 * rx, cy - 0.12 * ry, rx * 0.86, ry * 0.8, n, seed + 1, a0=0.3)
    inner.fill(middle, mid)
    light = cloud(cx - 0.20 * rx, cy - 0.33 * ry, rx * 0.60, ry * 0.48, max(6, n - 2), seed + 2, a0=0.1)
    inner.fill(light, high)
    inner.fill(light, lin((cx - rx * 0.6, cy - ry * 0.8), (cx + rx * 0.2, cy + ry * 0.1), (0, "#ffffff", 0.42), (1, "#ffffff", 0)))
    # Leaves that stick out: light ones at the edge of the light, dark ones in the shade.
    rnd = random.Random(seed + 5)
    lights, darks = [], []
    for i in range(6):
        a = math.radians(-20 + 36 * i + rnd.uniform(-8, 8))
        x, y = cx - 0.12 * rx + 0.60 * rx * math.cos(a), cy - 0.16 * ry + 0.56 * ry * math.sin(a)
        turn = math.degrees(a) + 90 + rnd.uniform(-35, 35)
        (lights if i in (0, 1, 3, 4) else darks).append(leaf(x, y, turn, 0.20 * rx, 0.11 * rx))
    near.fill(lights, high, o=88)
    near.fill([leaf(cx + dx * rx, cy + dy * ry, r, 0.17 * rx, 0.09 * rx) for dx, dy, r in ((-0.44, -0.42, -50), (-0.30, -0.50, 25), (-0.02, -0.30, 60), (-0.36, -0.12, -20))], mid, o=80)
    near.fill([leaf(cx + dx * rx, cy + dy * ry, r, 0.17 * rx, 0.09 * rx) for dx, dy, r in ((0.56, 0.36, 130), (0.18, 0.62, 170), (-0.40, 0.56, 215))], mid, o=55)
    l.stroke(whole.inset(line * 0.42), lin((box[0], box[1]), (cx + rx * 0.2, cy + ry * 0.5), (0, "#ffffff", 0.6), (0.55, "#ffffff", 0.12), (1, "#ffffff", 0)), 3.6)
    return whole


def limb(*pts):
    """A tapering branch along (x, y, half its width)."""
    left, right = [], []
    for i, (x, y, w) in enumerate(pts):
        a, b = pts[max(0, i - 1)], pts[min(len(pts) - 1, i + 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        k = math.hypot(dx, dy)
        nx, ny = -dy / k, dx / k
        left.append((x + nx * w, y + ny * w))
        right.append((x - nx * w, y - ny * w))
    return spline(*left, *reversed(right), k=0.5)


def wood(g, paths, mat, a, b, line=16):
    """Trunk and branches as one piece: outlined together, then filled together."""
    g.stroke(paths, mat.dark, line)
    hi, mid, lo = mat.fill
    for p in paths:
        g.fill(p, lin(a, b, mix(hi, mat.hi, 0.35), hi, mid, lo, mix(lo, mat.dark, 0.3)))
        g.stroke(p.inset(5.5), lin(a, b, (0, mat.hi, 0.75), (0.42, mat.hi, 0.28), (0.62, mat.hi, 0)), 3.6)


@trophy("veteran", fit=(0.97, (256, 492)), acts=True)
def oak(t):
    """The old-timer: a bare oak shoots up out of its hill, bursts into blossom, turns green from one side to the
    other and bears its acorns; then its lodger looks out."""
    up, burst_, green, ripe, wakes = 9, 36, 67, 92, 100
    SPRING, FADED = ("#a02a68", "#e86aa3", "#ffa6cb", "#ffd6e6"), ("#86803f", "#cbd07e", "#e4eda0", "#f8fbd8")
    yaw = add(come(t, (0, -40), (up, -40, "out"), (52, 5), (72, 0), (END, 0)), t.live(sway(15)))
    s = Turned(yaw, cx=258, foot=430, step=grid(t, yaw, 40))
    lean = add(come(t, (0, 0), (up, 0.0), (22, -0.06), (36, 0.045), (50, -0.03), (66, 0.018), (84, -0.008), (100, 0), (END, 0)), t.live(sway(0.022, 1, -0.1)))
    slow = 9

    swell_ = come(t, (0, 0.0, "out"), (14, 1.05), (22, 0.98), (32, 1), (END, 1))
    grass = enamel("#58b947")
    shadow_of(t, 486, 180).tr["s"] = B(lambda f: (100 * swell_(f), 14 * swell_(f)), 3)
    hill = t.layer("hill", pivot=(256, 484), s=B(lambda f: (100 * (0.3 + 0.7 * swell_(f)) if swell_(f) > 0.01 else 0, 100 * swell_(f)), 2 if t.enters else 9))
    h = spline((56, 474, 0), (98, 428), (178, 402), (256, 394), (334, 402), (414, 428), (456, 474, 0), (256, 492))
    hill.stroke(h, SUMMER[0], 16)
    hill.fill(h, "#58b947")
    hill.fill(h, lin((256, 394), (256, 490), (0, "#ffffff", 0.34), (0.30, "#ffffff", 0.05), (0.31, "#0b3a5c", 0.02), (0.75, "#0b3a5c", 0.22), (1, "#0b3a5c", 0.36)))
    hill.stroke(spline((92, 446), (122, 424), (182, 409), (256, 402), (330, 409), closed=False), lin((92, 440), (330, 409), (0, "#ffffff", 0.2), (0.3, "#ffffff", 0.8), (1, "#ffffff", 0)), 5)
    # What grows on the hill goes round with it: the nearer it is, the farther.
    for x, y, z in ((112, 452, 40), (164, 430, 20), (352, 432, 20), (404, 456, 40)):
        riding(hill, s, x, y, z).stroke(svg(f"M{x - 9} {y} L{x - 4} {y - 14} L{x} {y} L{x + 6} {y - 17} L{x + 10} {y}")[0], SUMMER[0], 5, o=70)
    for i, (x, y, size, z) in enumerate(((144, 456, 15, 70), (196, 466, 10, 100), (350, 458, 14, 74), (306, 472, 9, 110))):
        b = 44 + 9 * i
        d = riding(hill, s, x, y, z).group(pivot=(x, y), s=B(come(t, (0, 0), (b, 0, "out"), (b + 10, 126), (b + 20, 94), (b + 30, 100), (END, 100)), 3).map(lambda v: (v, v)))
        d.fill(star(x, y, size, size * 0.5, 6, round_out=5), "#ffffff")
        d.fill(ell(x, y, size * 0.34), "#ffb400")

    # The tree shoots up thin and fills out.
    tall = come(t, (0, 0.0), (up, 0.0, "out"), (up + 20, 1.05), (up + 31, 0.98), (up + 42, 1), (END, 1))
    thin = come(t, (0, -0.42), (up, -0.42, "out"), (up + 24, 0.02), (up + 34, 0), (burst_ + 6, 0.03, "out"), (burst_ + 18, -0.02), (burst_ + 32, 0), (END, 0))
    tree = pose(t, "tree", None, (256, 428), lean=lean, squash=thin, k=tall, step=[0, *range(up, 112, 2), *range(112, END, 9), END] if t.enters else slow)

    def coat(slot, late, dl):
        """The colour of a heap: in blossom, then green; `late`: how many frames after the first leaf it turns.
        The blossom pales before the leaves are out."""
        a, m, b = (tone(c[slot], dl) for c in (SUMMER, FADED, SPRING))
        if not t.enters:
            return a
        n = green + round(late)
        return K((0, b), (n, b, "in"), (n + 6, m, "out"), (n + 15, a), (END, a))

    def heap(name, cx, cy, rx, ry, z, seed, born, late, dl=0.0, n=9):
        """A ball of leaves at the depth z. It comes out of its bough, draws in when it changes, and rustles."""
        g = green + late
        size = come(t, (0, 0.0), (born, 0.0, "out"), (born + 11, 1.10), (born + 20, 0.96), (born + 29, 1), (g - 2, 1), (g + 5, 0.93), (g + 14, 1.05), (g + 23, 0.99), (g + 31, 1), (END, 1))
        at = deep(s, z).at
        fr = [born, *range(born + 1, born + 30, 2), *range(born + 34, 132, 4), *range(136, END, 9), END] if t.enters else slow
        rustle = t.live(lambda f: (3 * math.sin(TAU * (f / END + seed * 0.13)), 2.4 * math.sin(TAU * (f / END + seed * 0.17 + 0.2)))) if not t.enters else \
            (lambda f: tuple(a * smooth((f - 64) / 108) for a in (3 * math.sin(TAU * (f / END + seed * 0.13)), 2.4 * math.sin(TAU * (f / END + seed * 0.17 + 0.2)))))

        def place(f):
            p, q = at(f, cx, cy), rustle(f)
            return p[0] - cx + q[0], p[1] - cy + q[1]
        l = t.layer(name, tree, pivot=(cx, cy), ip=born if t.enters else 0, d=B(place, fr), s=B(lambda f: (100 * max(size(f), 0),) * 2, fr),
                    r=B(t.live(sway(1.5, 1, seed * 0.21)), slow))
        clump(l, cx, cy, rx, ry, seed, n, [coat(i, late, dl) for i in range(4)], yaw=yaw, step=s.step)
    heap("leaves back l", 136, 216, 80, 64, -45, 3, burst_, 2, -0.045)
    heap("leaves back r", 378, 214, 82, 66, -50, 7, burst_ + 3, 18, -0.045)

    # Trunk and boughs: the boughs reach out of the trunk, in all directions.
    bark = enamel("#8f5c36")
    tr = t.layer("trunk", tree)
    reach = come(t, (0, 0.12), (up + 5, 0.12, "out"), (up + 25, 1.06), (up + 36, 0.98), (up + 48, 1), (END, 1))
    grow = [0, *range(up, 60, 3), *[f for f in s.step if f > 60]] if t.enters else s.step

    trunk = spline((180, 430, 0), (212, 402), (222, 350), (216, 286), (228, 236), (258, 226), (290, 238), (302, 286), (298, 350), (308, 402), (340, 430, 0), (296, 422), (258, 436), (220, 422))
    # The roots stand round the foot, one of them towards us.
    trunk = deep(s, lambda x, y: (34 if x < 256 else 14) * clamp((y - 360) / 60) * clamp(abs(x - 258) / 60), [f for f in grow if f >= 50 or not t.enters])(trunk)
    # Each limb: where it leaves the trunk, how deep its end lies, and its pieces.
    limbs = [((236, 306), -90, 112, [(236, 306, 21), (206, 252, 14), (160, 218, 10), (112, 206, 4)], [(178, 230, 8), (162, 196, 7), (138, 172, 3)]),
             ((238, 272), 60, 168, [(238, 272, 20), (214, 204, 14), (186, 150, 9), (168, 98, 3.5)], [(200, 176, 7), (168, 158, 6), (134, 136, 3)]),
             ((260, 268), -30, 300, [(260, 268, 20), (264, 184, 14), (254, 116, 9), (262, 52, 3.5)], [(258, 146, 7), (282, 116, 6), (296, 84, 3)], [(255, 128, 6), (234, 104, 5), (224, 78, 3)]),
             ((282, 278), 60, 348, [(282, 278, 20), (308, 212, 14), (334, 156, 9), (348, 96, 3.5)], [(322, 180, 7), (352, 162, 6), (382, 136, 3)]),
             ((286, 306), -80, 408, [(286, 306, 20), (318, 254, 13), (360, 224, 9), (408, 206, 3.5)], [(346, 234, 7), (372, 206, 5), (392, 170, 3)])]

    def reaching(g, root, z, x):
        """A limb grows out of its root, and comes nearer or goes away as the tree turns."""
        return g.group(pivot=root, s=B(lambda f: (100 * reach(f) * (cos(yaw(f)) + z / (x - root[0]) * sin(yaw(f))), 100 * reach(f)), grow))
    for root_, z, x, *pieces in limbs:
        reaching(tr, root_, z, x).stroke([limb(*p) for p in pieces], bark.dark, 16)
    tr.stroke(trunk, bark.dark, 16)
    hi, mid, lo = bark.fill
    a, b = (170, 190), (372, 396)
    grain = lin(a, b, mix(hi, bark.hi, 0.35), hi, mid, lo, mix(lo, bark.dark, 0.3))
    edge = lin(a, b, (0, bark.hi, 0.75), (0.42, bark.hi, 0.28), (0.62, bark.hi, 0))
    for root_, z, x, *pieces in limbs:
        g = reaching(tr, root_, z, x)
        for p in pieces:
            g.fill(limb(*p), grain)
            g.stroke(limb(*p).inset(5.5), edge, 3.6)
    tr.fill(trunk, grain)
    tr.stroke(trunk.inset(5.5), edge, 3.6)
    girth = 40
    for p in (spline((228, 398), (230, 350), (228, 296), closed=False), spline((284, 402), (286, 372), closed=False), spline((288, 306), (289, 282), (292, 256), closed=False), spline((246, 414), (250, 398), closed=False)):
        tr.stroke(s.wrap(p, girth, step=grow), bark.dark, 5.5, o=65)
    hollow = tr.group(**beside(s, girth, 344, 0, grow))
    hole = ell(258, 344, 23, 29)
    hollow.stroke(hole, bark.dark, 13)
    hollow.stroke(hole.move(-1.5, 2.5), lin((240, 316), (280, 374), (0, bark.hi, 0.1), (1, bark.hi, 0.95)), 4)
    hollow.fill(hole, lin((250, 316), (268, 374), "#1a0b05", "#4a2a14"))
    # The lodger. It sits deep in the hollow, so it goes less far than the rim when the tree turns.
    sits = come(t, (0, 50), (wakes, 50, "out"), (wakes + 11, -5), (wakes + 20, 2), (wakes + 28, 0), (END, 0))
    look = add(come(t, (0, -4), (wakes + 10, -4), (wakes + 17, 4), (wakes + 30, 4), (wakes + 40, 0), (END, 0)), t.live(sway(4)))
    nod = lambda f: (-0.32 * girth * sin(yaw(f)) + 0.25 * look(f), sits(f) + 1.2 * math.sin(TAU * 2 * f / END))
    den = t.layer("owl", tree, ip=wakes if t.enters else 0, **beside(s, girth, 344, 0, grow)).clip(hole)
    fr = [wakes, *range(wakes + 1, wakes + 42, 2), *range(wakes + 44, END, 6), END] if t.enters else 9
    owl = den.group(d=B(nod, fr))
    coat_ = spline((235, 322, 0), (247, 331), (269, 331), (281, 322, 0), (283, 350), (275, 390), (241, 390), (233, 350))
    owl.fill(coat_, lin((240, 322), (280, 384), "#e9c89a", "#a9794a", "#6a4526"))
    lids_ = (wakes + 24,) if t.enters else (52, 128, 140)

    def shut(f):
        return max(smooth((f - a) / 3) * (1 - smooth((f - a - 4) / 4)) for a in lids_)
    winks = sorted({0, END, *[a + k for a in lids_ for k in (0, 2, 3, 5, 7, 8)]})
    for sx in (-1, 1):
        x = 258 + sx * 9.5
        owl.fill(ell(x, 345, 10.6), "#fff0cf")
        e = owl.group(pivot=(x, 345), s=B(lambda f: (100, 100 - 92 * shut(f)), winks))
        e.fill(ell(x, 345, 8), "#ffb81f")
        q = e.group(d=B(lambda f: (0.5 * look(f), 0), fr))
        q.fill(ell(x, 345, 4.8), "#1a0b05")
        q.fill(ell(x - 2, 342.6, 2.1), "#ffffff")
    owl.fill(poly((254, 353), (262, 353), (258, 362), r=1.5), "#f07f1c")

    for i, (name, *q) in enumerate((("leaves top", 258, 106, 104, 80, -18, 12, burst_ + 8, 10), ("leaves l", 172, 150, 94, 78, 22, 21, burst_ + 5, 2), ("leaves r", 344, 146, 96, 80, 14, 25, burst_ + 11, 16), ("leaves m", 256, 182, 96, 74, 72, 31, burst_ + 15, 9))):
        heap(name, *q, dl=0.012 * i - 0.018)

    nut, hat = enamel("#e8a03e"), enamel("#8a5228")

    def acorn(g, x, y):
        b = Path([(x - 15, y - 2) * 3, (x, y + 30, x - 16, y + 22, x + 16, y + 22), (x + 15, y - 2) * 3])
        c = Path([(x - 19, y) * 3, (x, y - 17, x - 18, y - 16, x + 18, y - 16), (x + 19, y) * 3])
        g.stroke([b, c], hat.dark, 13)
        g.stroke(poly((x, y - 17), (x + 3, y - 27), closed=False), hat.dark, 7)
        g.fill(b, lin((x - 15, y), (x + 15, y + 22), "#ffe08a", *nut.fill))
        g.stroke(poly((x - 6, y + 5), (x - 4, y + 15), closed=False), "#fffbe6", 4.5, o=95)
        g.fill(c, lin((x - 19, y - 16), (x + 19, y), *hat.fill))
    for i, (x, y, z) in enumerate(((128, 250, 10), (206, 238, 78), (306, 236, 84), (388, 250, 6))):
        # They ripen one after another and swing on their stalks, a little after the boughs.
        b = ripe + 5 * i
        size = come(t, (0, 0), (b, 0, "out"), (b + 9, 122), (b + 18, 92), (b + 27, 100), (END, 100))
        swings = add(come(t, (0, 0), (b, -16, "out"), (b + 11, 13), (b + 22, -8), (b + 34, 4), (b + 46, 0), (END, 0)), t.live(sway(5, 1, -0.15 - 0.04 * i)))
        at = deep(s, z).at
        fr = [b, *range(b + 1, b + 48, 3), *range(b + 50, END, 8), END] if t.enters else slow
        l = t.layer("acorn", tree, pivot=(x, y - 26), ip=b if t.enters else 0, d=B(lambda f, at=at, x=x, y=y: tuple(p - q for p, q in zip(at(f, x, y), (x, y))), fr),
                    s=B(lambda f, size=size: (size(f),) * 2, fr), r=B(swings, fr))
        acorn(l, x, y)

    if t.enters:
        # The blossom goes: a few petals drift down on both sides of the trunk.
        for i, (x, y, to) in enumerate(((120, 190, (92, 440)), (188, 220, (160, 452)), (330, 214, (356, 448)), (396, 180, (428, 436)), (300, 250, (322, 462)), (96, 236, (60, 420)))):
            t0, life = green + 4 + 4 * i, 48
            l = t.layer("petal", pivot=(0, 0), ip=t0, op=t0 + life, r=B(lambda f, i=i: 60 * i + 150 * math.sin(0.09 * f + i), 6, t0, t0 + life),
                        d=B(lambda f, x=x, y=y, to=to, t0=t0, i=i: (lerp(x, to[0], (f - t0) / 48) + 15 * math.sin(0.13 * (f - t0) + i), lerp(y, to[1], ((f - t0) / 48) ** 1.25)), 4, t0, t0 + life),
                        s=B(lambda f, t0=t0: (100 * smooth((f - t0) / 6) * (1 - smooth((f - t0 - 38) / 10)),) * 2, 4, t0, t0 + life))
            q = leaf(0, 12, 0, 25, 16)
            l.stroke(q, "#d8649a", 6)
            l.fill(q, ("#ffd3e4", "#ffffff")[i % 2])
        spark(t, 154, 112, 128, 38, parent=tree, dur=40)
    else:
        spark(t, 150, 112, 20, 36, parent=tree, dur=44)
        spark(t, 340, 100, 92, 36, parent=tree, dur=44)


# ---- the lifebuoy --------------------------------------------------------------------------------------

BUOY_RED = ("#b51330", "#ee2c3a")
BUOY_WHITE = ("#b4c2de", "#f3f6fc")


class Torus:
    """A ring as thick as `r` round a circle of radius R, seen any way. It is tilted by tilt(f) degrees about the
    line at axis(f) in the picture (0 level, 90 upright: then it is a yaw), and wheel(f) is how far it has rolled
    round its own middle. Angles on it: 0 right, 90 down. Up to 68 degrees its far side never hides behind the near one."""

    def __init__(self, c, R, r, tilt, axis=None, wheel=None, step=9):
        self.c, self.R, self.r, self.tilt, self.step = c, R, r, tilt, step
        self.axis, self.wheel = axis or (lambda f: 90.0), wheel or (lambda f: 0.0)

    def frame(self, f):
        """Two directions in the ring and the one it looks in, as (x, y, to the eye)."""
        a, q = self.axis(f), self.tilt(f)
        return (cos(a), sin(a), 0.0), (-sin(a) * cos(q), cos(a) * cos(q), -sin(q)), (-sin(a) * sin(q), cos(a) * sin(q), cos(q))

    def flat(self, g):
        """A group for what is drawn flat in the plane of the ring."""
        k = lambda f: (100, 100 * cos(self.tilt(f)))
        outer = g.group(pivot=self.c, r=B(self.axis, self.step), s=B(k, self.step))
        return outer.group(pivot=self.c, r=B(lambda f: self.wheel(f) - self.axis(f), self.step))

    def along(self, a0=0, a1=360, dx=0.0, dy=0.0, rolls=True):
        """Its middle line, or a part of it. `rolls`: it goes round with the ring; light does not."""
        n = max(1, round(abs(a1 - a0) / 60))
        whole = a1 - a0 == 360

        def now(f):
            u, v, _ = self.frame(f)
            off = (self.wheel(f) if rolls and not whole else 0) - self.axis(f)
            p = arc(0, 0, self.R, self.R, a0 + off, a1 + off, n).map(lambda x, y: (self.c[0] + dx + x * u[0] + y * v[0], self.c[1] + dy + x * u[1] + y * v[1]))
            return join(p) if whole else p
        return Morph(now, self.step)

    def patch(self, a0, a1, half=90):
        """The skin of the tube between two angles, as far as it is seen; `half`: how far down its sides it goes."""
        def now(f):
            u, v, n = self.frame(f)
            off = self.wheel(f) - self.axis(f)

            def spot_(a, b):
                """The point of the tube at the angle a of the ring, b degrees from the line nearest to the eye."""
                d = [cos(a + off) * p + sin(a + off) * q for p, q in zip(u, v)]
                b += math.degrees(math.atan2(n[2], d[2]))
                m = [cos(b) * p + sin(b) * q for p, q in zip(d, n)]
                return self.c[0] + self.R * d[0] + self.r * m[0], self.c[1] + self.R * d[1] + self.r * m[1]

            def line(way, k):
                """A smooth line through way(0..1), cut into k."""
                out, h = [], 1e-3
                for i in range(k + 1):
                    q = i / k
                    x, y = way(q)
                    (x0, y0), (x1, y1) = way(q - h), way(q + h)
                    tx, ty = (x1 - x0) / (2 * h) / (3 * k), (y1 - y0) / (2 * h) / (3 * k)
                    out.append((x, y, x - tx if i else x, y - ty if i else y, x + tx if i < k else x, y + ty if i < k else y))
                return Path(out, False)
            return join(line(lambda q: spot_(lerp(a0, a1, q), -half), 1), line(lambda q: spot_(a1, lerp(-half, half, q)), 2),
                        line(lambda q: spot_(lerp(a1, a0, q), half), 1), line(lambda q: spot_(a0, lerp(half, -half, q)), 2))
        return Morph(now, self.step)


def buoy(t, name, parent, c, R, r, pitch=None, dark="#7a0f1c"):
    """A ring of four red and four white parts, a true solid: `pitch(f)` turns it about its level axis, 0 looks
    at us, 90 is seen from its edge. It is drawn as a thick line along its own middle, so its outline is right
    at every angle, and the half that is nearer covers the other. Returns the layers."""
    pitch = pitch or (lambda f: 0.0)
    wide = R > 90

    def flat(f):
        k = math.cos(math.radians(pitch(f)))
        return k if abs(k) > 0.05 else math.copysign(0.05, k)

    span = [0, END]

    def along(a0, a1, dx=0.0, dy=0.0, up=False):
        n = max(1, round((a1 - a0) / 60))
        return Sparse(lambda f: arc(c[0] + dx, c[1] + dy, R, R * (abs(flat(f)) if up else flat(f)), a0, a1, n), 1.6, *span, 40)

    def whole(dx=0.0, dy=0.0):
        return Sparse(lambda f: ell(c[0] + dx, c[1] + dy, R, R * abs(flat(f))), 1.6, *span, 40)

    def ropes(l):
        # The rope is thin: here it is enough to flatten the drawing.
        g = l.group(pivot=c, s=Few(lambda f: (100, 100 * flat(f)), 1.2, *span))
        lines, twist = [], []
        for i in range(4):
            for out, n, wob in ((lines, 6, 0), (twist, 16, 3.2)):
                pts = []
                for j in range(n + 1):
                    k = j / n
                    a, q = math.radians(90 * i + lerp(4, 86, k)), R + r + (22 if wide else 12) * math.sin(math.pi * k) ** 0.6 - 6 + (wob if j % 2 else -wob)
                    pts.append((c[0] + q * math.cos(a), c[1] + q * math.sin(a)))
                out.append(spline(*pts, closed=False))
        w = r * 0.5
        g.stroke(lines, "#7a4a20", w)
        g.stroke(lines, lin((c[0] - R, c[1] - R), (c[0] + R, c[1] + R), "#fff1cf", "#f0cf92", "#c4935a"), w - 11 if wide else w - 7)
        if wide:
            g.stroke(twist, "#a87440", 3)

    def part_of(l, a0, parts):
        """Some of the ring's parts, as (from, to, paint); their outline first."""
        if a0 is not None:
            l.stroke(along(a0, a0 + 136), dark, 2 * r + 15, cap=1)
        for x0, x1, (low, mid) in parts:
            p = along(x0 - 0.6, x1 + 0.6)
            l.stroke(p, low, 2 * r, cap=1)
            l.stroke(p, mid, 1.66 * r, cap=1)
        for x0, x1, p in parts:
            if p is BUOY_WHITE:
                # A blue band is buckled round each white part, where the rope is made fast.
                m = (x0 + x1) / 2
                l.stroke(along(m - 8.5, m + 8.5), "#0e3f91", 2 * r + 4, cap=1)
                l.stroke(along(m - 5.5, m + 5.5), "#3c97f7", 2 * r + 4, cap=1)
        if a0 is not None:
            l.stroke([along(a - 1.0, a + 1.0) for x0, x1, _ in parts for a in (x0, x1)], dark, 2 * r, cap=1, o=80)

    lower = (22, [(22, 68, BUOY_RED), (68, 112, BUOY_WHITE), (112, 158, BUOY_RED)])
    upper = (202, [(202, 248, BUOY_RED), (248, 292, BUOY_WHITE), (292, 338, BUOY_RED)])
    ends = (None, [(-22, 22, BUOY_WHITE), (158, 202, BUOY_WHITE)])
    # Whichever half is nearer is drawn last. The order matters only while it is well turned.
    near = []
    for f in range(END):
        s = math.sin(math.radians(pitch(f)))
        near.append(s > 0 if abs(s) > 0.6 or not near else near[-1])
    cuts = [0, *[f for f in range(1, END) if near[f] != near[f - 1]], END]
    layers = []
    for a, b in zip(cuts, cuts[1:]):
        l = t.layer(name, parent, pivot=c, ip=a, op=b)
        span[:] = a, b
        ropes(l)
        l.stroke(whole(), dark, 2 * r + 15)
        for p in ((upper, ends, lower) if near[a] else (lower, ends, upper)):
            part_of(l, *p)
        box = (c[0] - R - r, c[1] - R - r, c[0] + R + r, c[1] + R + r)

        def lit_(w, dx, dy, paint, o=100):
            l.stroke(whole(dx * r, dy * r), paint, w * r, o=o)
        lit_(2.0, 0, 0, lin(*diag(box), (0, "#ffffff", 0.24), (0.42, "#ffffff", 0), (0.55, "#2a1048", 0), (1, "#2a1048", 0.45)))
        lit_(1.10, -0.16, -0.24, "#fff0ee", 14)
        lit_(0.62, -0.24, -0.36, "#ffffff", 15)
        l.stroke([along(192, 284, -0.30 * r, -0.44 * r, up=True), along(299, 311, -0.30 * r, -0.44 * r, up=True)], "#ffffff", 0.24 * r, o=94)
        l.stroke(along(28, 100, 0.40 * r, 0.54 * r, up=True), "#ffd0c8", 0.10 * r, o=45)
        layers.append(l)
    return layers


@trophy("rescuer", fit=(1.0, (256, 480)), acts=True)
def lifebuoy(t):
    """Man overboard: the ring is thrown from far away, wobbling and rolling, plunges into the sea on its edge and
    comes up streaming; then it rides on the swell."""
    hit = 38
    c, R, r = (256, 234), 124, 43
    # Thrown like a quoit: it leans over, the lean goes round once, and it rolls about its own middle.
    tilt = add(come(t, (0, 60), (10, 60), (hit - 6, 40), (hit + 6, -24), (hit + 20, 17), (hit + 34, -8), (hit + 46, 3), (hit + 58, 0), (END, 0)), t.live(sway(22, 1, -0.02), (84, 172)))
    axis = come(t, (0, -150), (8, -150, "lin"), (hit - 6, 40, "out"), (hit + 10, 90), (END, 90))
    wheel = come(t, (0, -250), (8, -250, "lin"), (hit, -42, "out"), (hit + 16, 10), (hit + 30, -5), (hit + 44, 2), (hit + 58, 0), (END, 0))
    x = come(t, (0, -150), (6, -150, "lin"), (hit - 6, -14, "out"), (hit + 8, 6), (hit + 24, 0), (END, 0))
    y = add(come(t, (0, -40, "out"), (18, -98, "in"), (hit, -8, "lin"), (hit + 8, 50, "out"), (hit + 13, 56), (hit + 30, -26), (hit + 46, 15), (hit + 61, -7), (hit + 76, 3), (hit + 90, 0), (END, 0)),
            t.live(sway(-7, 1, 0.08), (84, 172)))
    # It comes nearer at an even pace, so it grows faster and faster.
    size = (lambda f: smooth((f - 6) / 5) / (1 + 8 * (1 - clamp((f - 6) / (hit - 7))) ** 1.6)) if t.enters else (lambda f: 1.0)
    roll = add(come(t, (0, 0), (hit, 0), (hit + 12, 8), (hit + 30, -7), (hit + 48, 4), (hit + 64, -2), (hit + 80, 0), (END, 0)), t.live(sway(3.2, 1, 0.3), (84, 172)))
    fine = Glide([6, 12, 17, 21, 25, *range(28, hit + 34, 3), *range(hit + 37, 100, 7), *range(105, END, 11)], None, hit + 24) if t.enters else 9
    step = [6, *range(8, hit + 50, 2), *range(hit + 52, 130, 4), *range(134, END, 9), END] if t.enters else 9
    well = come(t, (0, 0.0, "out"), (16, 1.04), (24, 0.985), (32, 1), (END, 1))
    ring_ = t.null("ring", pivot=c, d=B(lambda f: (x(f), y(f)), step), r=B(roll, step), s=B(lambda f: (100 * size(f),) * 2, step))
    torus = Torus(c, R, r, tilt, axis, wheel, fine)

    def surface(f, u, base, amp, n, ph, way):
        """The height of the water at u: a running swell, and what the ring does to it."""
        k = (u - 42) / 428
        far = abs(u - 256)
        v = amp * math.sin(TAU * (n * k - way * f / END) + ph) * math.sin(math.pi * clamp(k)) ** 0.4
        if t.enters and f >= hit:
            q = f - hit
            v += 34 * smooth(q / 4) * math.exp(-0.075 * q) * math.exp(-(far / 100) ** 2)          # pressed down under the ring
            v -= 26 * smooth((q - 2) / 7) * math.exp(-0.03 * q) * (1 - smooth((q - 64) / 30)) * math.exp(-((far - 30 - 3.6 * q) / 46) ** 2)     # and a ring of waves
        return base + v

    def water(name, base, amp, n, ph, way, colours, dark, deep_, x0, x1):
        l = t.layer(name, pivot=(256, 480), s=B(lambda f: (100 * (0.25 + 0.75 * well(f)) if well(f) > 0.01 else 0, 100 * well(f)), [*range(0, 34, 3), END]) if t.enters else (100, 100))
        beats = [0, 20, hit - 1, *range(hit + 1, hit + 37, 4), *range(hit + 42, 130, 8), *range(136, END, 10), END] if t.enters else 9

        def crest(f, dx=0.0, dy=0.0, a=0, b=10):
            return spline(*[(q, surface(f, q, base, amp, n, ph, way) + dy) for q in (lerp(x0 + dx, x1 - dx, i / 10) for i in range(a, b + 1))], closed=False)

        def whole(f):
            mid = (x0 + x1) / 2
            return Path([*crest(f).pts, (x1, base + 8, x1, base + 8, x1 - 6, base + deep_), (mid, base + deep_ + 24, mid + 110, base + deep_ + 24, mid - 110, base + deep_ + 24),
                         (x0, base + 8, x0 + 6, base + deep_, x0, base + 8)])
        m = Morph(whole, beats)
        l.stroke(m, dark, 16)
        l.fill(m, lin((256, base - 20), (256, base + deep_ + 20), *colours))
        return l, m, lambda *a: Morph(lambda f: crest(f, *a), beats)
    back, _, crest = water("water back", 372, 11, 2, 0.6, 1, ("#58c0f5", "#1f7fd0", "#155ba8"), "#0c3f86", 56, 48, 464)
    back.stroke(crest(14, 10), "#c8f1ff", 6, o=80)

    def bead(g, i):
        k = 0.55 + 0.2 * (i % 3)
        p = Path([(0, -13, 0, -13, 0, -13), (8, 4, 8, -3, 8, 10), (0, 12, 5, 12, -5, 12), (-8, 4, -8, 10, -8, -3)]).scale(k, c=(0, 0))
        g.stroke(p, "#1560b4", 8)
        g.fill(p, lin((-8, -12), (8, 12), "#ffffff", "#9be0ff", "#2f9be8"))
    if t.enters:
        # What the plunge throws up: a crown of water, the far half behind the ring and the near one before it.
        def crown(name, x0, x1, base, n, high, seed, out):
            rnd = random.Random(seed)
            ks = [rnd.uniform(0.7, 1.0) for _ in range(n)]
            up = keyed((hit - 1, 0, "out"), (hit + 13, 1), (hit + 33, -0.3), (END, -0.3))

            def at(f):
                e, wide = up(f), 1 + 0.24 * smooth((f - hit) / 28)
                room = (x1 - x0) / n * wide
                pts = [(x0, base + 26, x0, base + 26, x0 - 10 * e, base)]
                for i in range(n):
                    k = (i + 0.5) / n
                    px, off = 256 + (lerp(x0, x1, k) - 256) * wide, (k - 0.5) * out * e
                    h, low = high * ks[i] * (0.55 + 0.45 * abs(2 * k - 1)) * e, high * 0.22 * e
                    tip = (px + off, base - h)
                    pts.append((*tip, tip[0] - 15 - off * 0.1, tip[1] + 4, tip[0] + 15 - off * 0.1, tip[1] + 4))
                    if i < n - 1:
                        v = (px + room / 2 + off * 0.4, base - low)
                        pts.append((*v, v[0] - room * 0.40, v[1] + 2, v[0] + room * 0.40, v[1] + 2))
                return Path([*pts, (x1, base + 26, x1 + 10 * e, base, x1, base + 26)])
            l = t.layer(name, ip=hit - 1, op=hit + 33)
            m = Morph(at, 2, hit - 1, hit + 33)
            l.stroke(m, "#1560b4", 14)
            l.fill(m, lin((256, base - high), (256, base + 14), "#ffffff", "#c4f0ff", "#58b9f5"))
        crown("crown back", 104, 408, 384, 5, 104, 3, 150)
        for q in (-1, 1):
            burst(t, None, (256 + q * 128, 372), 5, hit, bead, power=205, up=0.62, spread_=40, dur=42, fall=1.0, seed=11 + q, stagger=0.7, turn=0, lead=-90 + q * 9)

    # The ring. Its skin is painted on the tube, so the bands bow round it as it turns; the light stands still.
    dark = "#7a0f1c"
    b = t.layer("buoy", ring_, ip=6 if t.enters else 0)
    rope = torus.flat(b)
    lines, twist = [], []
    for i in range(4):
        for out, n, wob in ((lines, 6, 0), (twist, 16, 3.2)):
            pts = []
            for j in range(n + 1):
                k = j / n
                a, q = 90 * i + lerp(4, 86, k), R + r + 22 * math.sin(math.pi * k) ** 0.6 - 6 + (wob if j % 2 else -wob)
                pts.append((c[0] + q * cos(a), c[1] + q * sin(a)))
            out.append(spline(*pts, closed=False))
    rope.stroke(lines, "#7a4a20", r * 0.5)
    rope.stroke(lines, lin((c[0] - R, c[1] - R), (c[0] + R, c[1] + R), "#fff1cf", "#f0cf92", "#c4935a"), r * 0.5 - 11)
    rope.stroke(twist, "#a87440", 3)
    whole_ = torus.along()
    b.stroke(whole_, dark, 2 * r + 15)
    b.stroke(whole_, BUOY_RED[0], 2 * r)
    b.stroke(whole_, BUOY_RED[1], 1.62 * r)
    for a in (-90, 0, 90, 180):
        b.paint(torus.patch(a - 22, a + 22), (dark, 85, 5), BUOY_WHITE[0])
        b.fill(torus.patch(a - 21, a + 21, 56), BUOY_WHITE[1])
        # A blue strap is buckled round each white part, where the rope is made fast.
        b.paint(torus.patch(a - 7.5, a + 7.5), ("#0e3f91", 100, 6), "#2f7fe0")
        b.fill(torus.patch(a - 7, a + 7, 56), "#4aa6ff")
    box_ = (c[0] - R - r, c[1] - R - r, c[0] + R + r, c[1] + R + r)
    b.stroke(whole_, lin(*diag(box_), (0, "#ffffff", 0.24), (0.42, "#ffffff", 0), (0.55, "#2a1048", 0), (1, "#2a1048", 0.45)), 2.0 * r)
    b.stroke(torus.along(0, 360, -0.16 * r, -0.24 * r), "#fff0ee", 1.1 * r, o=14)
    b.stroke(torus.along(0, 360, -0.24 * r, -0.36 * r), "#ffffff", 0.62 * r, o=15)
    b.stroke([torus.along(192, 284, -0.30 * r, -0.44 * r, False), torus.along(299, 311, -0.30 * r, -0.44 * r, False)], "#ffffff", 0.24 * r, o=94)
    b.stroke(torus.along(28, 100, 0.40 * r, 0.54 * r, False), "#ffd0c8", 0.10 * r, o=45)
    if t.enters:
        crown("crown", 118, 394, 414, 4, 74, 8, 130)

    front, sea_, crest = water("water", 398, 12, 2, 0.0, 1, ("#8fe4ff", "#37a7f0", "#1c70d2", "#1450a4"), "#0f4796", 66, 38, 474)
    # What is under the water shows through it.
    under = t.layer("under", ip=hit if t.enters else 0).clip(sea_.map(lambda u, v: (u, v + 9 if v < 440 else v - 5)))
    under = under.group(pivot=c, d=B(lambda f: (x(f), y(f)), step), r=B(roll, step))
    under.stroke(whole_, "#0b3f96", 2 * r - 4, o=30)
    foam = t.layer("foam", pivot=(256, 480), s=front.tr["s"])
    foam.stroke(crest(13, 11), "#ffffff", 9)
    foam.stroke(crest(30, 28, 2, 6), "#d9f6ff", 5, o=60)
    for i, (u, v, w) in enumerate(((150, 446, 34), (318, 452, 46), (226, 470, 30), (404, 440, 22))):
        g = foam.group(pivot=(u, v), d=B(lambda f, i=i: (10 * math.sin(TAU * (f / END + i * 0.23)), 2.5 * math.sin(TAU * (f / END + i * 0.3))), 9))
        g.stroke(spline((u - w / 2, v + 3), (u, v - 4), (u + w / 2, v + 3), closed=False), "#a8ecff", 5, o=62)

    if t.enters:
        # It comes up streaming.
        for i, (u, t0) in enumerate(((168, hit + 26), (346, hit + 29), (214, hit + 34), (300, hit + 38))):
            mote(t, [(u, 330 + 14 * (i % 2)), (u + 1, 352), (u, 392)], t0, t0 + 20, shape=lambda g, i=i: bead(g, i))
        spark(t, 152, 140, 122, 42, parent=ring_, dur=44)
    else:
        spark(t, 152, 140, 26, 40, parent=ring_, dur=44)
        spark(t, 372, 196, 112, 34, parent=ring_, dur=44)


# ---- the last seed ---------------------------------------------------------------------------------------

@trophy("last_seed", fit=(1.02, (256, 496)), acts=True)
def cloche(t):
    """The last seed there is: it floats down all alight, a glass is put over it, and under the glass it comes up, opens
    in a flood of light and folds its petals round itself again."""
    lies, land, up, open_, close = 25, 41, 46, 62, 88
    yaw = add(come(t, (0, -190, "go"), (38, 8), (58, 0), (END, 0)), t.live(sway(16)))
    s = Turned(yaw, step=grid(t, yaw, 40))
    far = sin(PITCH)
    size = come(t, (0, 0.0, "out"), (13, 1.05), (21, 0.985), (29, 1), (END, 1))
    press = come(t, (0, 0), (9, -0.05), (15, 0.05), (23, -0.015), (land, 0, "out"), (land + 4, 0.05), (land + 11, -0.02), (land + 19, 0), (END, 0))
    shadow_of(t, 488, 172, height=lambda f: -150 * (1 - size(f)))
    root = pose(t, "root", None, (256, 494), k=size, squash=press)

    violet = enamel("#6f3f8c")
    base = t.layer("base", root)
    plinth(base, 256, 430, 344, 28, violet, k=far, r=10)
    for i in range(12):
        h = s.spot(base, 177, 478, 30 * i)
        h.paint(poly((256, 468), (268, 478), (256, 488), (244, 478), r=2), (violet.dark, 80, 7), lin((244, 468), (268, 488), *GOLD.fill[1:5]), ("#fff3b8", 70, 2.5))
        h = s.spot(base, 177, 478, 30 * i + 15)
        h.fill(ell(256, 478, 3.6), "#d9a5f2")
    plinth(base, 256, 414, 306, 16, GOLD, k=far, r=4)
    base.fill(ell(256, 414, 132, 25), lin((124, 394), (388, 434), "#7a3f0a", "#b8701a", "#8a4a0e"))

    # The glass comes down over it, near to far: it grows as it comes, knocks on its foot and rocks once.
    ks = come(t, (0, 0.0), (22, 0.0, "lin"), (25, 0.24, "in"), (land, 1), (END, 1))
    drop = come(t, (0, -250), (22, -250, "lin"), (25, -246, "in"), (land, 0, "out"), (land + 5, -9, "in"), (land + 11, 0, "out"), (land + 15, -2.5, "in"), (land + 19, 0), (END, 0))
    rock = come(t, (0, -16), (24, -16), (land, 2.4, "out"), (land + 5, 3.2), (land + 11, -1.4), (land + 17, 0.9), (land + 24, 0), (END, 0))
    glass = pose(t, "glass", root, (256, 424), d=lambda f: (0, drop(f)), r=rock, k=ks)
    there = 22 if t.enters else 0
    dome = join(Path([(116, 410, 116, 410, 116, 300)], False), Path([(116, 196, 116, 250, 116, 104), (256, 70, 184, 70, 328, 70), (396, 196, 396, 104, 396, 250), (396, 410, 396, 300, 396, 410)], False),
                arc(256, 410, 140, 27, 0, 180, 6))
    back = t.layer("glass back", glass, ip=there)
    back.fill(dome, lin((116, 80), (396, 430), (0, "#d6fbff", 0.26), (0.45, "#4fa9cf", 0.08), (1, "#bff3ff", 0.22)))
    back.stroke(arc(256, 414, 143, 28, 180, 360, 6), GOLD.dark, 14)
    back.stroke(arc(256, 414, 143, 28, 180, 360, 6), lin((112, 0), (400, 0), *[mix(c, GOLD.lo, 0.4) for c in GOLD.fill[:6]]), 6)

    # ---- how the plant stands ----
    frames = [0, up, up + 2, *range(up + 4, 72, 4), 77, 82, *range(87, 107, 4), 111, 118, 126, 136, 150, 164, END] if t.enters else 9
    grown = come(t, (0, 0.0), (up, 0.0, "out"), (up + 16, 1.02), (up + 26, 0.97), (open_ + 14, 1.12), (close + 2, 1.10), (close + 14, 0.97), (close + 26, 1.01), (close + 36, 1), (END, 1))
    lean_ = add(come(t, (0, 0), (up, 0), (up + 9, 9), (up + 20, -7), (open_ + 14, 3), (close, 2), (close + 13, -5), (close + 25, 2.5), (close + 38, 0), (END, 0)), t.live(sway(7, 1, -0.05)))
    bloom = come(t, (0, 0.24), (open_ - 4, 0.24, "in"), (open_ + 6, 1.10, "out"), (open_ + 14, 0.95), (open_ + 21, 1), (close - 3, 1.03), (close + 11, -0.07), (close + 20, 0.03), (close + 29, 0), (END, 0))
    petals = come(t, (0, 0.0), (open_ - 5, 0.0, "out"), (open_ + 6, 1.04), (open_ + 15, 1), (END, 1))
    nod = come(t, (0, 0), (up + 4, 0), (open_ + 8, 64), (close - 3, 61), (close + 13, -5), (close + 25, 2), (close + 35, 0), (END, 0))
    roll = lambda f: 0.75 * lean_(f) + t.live(sway(2, 1, -0.17))(f)
    blaze = add(come(t, (0, 0.6), (lies, 0.6), (up, 1.0), (open_ - 2, 0.8, "out"), (open_ + 7, 1.6), (open_ + 18, 1.35), (close, 1.2), (close + 18, 0.6), (END, 0.6)), t.live(sway(0.1, 1, 0.3)))

    def head(f):
        """Where the petals grow from."""
        k = grown(f)
        b = 12 * k * sin(yaw(f)) if f > up or not t.enters else 0
        return 256 + lean_(f) * k + b, 382 - 104 * k - 6 * (1 - k)

    def stalk(f, dx=0.0):
        x, y = head(f)
        k = max(grown(f), 0.02)
        return spline((256 + dx, 390), (256 + dx + 9 * k + (x - 256) * 0.12, lerp(390, y, 0.36)), (256 + dx - 5 * k + (x - 256) * 0.6, lerp(390, y, 0.72)), (x + dx, y + 6), closed=False)

    # ---- the soil, and the light behind the flower ----
    m = t.layer("mound", root)
    soil = enamel("#7a4a2c")
    p = spline((160, 420, 0), (190, 394), (256, 374), (322, 394), (352, 420, 0), (256, 440))
    m.stroke(p, soil.dark, 14)
    body(m, p, soil, ang=80, w=5, edge=5)
    for i in range(11):
        # Clods lie on the round of the mound and go round with it.
        r, az, k = (34, 58, 78, 48)[i % 4], 360 * i / 11 + 9 * (i % 3), (6.5, 5, 7)[i % 3]

        def on(f, r=r, az=az):
            a = az + yaw(f)
            return 256 + r * sin(a), 419 - 40 * (1 - (r / 96) ** 2) + r * far * 1.15 * cos(a)
        shows = B(lambda f, az=az: 100 if cos(az + yaw(f)) > 0.0 else 0, 1)
        if any(shows.fn(f) for f in range(0, END + 1, 3)):
            h = m.group(d=B(lambda f, on=on: tuple(round(v, 1) for v in on(f)), s.step), o=shows)
            h.fill(ell(0, 0, k, k * 0.58), "#b98658", o=85)
    if t.enters:
        # A little hole of light where it goes in.
        glow(m, (256, 384), 70, "#ffe066", 0.9, opacity=K((lies - 6, 0), (lies + 2, 70), (up, 100, "out"), (up + 12, 0)))
    lamp = t.layer("light", root, pivot=(0, 0), ip=up if t.enters else 0, d=B(lambda f: (head(f)[0], head(f)[1] - 46 * smooth(grown(f)) - 18), frames), s=B(lambda f: (100 * (0.55 + 0.42 * blaze(f)),) * 2, frames),
                   o=B(lambda f: min(100, 72 * blaze(f)), frames))
    glow(lamp, (0, 0), 166, "#ffe066", 0.95)

    plant = t.layer("plant", root, ip=up if t.enters else 0)
    thick = B(lambda f: 14 * clamp(0.45 + 0.55 * grown(f), 0.4, 1.05), frames)
    stem = Morph(stalk, frames)
    plant.stroke(stem, LEAF.dark, thick.map(lambda v: v + 13))
    plant.stroke(stem, "#46b944", thick)
    plant.stroke(Morph(lambda f: stalk(f, -3), frames), LEAF.hi, 4, o=75)
    shut = come(t, (0, 1), (up + 8, 1, "in"), (up + 18, 0.1, "out"), (up + 25, -0.17), (up + 36, 0.08), (up + 47, 0), (END, 0))
    leafy = come(t, (0, 0.05), (up + 3, 0.05, "io"), (up + 23, 1.03), (up + 34, 1), (END, 1))
    for side, k, l, w, a, late_, lean, ph in ((1, 0.30, 104, 64, 60, 4, 0.22, -0.05), (-1, 0.46, 112, 68, -58, 0, 0.28, -0.12)):
        def foot(f, k=k):
            x, y = head(f)
            return 256 + (x - 256) * k + 3, lerp(390, y, k)
        skin = in_air(yaw, foot, side, l, a, lean, [0, up, up + 3, *range(up + 7, 72, 5), 79, 88, 97, 106, 116, 128, 144, 162, END] if t.enters else 9, leafy, lambda f, late_=late_: shut(max(0.0, f - late_)), t.live(sway(2.4, 1, ph)), t.live(sway(5, 1, ph - 0.14)), far)
        blade(plant, skin, l, w, LEAF, curl=side * 0.12, light=60 - a)

    # ---- the flower ----
    def put(f, x, y, z):
        """A point of the flower (x right, y up from its root, z to the eye) as it nods, leans and turns."""
        n, q, w = nod(f), roll(f), yaw(f)
        y, z = y * cos(n) - z * sin(n), z * cos(n) + y * sin(n)
        x, y = x * cos(q) + y * sin(q), y * cos(q) - x * sin(q)
        x, z = x * cos(w) + z * sin(w), z * cos(w) - x * sin(w)
        x0, y0 = head(f)
        return x0 + x, y0 - y + z * far

    def spine(f, row, late_):
        """The middle line of a petal of that row: (distance from the axis, height, its slope) for ten steps."""
        l, _, (a0, a1), (b0, b1) = row
        q, l = bloom(max(0.0, f - late_)), l * petals(max(0.0, f - late_))
        out, r, h = [], 0.0, 0.0
        for i in range(11):
            v = i / 10
            a = lerp(lerp(a0, a1, v), lerp(b0, b1, v), q)
            out.append((r, h, a))
            r, h = r + l / 10 * sin(a), h + l / 10 * cos(a)
        return out
    wide = {0: 0.30, 2: 0.74, 5: 1.0, 8: 0.66, 10: 0.0}

    def leafed(row, az, late_):
        """The outline of a petal, its middle line, and whether the eye sees its inner side."""
        def edge(f, i, u):
            r, h, a = spine(f, row, late_)[i]
            w = row[1] * wide[i] * max(petals(max(0.0, f - late_)), 0.01)
            R = max(w * 0.85, lerp(max(r, 1), 3 * row[1], clamp(bloom(max(0.0, f - late_)))))
            tan_, in_ = u * R * math.sin(w / R), R * (1 - math.cos(w / R))
            r, h = r - in_ * cos(a), h + in_ * sin(a)
            return put(f, r * sin(az) + tan_ * cos(az), h, r * cos(az) - tan_ * sin(az))

        def outline(f):
            return spline((*edge(f, 0, -1), 0), *[edge(f, i, -1) for i in (2, 5, 8)], (*edge(f, 10, 0), 0), *[edge(f, i, 1) for i in (8, 5, 2)], (*edge(f, 0, 1), 0))

        def mid(f, i):
            r, h, _ = spine(f, row, late_)[i]
            return put(f, r * sin(az), h, r * cos(az))

        def inside(f):
            a = spine(f, row, late_)[5][2]
            nr, nh, n = -cos(a), sin(a), nod(f)
            z, y = nr * cos(az), nh
            return (y * cos(n) - z * sin(n)) * far + z * cos(n) + y * sin(n) > 0
        return outline, mid, inside
    outer = (132, 46, (86, -52), (54, 94))
    inner = (142, 45, (70, -46), (42, 80))
    first = open_ - 5 if t.enters else 0

    def petal(g, row, az, late_, within):
        """Drawn in the bunch behind the seed while its inner side is seen, before the seed while its back is."""
        outline, mid, inside = leafed(row, az, late_)

        def shown(f):
            return f >= first and inside(f) == within
        if not any(shown(f) for f in range(END + 1)):
            return
        o = B(lambda f: 100 if shown(f) else 0, 1) if t.enters else 100
        h = g.group(o=o)
        step = [first, *range(first + 3, 71, 3), 73, 79, 86, *range(89, 103, 4), 108, 116, 126, 140, 158, END] if t.enters else 9
        at = lambda fn: B(frozen(fn, shown), step)
        colours = ("#e87408", "#ffb021", "#ffdc62", "#fff4bc") if within else ("#e26a08", "#ff9f1a", "#ffcf45", "#fff0a6") if row is outer else ("#e67408", "#ffa91f", "#ffd955", "#fff5ba")
        h.paint(Morph(frozen(outline, shown), step), ("#a34d08", 100, 14), lin(at(lambda f: mid(f, 0)), at(lambda f: mid(f, 10)), *colours), ("#fff8d0", 60, 4.5))
        if not (within and row is outer and abs(az) == 36):
            h.stroke(Morph(frozen(lambda f: spline(mid(f, 2), mid(f, 5), mid(f, 8), closed=False), shown), step), "#d9820f", 3.5, o=60)
    turn_ = ((outer, (180, 108, -108, 36, -36), 0), (inner, (144, -144, 72, -72, 0), 3))
    bud = t.layer("petals back", root, ip=first)
    for row, azs, late_ in turn_:
        for az in azs:
            petal(bud, row, az, late_, True)

    # The seed. It burns; it lies on the soil at first, and the stem lifts it up.
    fall = come(t, (0, 0.0), (6, 0.0, "in"), (lies, 1), (END, 1))
    hop = come(t, (0, 0), (lies, 0, "out"), (lies + 5, -11, "in"), (lies + 10, 0), (END, 0))
    swim = come(t, (0, 60), (6, 60), (16, -22), (lies, 0), (END, 0))
    lifted = come(t, (0, 0.0), (up, 0.0, "io"), (up + 10, 1), (END, 1))
    born = come(t, (0, 0.0), (4, 0.0, "out"), (12, 1), (END, 1))

    def seat(f):
        x, y = put(f, 0, 8, 0)
        k = lifted(f)
        return lerp(256 + swim(f), x, k), lerp(lerp(122, 384, fall(f)) + hop(f), y, k)
    seed_step = [0, 4, *range(6, up, 3), *frames[1:]] if t.enters else 9
    kernel = t.layer("seed", root, pivot=(0, 0), ip=4 if t.enters else 0, d=B(seat, seed_step),
                     r=B(lambda f: lerp(-1.1 * swim(f) + (36 if t.enters else 0), roll(f) + (0.35 * yaw(f) if f > up or not t.enters else 0), lifted(f)), seed_step),
                     s=B(lambda f: tuple(100 * born(f) * lerp(0.46, 1 - 0.36 * clamp(bloom(f), 0, 1) * petals(f), lifted(f)) * v for v in (1, 1 - 0.42 * sin(max(nod(f), 0)))), seed_step))
    if t.enters:
        glow(kernel, (0, -44), 138, "#ffe066", 0.9, opacity=K((0, 100), (up, 100), (up + 12, 0)))
    husk = Path([(0, -124, -7, -108, 7, -108), (39, -44, 38, -74, 40, -12), (0, 4, 25, 4, -25, 4), (-39, -44, -40, -12, -38, -74)])
    kernel.stroke(husk, "#9a5a08", 14)
    body(kernel, husk, enamel("#ffc531"), w=5, edge=6)
    kernel.fill(husk, rad((-10, -46), 66, (0, "#ffffff", 0.95), (0.5, "#fff6b8", 0.45), (1, "#fff6b8", 0)), o=B(lambda f: min(100, 85 * blaze(f)), 9 if not t.enters else 6))
    # Its seams go round with it.
    for az in (-52, 8, 68):
        line = Morph(lambda f, az=az: spline((0, -106), (37 * sin(az + yaw(f)), -46), (6 * sin(az + yaw(f)), -4), closed=False), s.step)
        kernel.stroke(line, "#b8720e", 4.5, o=60)
    kernel.stroke(spline((-20, -72), (-27, -50), (-23, -28), closed=False), "#ffffff", 7, o=90)

    if t.enters:
        # Open, it shows the threads round its heart.
        threads = t.layer("threads", root, ip=open_, op=close + 9)
        for i in range(10):
            def tip(f, k, i=i):
                r = (62 + 10 * (i % 2)) * k * smooth((f - open_) / 9) * clamp(bloom(f))
                return put(f, r * sin(36 * i + 18), 16 + 46 * k * clamp(bloom(f)), r * cos(36 * i + 18))
            step = [*range(open_, open_ + 13, 3), 79, *range(close - 2, close + 10, 4)]
            threads.stroke(Morph(lambda f, tip=tip: spline(tip(f, 0.3), tip(f, 0.7), tip(f, 1), closed=False), step), "#fffbe0", 3.5)
            g = threads.group(d=B(lambda f, tip=tip: tip(f, 1), step))
            g.fill(ell(0, 0, 7.5), "#e0820c")
            g.fill(ell(0, 0, 5), "#fffbe0")
    front = t.layer("petals", root, ip=first)
    for row, azs, late_ in turn_[::-1]:
        for az in azs:
            petal(front, row, az, late_, False)

    # ---- the glass before it ----
    # Grains of light go up in it.
    if t.enters:
        for i, (x, y, dx, h, t0) in enumerate(((196, 214, -26, 70, 66), (318, 226, 28, 84, 68), (256, 190, 8, 70, 71), (224, 250, -44, 60, 75), (300, 180, 12, 44, 78), (178, 262, -14, 96, 82), (338, 268, 10, 90, 86))):
            mote(t, [(x, y), (x + dx, y - 0.55 * h), (x + 0.6 * dx, y - h)], t0, t0 + 46, 4.5 + 1.4 * (i % 3), ("#fff3a0", "#ffffff", "#ffe27a")[i % 3], parent=root)
    else:
        for x, y, dx, h, t0, r in ((172, 330, 14, 92, 8, 4.5), (344, 318, -12, 104, 64, 5.5), (190, 240, 12, 84, 118, 4)):
            mote(t, [(x, y), (x + dx, y - 0.5 * h), (x, y - h)], t0, t0 + 58, r, "#fff3a0", parent=root)
    g = t.layer("glass", glass, ip=there)
    g.fill(dome, rad((256, 230), 190, (0, "#ffe066", 0.10), (0.5, "#ffe066", 0.22), (1, "#ffe066", 0.16)), o=B(lambda f: 100 * clamp((blaze(f) - 0.7) / 1.1), 6)) if t.enters else None
    g.stroke(dome.inset(13), lin((116, 80), (396, 420), (0, "#e6fdff", 0.30), (0.5, "#7fd4ee", 0.14), (1, "#e6fdff", 0.26)), 20)
    g.stroke(dome, "#27738c", 13, o=88)
    g.stroke(dome, lin((116, 60), (396, 430), "#ffffff", "#a5eaf7", "#62bfdb", "#dcfbff"), 6)
    pane = Path([(136, 328, 136, 338, 135, 262), (136, 196, 134, 236, 138, 158), (190, 112, 158, 126, 190, 112), (212, 122, 212, 122, 182, 142), (166, 206, 167, 168, 164, 244), (163, 322, 164, 290, 162, 336), (148, 344, 156, 344, 138, 344)])
    g.fill(pane, lin((150, 112), (150, 334), (0, "#ffffff", 0.82), (0.5, "#ffffff", 0.42), (1, "#ffffff", 0.06)))
    g.fill(Path([(206, 104, 206, 104, 222, 98), (246, 93, 234, 94, 246, 93), (256, 106, 256, 106, 244, 107), (226, 114, 236, 109, 226, 114)]), "#ffffff", o=80)
    g.stroke(Path([(136, 350, 136, 350, 136, 366), (138, 384, 137, 376, 138, 384)], False), "#ffffff", 9, o=45)
    g.fill(Path([(380, 380, 380, 380, 381, 310), (380, 214, 383, 250, 376, 190), (366, 176, 372, 182, 366, 176), (366, 226, 367, 200, 370, 300), (368, 380, 370, 330, 368, 380)]), lin((372, 180), (372, 384), (0, "#ffffff", 0.05), (0.5, "#ffffff", 0.34), (1, "#ffffff", 0.52)))
    g.fill(poly((250, 420), (330, 84), (362, 104), (296, 424)), lin((310, 90), (270, 424), (0, "#ffffff", 0.14), (0.7, "#ffffff", 0.05), (1, "#ffffff", 0)))
    if t.enters:
        # The knock rings up the glass.
        g.fill(dome, Grad(1, K((land, (256, 440), "out"), (land + 24, (256, 40))), K((land, (256, 330), "out"), (land + 24, (256, -90))), [(0, "#ffffff", 0), (0.4, "#e6fdff", 0.4), (0.6, "#ffffff", 0.6), (0.8, "#e6fdff", 0.15), (1, "#ffffff", 0)]),
               o=K((land - 1, 0, "hold"), (land, 90), (land + 24, 0)))
    neck, knob = rrect(243, 60, 26, 18, 5), ell(256, 50, 20)
    for q in (neck, knob):
        g.stroke(q, GOLD.dark, 15)
    body(g, neck, GOLD, w=4, edge=0.1, hi=0, lo=0)
    body(g, knob, GOLD, w=5, edge=4)
    hoop = join(arc(256, 410, 146, 29, 0, 180, 8), arc(256, 424, 146, 29, 180, 0, 8))
    g.stroke(hoop, GOLD.dark, 12)
    g.fill(hoop, lin((110, 412), (402, 440), *round_bands(GOLD)))
    g.stroke(arc(256, 412, 144, 28, 20, 160, 6), GOLD.hi, 3, o=90)
    for i in range(18):
        h = s.spot(g, 146, 446, 20 * i)
        h.paint(ell(256, 446, 4.2), ("#b5520a", 100, 3), "#fff3b8")
    if t.enters:
        spark(t, 122, 430, land, 42, dur=34, parent=root)
        spark(t, 390, 428, land + 3, 38, dur=34, parent=root)
        spark(t, 152, 150, 122, 38, dur=44, parent=root)
    else:
        spark(t, 152, 150, 20, 38, dur=44, parent=root)
        spark(t, 264, 44, 108, 32, dur=44, parent=root)
