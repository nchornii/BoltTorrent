"""Things that turn as one solid. A calm trophy hardly moves; what makes it alive is that all of it turns a
little together: the sign slides round the bowl and narrows, one handle comes to the front while the other
goes behind, the faces of the base change their light. Nothing here is a flat picture squeezed sideways.

`Turned` is a solid of revolution about the upright axis (a cup, a balloon, a lamp) and everything that
sits on it. `box`, `prism` and `faces` are flat-sided solids. All of them take `yaw(f)` in degrees (the front
goes to the right as it grows) and `pitch(f)`, how far from above it is seen.

Points are drawn where they are seen at the front of the thing, as on paper: a sign at (256, 200) stands
at (256, 200) when the yaw is 0.
"""
from acting import *  # noqa: F403

PITCH = 11.5        # sin = 0.2: the ellipses of the cups


def grid(t, yaw, busy=60):
    """The frames of a thing that turns by `yaw`: close together while it comes, few in the calm."""
    if not t.enters:
        return swing()
    return Glide([*range(0, busy, 5), busy, 68, 78, 92, 110, 128, 146, 163], yaw, busy)


def late(g, t0, t1=0, every=6):
    """The same frames for something that is not there before t0, and that moves by itself up to t1."""
    return Glide([t0, *range(t0, t1, every), *[f for f in g if f >= max(t0, t1)]], g.drive, t1) if g.fast else g


def frozen(fn, shown):
    """fn(f), but while it is not shown (`shown(f)`) the picture of the nearest moment when it is: a path that
    nobody sees must not be written anew at every key."""
    seen = [f for f in range(END + 1) if shown(f)] or [0]

    def at(f):
        return fn(f if shown(f) else min(seen, key=lambda s: abs(s - f)))
    return at


def sin(a):
    return math.sin(math.radians(a))


def cos(a):
    return math.cos(math.radians(a))


def thirds(path):
    """Straight sides get handles at their thirds, long ones a vertex in the middle, so that they can bend.
    Short ones stay straight: nobody sees them bend, and it would double what the letters weigh."""
    out, n = [], len(path.pts)
    for i, p in enumerate(path.pts):
        if i == n - 1 and not path.closed:
            out.append(p)
            break
        q = path.pts[(i + 1) % n]
        straight = math.dist(p[:2], p[4:6]) < 0.01 and math.dist(q[:2], q[2:4]) < 0.01
        if not straight or math.dist(p[:2], q[:2]) < 24:
            out.append(p)
            continue
        cuts = 2 if math.dist(p[:2], q[:2]) > 46 else 1
        for j in range(cuts):
            a = [lerp(p[d], q[d], j / cuts) for d in (0, 1)]
            b = [lerp(p[d], q[d], (j + 1 / 3) / cuts) for d in (0, 1)]
            c = [lerp(p[d], q[d], (j - 1 / 3) / cuts) for d in (0, 1)] if j else p[2:4]
            out.append((*a, *c, *b))
    # The handle into a vertex after a straight side.
    done = []
    for i, p in enumerate(out):
        q = out[i - 1]
        if (i or path.closed) and math.dist(p[:2], p[2:4]) < 0.01 and math.dist(q[:2], q[4:6]) > 0.01 and math.dist(p[:2], q[:2]) > 7.9:
            p = (*p[:2], lerp(p[0], q[0], 1 / 3), lerp(p[1], q[1], 1 / 3), *p[4:6])
        done.append(p)
    return Path(done, path.closed)


class Turned:
    """A solid of revolution round x = cx that stands on y = foot."""

    def __init__(self, yaw, pitch=None, cx=CX, foot=476, step=9):
        self.yaw, self.pitch, self.cx, self.foot, self.step = yaw, pitch or (lambda f: PITCH), cx, foot, step

    # -- where things are
    def y(self, f, y):
        """The height y of the axis on the screen."""
        return self.foot + (y - self.foot) * cos(self.pitch(f)) / cos(PITCH)

    def at(self, f, r, y, az):
        """A point `r` from the axis at height y, `az` degrees round to the right of the front.
        Returns x, y, and how much it is in front (1: nearest to the eye, -1: farthest)."""
        a = az + self.yaw(f)
        return self.cx + r * sin(a), self.y(f, y) + r * cos(a) * sin(self.pitch(f)), cos(a)

    def morph(self, fn, step=None):
        return Morph(fn, step or self.step)

    def xyz(self, f, x, y, z):
        """A point beside the axis (x to the right, z to the eye), turned with the rest."""
        a, b = cos(self.yaw(f)), sin(self.yaw(f))
        return self.cx + x * a + z * b, self.y(f, y) + (z * a - x * b) * sin(self.pitch(f))

    def seen(self, f, n):
        """A direction of the solid (x, y down, z to the eye) as it is seen."""
        return View(self.yaw(f), self.pitch(f)).turn(*n)

    # -- the solid itself
    def ring(self, r, y, step=None):
        """The circle round the axis at height y."""
        return self.morph(lambda f: ell(self.cx, self.y(f, y), r, max(r * abs(sin(self.pitch(f))), 0.4)), step)

    def half(self, r, y, near=True, a0=0, a1=180, step=None):
        """The near or the far half of that circle, an open line."""
        way = 1 if near else -1
        return self.morph(lambda f: arc(self.cx, self.y(f, y), r, max(r * sin(self.pitch(f)), 0.4) * way, a0, a1, 6), step)

    def shape(self, prof, step=None, deep=False):
        """The outline of a profile: (radius, y[, 0: a corner]) from the top down. `deep`: a body that narrows
        downwards; seen from above its side is not where it is widest but where the eye just grazes it."""
        if deep:
            side = spline(*prof, closed=False).flat(8)
            at = range(0, len(side), 4)

            def now(f):
                p, right, low = self.pitch(f), [], -1e9
                for i in at:
                    a, b = side[max(i - 1, 0)], side[min(i + 1, len(side) - 1)]
                    c = clamp(math.tan(math.radians(p)) * (a[0] - b[0]) / max(b[1] - a[1], 1e-6), -0.99, 0.99) if i else 0.0
                    R, y = side[i]
                    low = max(low, self.y(f, y) + R * c * sin(p))
                    right.append((self.cx + R * math.sqrt(1 - c * c), low))
                right = spline(*right, closed=False)
                th = math.degrees(math.acos(clamp((right.pts[-1][0] - self.cx) / R)))
                head = arc(self.cx, self.y(f, prof[0][1]), prof[0][0], prof[0][0] * sin(p), 180, 360, 4)
                return join(right, arc(self.cx, low - R * sin(p) * sin(th), R, R * sin(p), th, 180 - th, 4), right.mirror(self.cx), head)
            return self.morph(now, step)
        return self.morph(lambda f: lathe(self.cx, [(p[0], self.y(f, p[1]), *p[2:]) for p in prof], sin(self.pitch(f))), step)

    def metal(self, g, prof, mat, up=0.35, down=0.6, dark=15, strips=True, extra=(), deep=False):
        """A turned metal part: its bands of light stand still while everything on it moves. Returns the path."""
        shape = self.shape(prof, deep=deep)
        x0, y0, x1, y1 = shape.bbox()
        paints = [(mat.dark, 100, dark), lin((x0, y0), (x1, y0 + 30), *round_bands(mat)),
                  lin((self.cx, y0), (self.cx, y1), (0, mat.hi, up), (0.3, mat.hi, 0), (0.6, mat.lo, 0), (1, mat.lo, down))]
        if strips:
            paints.append(lin((x0, y0), (x1, y0 + 14), (0, mat.hi, 0), (0.15, mat.hi, 0), (0.18, mat.hi, 0.8), (0.21, mat.hi, 0.8), (0.24, mat.hi, 0),
                              (0.68, mat.lo, 0), (0.71, mat.lo, 0.46), (0.78, mat.lo, 0.18), (0.8, mat.hi, 0.45), (0.82, mat.hi, 0.45), (0.84, mat.hi, 0)))
        g.paint(shape, *paints, *extra)
        return shape

    def bowl(self, g, y, r, mat, inside="#7a3a04", lip_=13):
        """An open mouth: the lip, the dark inside, the light on the near edge."""
        g.paint(self.ring(r, y), (mat.dark, 100, 15), lin((self.cx - r, y), (self.cx + r, y), *mat.fill[::-1]))
        inner = self.morph(lambda f: ell(self.cx, self.y(f, y) + 1, r - lip_, max(r * sin(self.pitch(f)) - lip_ * 0.42, 0.4)))
        g.paint(inner, lin((self.cx - r, y - r * 0.2), (self.cx + r, y + r * 0.2), mix(inside, "#000000", 0.42), inside, mix(inside, mat.fill[1], 0.34)), (mat.line[1], 100, 3))
        self.lip(g, y, r, mat, lip_, False)

    def lip(self, g, y, r, mat, lip_=13, whole=True):
        """The near half of the rim, once more over what comes out of the mouth."""
        def near(r, dy=0.0):
            return self.morph(lambda f: arc(self.cx, self.y(f, y) + dy, r, max(r * sin(self.pitch(f)), 0.4), 0, 180, 6))
        if whole:
            g.stroke(near(r - lip_ * 0.45), lin((self.cx - r, 0), (self.cx + r, 0), *mat.fill[::-1]), lip_)
            g.stroke(near(r + 3.5), mat.dark, 7.5)
            g.stroke(near(r - lip_, 1), mat.line[1], 3.4)
        g.stroke(self.morph(lambda f: arc(self.cx, self.y(f, y), r - lip_ * 0.45, max(r * sin(self.pitch(f)) - lip_ * 0.2, 0.4), 25, 165, 4)), mat.hi, 3.6, o=95)

    # -- what sits on it
    def wrap(self, paths, r, az=0.0, step=None):
        """Flat drawings laid on the round side: they slide, narrow towards the edge and bow as the surface does.
        `r`: the radius there, a number or a function of y (`radius(prof)`)."""
        reach = r if callable(r) else (lambda y: r)
        one = isinstance(paths, Path)

        see = self.facing(az, 30)

        def laid(path):
            path = thirds(path)

            def now(f):
                a0, s, k = az + self.yaw(f), sin(self.pitch(f)), sin(PITCH)

                def to(x, y):
                    R = reach(y)
                    a = clamp(a0 + math.degrees((x - self.cx) / R), -89, 89)
                    return self.cx + R * sin(a), self.y(f, y) + R * (cos(a) * s - k)
                return path.map(to)
            return self.morph(frozen(now, lambda f: see.fn(f) > 0), step)
        return laid(paths) if one else [laid(p) for p in paths]

    def facing(self, az=0.0, wide=0.0):
        """The opacity of something `wide` degrees to either side of `az`: 0 while all of it is behind."""
        return B(lambda f: 100 if abs((az + self.yaw(f) + 180) % 360 - 180) < 86 + wide else 0, 1)

    def spot(self, g, r, y, az, step=None):
        """A group on the round side for something small (a stone, a rivet), drawn round (cx, y)."""
        def at(f):
            p = self.at(f, r, y, az)
            return round(p[0] - self.cx, 1), round(p[1] - y - r * sin(PITCH), 1), p[2]
        at = frozen(at, lambda f: self.at(f, r, y, az)[2] > 0.05)
        return g.group(pivot=(self.cx, y), d=B(lambda f: at(f)[:2], step or self.step),
                       s=B(lambda f: (round(100 * max(at(f)[2], 0.02)), 100), step or self.step), o=self.facing(az))

    def meridians(self, g, prof, n, y0, y1, colour, o=40, w=3.5, phase=0.0, step=None):
        """Grooves down the side of a profile between two heights."""
        side = spline(*[(p[0], *p[1:]) for p in prof], closed=False).flat(12)
        ys = [lerp(y0, y1, i / 2) for i in range(3)]
        pts = [(min(side, key=lambda q: abs(q[1] - y))[0] * 0.965, y) for y in ys]
        for i in range(n):
            az = 360 * i / n + phase

            def show(f, az=az):
                return o * clamp(cos(az + self.yaw(f)) * 3 - 0.75)
            line = self.morph(frozen(lambda f, az=az: spline(*[self.at(f, *p, az)[:2] for p in pts], closed=False), lambda f: show(f) > 0), step)
            if any(show(f) > 0 for f in range(END + 1)):
                g.stroke(line, colour, w, o=B(show, step or self.step))

    def handles(self, behind, front, pts, mat, w=17, az=90.0, flap=None):
        """Two bent tubes on opposite sides, (radius, y) from the upper root to the lower one. They pass
        behind the body and in front of it. behind, front: the groups under and over the body."""
        for side in (az, az + 180):
            k0 = self.morph(lambda f, a=side: spline(*[self.at(f, p[0], p[1] - (flap(f) * (p[0] - pts[0][0]) if flap else 0), a)[:2] for p in pts], closed=False))
            for g, near in ((behind, False), (front, True)):
                k = self.morph(frozen(k0.fn, lambda f, a=side, near=near: (cos(a + self.yaw(f)) > 0) == near))
                shows = B(lambda f, a=side, near=near: 100 if (cos(a + self.yaw(f)) > 0) == near else 0, 1)
                if all(shows.fn(f) == 0 for f in range(END + 1)):
                    continue
                h = g.group(o=shows)
                ys = [p[1] for p in pts]
                top, low = min(ys), max(ys)
                h.paint(k, (mat.dark, 100, w + 15), (lin((self.cx, top), (self.cx, low), *mat.fill[:6]), 100, w))
                h.stroke(k.move(-w * 0.2, -w * 0.2), lin((0, top), (0, low), (0, mat.hi, 1), (0.75, mat.hi, 0.1)), w * 0.24)
                h.stroke(k.move(w * 0.26, w * 0.26), lin((0, top), (0, low), (0, mat.lo, 0.3), (1, mat.lo, 0.7)), w * 0.2)

    def view(self, y):
        """The same turn for flat-sided solids whose middle stands on the axis at height y."""
        return lambda f: View(self.yaw(f), self.pitch(f), c=(self.cx, self.y(f, y)))


def radius(prof):
    """How far from the axis the side of a profile is at each height (as seen at the front)."""
    line = spline(*[(p[0], p[1] + p[0] * sin(PITCH), *p[2:]) for p in prof], closed=False).flat(12)

    def at(y):
        if y <= line[0][1]:
            return line[0][0]
        for (r0, y0), (r1, y1) in zip(line, line[1:]):
            if y0 <= y <= y1:
                return max(lerp(r0, r1, (y - y0) / max(y1 - y0, 1e-6)), 8)
        return max(line[-1][0], 8)
    return at


class Egg:
    """An ellipsoid about the point `o` of a solid that turns: its outline is the true one, and drawings laid on it
    slide round it and end at its edge. Drawings are in degrees: x to the right of its front, y down from its belt."""

    def __init__(self, view, radii, o=(0, 0, 0), step=9):
        self.view, self.r, self.o, self.step = view, radii, o, step

    def at(self, f, lon, lat, k=1.0):
        """The point at `lon` degrees to the right and `lat` degrees down, k of the way from the middle to the skin."""
        s = (cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon))
        return self.view(f).at(*[o + k * r * v for o, r, v in zip(self.o, self.r, s)])

    def shape(self, grow=0.0, step=None):
        def now(f):
            v = self.view(f)
            cols = [[(r + grow) * v.k * a for a in v.turn(*e)[:2]] for r, e in zip(self.r, ((1, 0, 0), (0, 1, 0), (0, 0, 1)))]
            a, b, d = (sum(c[i] * c[j] for c in cols) for i, j in ((0, 0), (0, 1), (1, 1)))
            root = math.sqrt(a * d - b * b)
            q = math.sqrt(a + d + 2 * root)
            x, y = v.at(*self.o)
            return ell(0, 0, 1, 1).map(lambda p, s: (x + ((a + root) * p + b * s) / q, y + (b * p + (d + root) * s) / q))
        return Morph(now, step or self.step)

    def lay(self, path, k=1.0, step=None, fine=True):
        """A drawing on the skin; what is round the edge is held at the edge. k < 1: that much deeper inside."""
        if isinstance(path, (list, tuple)):
            return [self.lay(p, k, step, fine) for p in path]
        path = thirds(path) if fine else path

        def now(f):
            v = self.view(f)
            eye = [v.turn(*e)[2] for e in ((1, 0, 0), (0, 1, 0), (0, 0, 1))]

            def to(lon, lat):
                s = (cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon))
                m = [a / r for a, r in zip(s, self.r)]
                z = sum(a * b for a, b in zip(m, eye))
                if z < 0:
                    m = [a - z * b for a, b in zip(m, eye)]
                    q = math.sqrt(sum((r * a) ** 2 for a, r in zip(m, self.r))) or 1
                    s = [r * a / q for a, r in zip(m, self.r)]
                return v.at(*[o + k * r * a for o, r, a in zip(self.o, self.r, s)])
            return path.map(to)
        return Morph(now, step or self.step)

    def belt(self, lat, a0=-96, a1=96, step=None):
        """The near half of the circle `lat` degrees below the belt, an open line from edge to edge."""
        def now(f):
            y = self.view(f).y
            return spline(*[self.at(f, a - math.degrees(y), lat) for a in range(a0, a1 + 1, (a1 - a0) // 6)], closed=False)
        return Morph(now, step or self.step)


def tube(p0, r0, p1, r1):
    """The outline of a round bar from one point of the screen to another, thicker at one end if need be."""
    a = math.degrees(math.atan2(p1[1] - p0[1], p1[0] - p0[0]))
    d = math.degrees(math.acos(clamp((r0 - r1) / max(math.dist(p0, p1), 1e-6), -1, 1)))
    return join(arc(*p0, r0, r0, a + d, a + 360 - d, 4), arc(*p1, r1, r1, a - d, a + d, 3))


# ---- flat-sided solids ---------------------------------------------------------------------------------

def outward(faces, c=(0, 0, 0)):
    """The faces of a convex solid round c, each wound so that it is seen from outside."""
    out = []
    for f in faces:
        n = normal(*f[:3])
        m = [sum(p[a] for p in f) / len(f) - c[a] for a in range(3)]
        out.append(list(f) if sum(a * b for a, b in zip(n, m)) > 0 else list(reversed(f)))
    return out


def box(x0, y0, z0, x1, y1, z1):
    """Six faces: front, back, right, left, top, bottom (y down, z to the eye)."""
    a = {(i, j, k): ((x0, x1)[i], (y0, y1)[j], (z0, z1)[k]) for i in (0, 1) for j in (0, 1) for k in (0, 1)}
    q = [[a[0, 0, 1], a[1, 0, 1], a[1, 1, 1], a[0, 1, 1]], [a[1, 0, 0], a[0, 0, 0], a[0, 1, 0], a[1, 1, 0]],
         [a[1, 0, 1], a[1, 0, 0], a[1, 1, 0], a[1, 1, 1]], [a[0, 0, 0], a[0, 0, 1], a[0, 1, 1], a[0, 1, 0]],
         [a[0, 0, 0], a[1, 0, 0], a[1, 0, 1], a[0, 0, 1]], [a[0, 1, 1], a[1, 1, 1], a[1, 1, 0], a[0, 1, 0]]]
    return outward(q, ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2))


def prism(n, r0, r1, y0, y1, phase=0.0):
    """An upright prism of n sides: radius r0 at the top y0, r1 at the foot y1. The top is face 0, then the sides,
    the first one looking at the eye (at phase 0)."""
    def rim(r, y):
        return [(r * sin(phase + 360 * (i - 0.5) / n), y, r * cos(phase + 360 * (i - 0.5) / n)) for i in range(n)]
    a, b = rim(r0, y0), rim(r1, y1)
    sides = [[a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]] for i in range(n)]
    return outward([a, *sides], (0, (y0 + y1) / 2, 0))


def hull(faces, view, n=20):
    """The outline of a convex solid: the farthest corner in each of n directions. Where one corner takes over from
    another the side between them lies on the outline, so the points between two keys do too."""
    pts = [view.at(*p) for f in faces for p in f]
    return Path([max(pts, key=lambda p: p[0] * cos(360 * i / n + 4) + p[1] * sin(360 * i / n + 4)) * 3 for i in range(n)])


def solid3(g, faces, view, mat, w=15, edge=3.0, step=9, paint=None, gain=1.0, edge_o=70, on=None, gloss_=0.0, level=0.5):
    """A convex solid of flat faces, like `solid`, with each path written once. `paint(i)`: the material of a
    face. `on(i, group, lay)`: draws on face i while it is seen; lay(path) puts a flat drawing on it: its x runs
    along the first side of the face from its middle, its y down from there, in the units of the solid.
    `level`: how light a face is that stands sideways to the light; `gain`: how much the light changes it."""
    g.stroke(Morph(lambda t: hull(faces, view(t)), step), mat.dark, w)
    front = g.group()
    for i, f in enumerate(faces):
        def look(t, f=f):
            v = view(t)
            return v, normal(*[v.turn(*p) for p in f[:3]])

        def path(t, f=f, look=look):
            v, n = look(t)
            pts = [v.at(*p) for p in f]
            if n[2] <= 0:
                pts = [(sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts))] * len(pts)
            return Path([(x, y) * 3 for x, y in pts])
        if all(look(t)[1][2] <= 0 for t in range(0, END + 1, 3)):
            continue
        path = frozen(path, lambda t, look=look: look(t)[1][2] > 0)
        shows = B(lambda t, look=look: 100 if look(t)[1][2] > 0 else 0, 1)
        m = paint(i) if paint else mat
        shows = 100 if all(shows.fn(t) for t in range(0, END + 1, 3)) else shows
        colour = B(lambda t, look=look, m=m: m.shade(level + (lit(look(t)[1]) - 0.5) * gain), step)
        p = Morph(path, step)
        h = front.group(o=shows)
        h.paint(p, colour, *([(m.hi, edge_o, edge)] if edge else []))
        if gloss_:
            # The light that lies across a face comes and goes as it turns.
            h.fill(p, lin(*[(p.bbox()[j], p.bbox()[j + 1]) for j in (0, 2)], (0, "#ffffff", gloss_), (0.45, "#ffffff", gloss_ * 0.2), (0.5, "#ffffff", 0), (1, "#ffffff", 0)))
        if on:
            on(i, h, plane(f, view, step, lambda t, look=look: look(t)[1][2] > 0))
    return front


def plane(f, view, step=9, shown=lambda t: True):
    """lay(path): a flat drawing on the face f of a solid, about the middle of the face."""
    c = [sum(p[a] for p in f) / len(f) for a in range(3)]
    a, b = min(((f[0], f[1]), (f[1], f[2])), key=lambda e: abs(e[1][1] - e[0][1]))     # the level one of two sides
    u = [q - p for p, q in zip(a, b)]
    n = normal(*f[:3])
    v = (n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0])
    lu, lv = math.hypot(*u), math.hypot(*v)
    u, v = [a / lu for a in u], [a / lv for a in v]
    # y runs down the face, x to the right as it is read from outside.
    down = 1 if v[1] > 1e-6 or (abs(v[1]) <= 1e-6 and v[2] > 0) else -1
    v = [a * down for a in v]
    r = (v[1] * n[2] - v[2] * n[1], v[2] * n[0] - v[0] * n[2], v[0] * n[1] - v[1] * n[0])
    if sum(a * b for a, b in zip(r, u)) < 0:
        u = [-a for a in u]

    def lay(path):
        if isinstance(path, (list, tuple)):
            return [lay(p) for p in path]
        return Morph(frozen(lambda t: path.map(lambda x, y, w=view(t): w.at(*[c[a] + u[a] * x + v[a] * y for a in range(3)])), shown), step)
    return lay


def slab3(g, path, depth, view, mat, w=15, step=9, n=4):
    """A flat shape with thickness (its own coordinates about (0, 0)), turned any way. Returns lay(path) for its face."""
    def at(z):
        def now(t):
            v = view(t)
            return path.map(lambda x, y: v.at(x, y, z))
        return Morph(now, step)
    zs = [lerp(-depth / 2, depth / 2, i / (n - 1)) for i in range(n)]
    for z in zs:
        g.stroke(at(z), mat.dark, w)
    x0, y0, x1, y1 = at(0).bbox()
    for z in zs[:-1]:
        g.fill(at(z), lin((x0, y0), (x1, y1), *mat.side))
    return lambda p, z=depth / 2: [Morph(lambda t, q=q: q.map(lambda x, y, v=view(t): v.at(x, y, z)), step) for q in (p if isinstance(p, list) else [p])]




def disc(g, at, n, r, view_n, mat, thick=5, step=9, w=9, mark=None):
    """A coin: a round plate about the point at(f) on the screen, whose axis is the unit vector n in its solid.
    `view_n(f, n)`: that vector as it is seen (x, y, z to the eye). step None: it only moves, its shape is the
    one it has at rest (for a heap of them, which would weigh too much)."""
    if step is None:
        x, y = at(END)
        g = g.group(d=B(lambda f: (at(f)[0] - x, at(f)[1] - y), 9))
        rest, view_n, step = view_n, (lambda f, n: rest(END, n)), END
        at = (lambda f: (x, y))
    def face(k, scale=1.0):
        def now(f):
            x, y = at(f)
            a, b, c = view_n(f, n)
            if c < 0:
                a, b, c = -a, -b, -c
            return ell(x + a * thick * k, y + b * thick * k, r * scale, max(r * scale * c, 0.6), math.degrees(math.atan2(b, a)) + 90)
        return Morph(now, step)
    top, low = face(0.5), face(-0.5)
    x0, y0, x1, y1 = top.bbox()
    g.stroke([low, top], mat.dark, w)
    g.fill(low, lin((x0, 0), (x1, 0), *mat.side))
    g.paint(top, lin((x0, y0), (x1, y1), *mat.fill), (mat.hi, 70, 2))
    g.stroke(face(0.5, 0.64), mat.line[1], 2.6)


def crystal(axis, long, r, tip=0.34, n=6, foot=0.62):
    """A cut crystal that grows out of (0, 0, 0) along the vector `axis`: n sides, a point at the end."""
    l = math.hypot(*axis)
    a = [v / l for v in axis]
    u = (a[2], 0.0, -a[0]) if abs(a[1]) < 0.999 else (1.0, 0.0, 0.0)
    q = math.hypot(*u)
    u = [v / q for v in u]
    v = (a[1] * u[2] - a[2] * u[1], a[2] * u[0] - a[0] * u[2], a[0] * u[1] - a[1] * u[0])

    def rim(h, rr):
        return [tuple(a[d] * h + rr * (u[d] * cos(360 * i / n) + v[d] * sin(360 * i / n)) for d in range(3)) for i in range(n)]
    low, top, end = rim(0, r * foot), rim(long * (1 - tip), r), tuple(x * long for x in a)
    faces = []
    for i in range(n):
        j = (i + 1) % n
        faces += [[low[i], low[j], top[j], top[i]], [top[i], top[j], end]]
    return outward(faces, [x * long * 0.5 for x in a])


def gem(k=1.0):
    """A small stone cut to eight faces."""
    a = [(k, 0, 0), (0, 0, k), (-k, 0, 0), (0, 0, -k)]
    return outward([[a[i], a[(i + 1) % 4], (0, s * k * 1.15, 0)] for i in range(4) for s in (-1, 1)])


def cut_stone():
    """A cut diamond of radius 1 that stands on its tip."""
    def rim(r, y, off=0.0):
        return [(r * cos(45 * i + off), y, r * sin(45 * i + off)) for i in range(8)]
    table, belt, tip = rim(0.56, -0.46), rim(1.0, -0.08, 22.5), (0.0, 0.98, 0.0)
    faces = [table]
    for i in range(8):
        j = (i + 1) % 8
        faces += [[table[i], table[j], belt[i]], [table[j], belt[j], belt[i]], [belt[i], belt[j], tip]]
    return outward(faces)
