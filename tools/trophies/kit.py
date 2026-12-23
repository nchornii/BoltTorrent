"""The drawing kit of BoltTorrent's trophies: shapes, paints, materials and motion, written out as Lottie.

A trophy is drawn back to front on a 512 x 512 canvas, 60 frames a second, 180 frames, and loops.
Everything is a vector: filled and stroked paths with flat or gradient paint, plain layers with a
parent, a transform and at most one mask. Nothing else of Lottie is used, so the small renderer of
the window (`crates/bolttorrent_desktop/src/views/achievements/lottie.rs`) plays it, and so do rlottie
and lottie-web.
"""
import colorsys
import gzip
import json
import math

SIZE, FPS, END = 512, 60, 180
TAU = math.tau


# ---- numbers and colours -------------------------------------------------------------------------

def lerp(a, b, k):
    return a + (b - a) * k


def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))


def smooth(k):
    k = clamp(k)
    return k * k * (3 - 2 * k)


def rgb(c):
    if isinstance(c, (tuple, list)):
        return tuple(c[:3])
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) / 255 for i in (0, 2, 4))


def mix(a, b, k):
    a, b = rgb(a), rgb(b)
    return tuple(lerp(x, y, k) for x, y in zip(a, b))


def _oklab(c):
    r, g, b = (x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in rgb(c))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def _from_oklab(L, a, b):
    l, m, s = ((L + 0.3963377774 * a + 0.2158037573 * b) ** 3,
               (L - 0.1055613458 * a - 0.0638541728 * b) ** 3,
               (L - 0.0894841775 * a - 1.2914855480 * b) ** 3)
    out = (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
           -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
           -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)
    return tuple(clamp(12.92 * x if x <= 0.0031308 else 1.055 * max(x, 0) ** (1 / 2.4) - 0.055) for x in out)


def tone(c, dl=0.0, chroma=1.0, hue=0.0):
    """The colour with its lightness moved by `dl`, its chroma scaled, its hue turned (degrees)."""
    L, a, b = _oklab(c)
    C, h = math.hypot(a, b) * chroma, math.atan2(b, a) + math.radians(hue)
    return _from_oklab(clamp(L + dl), C * math.cos(h), C * math.sin(h))


# ---- motion --------------------------------------------------------------------------------------

EASE = {
    "lin": (0.167, 0.167, 0.833, 0.833),
    "io": (0.45, 0.0, 0.55, 1.0),       # a swing between two rests
    "soft": (0.33, 0.0, 0.67, 1.0),
    "out": (0.16, 0.84, 0.36, 1.0),     # arrives
    "in": (0.64, 0.0, 0.86, 0.36),      # leaves, falls
    "pop": (0.3, 1.5, 0.6, 1.0),        # arrives a little past the mark
    "go": (0.3, 0.34, 0.36, 1.0),       # already under way, runs down slowly: a spin, a slide
    "hold": None,
}


class K:
    """Keyframes: (frame, value[, ease to the next one])."""

    def __init__(self, *keys):
        self.keys = [(k[0], k[1], k[2] if len(k) > 2 else "io") for k in keys]

    def map(self, f):
        return K(*[(t, f(v), e) for t, v, e in self.keys])


class B:
    """A value computed at every `step`-th frame (or at the frames of a list) and joined by straight lines."""

    def __init__(self, fn, step=6, t0=0, t1=END):
        self.fn, self.step, self.t0, self.t1 = fn, step, t0, t1

    def map(self, f):
        return B(lambda t: f(self.fn(t)), self.step, self.t0, self.t1)

    def frames(self):
        if isinstance(self.step, (list, tuple)):
            yield from sorted({self.t0, self.t1, *(t for t in self.step if self.t0 < t < self.t1)})
            return
        t = self.t0
        while t < self.t1:
            yield t
            t += self.step
        yield self.t1


def wave(amp, cycles=1, phase=0.0, mid=0.0):
    """A sine that closes the loop: `cycles` whole turns in the animation."""
    return lambda t: mid + amp * math.sin(TAU * (cycles * t / END + phase))


def ring(t, t0, amp, period=26, decay=0.055):
    """A hit at frame t0 ringing out."""
    return 0.0 if t < t0 else amp * math.exp(-decay * (t - t0)) * math.sin(TAU * (t - t0) / period)


def num(v):
    v = round(v, 2)
    return int(v) if v == int(v) else v


def _vec(v, f):
    return [f(x) for x in v] if isinstance(v, (tuple, list)) else [f(v)]


def prop(v, f=num, scalar=False):
    """A Lottie property from a number, a tuple, K or B."""
    if isinstance(v, K):
        out = []
        for i, (t, val, ease) in enumerate(v.keys):
            key = {"t": t, "s": _vec(val, f)}
            if i < len(v.keys) - 1:
                if EASE[ease] is None:
                    key["h"] = 1
                else:
                    a, b, c, d = EASE[ease]
                    key["o"], key["i"] = {"x": [a], "y": [b]}, {"x": [c], "y": [d]}
            out.append(key)
        return {"a": 1, "k": out}
    if isinstance(v, B):
        frames = [(t, _vec(v.fn(t), f)) for t in v.frames()]
        if all(s == frames[0][1] for _, s in frames):
            v = v.fn(0)
        else:
            return {"a": 1, "k": _linear(frames, v.step)}
    out = _vec(v, f)
    return {"a": 0, "k": out[0] if scalar or not isinstance(v, (tuple, list)) else out}


def _linear(frames, step=None):
    """Linear keys, without the ones a straight line already gives. Where the frames follow a motion
    (`Glide.drive`), each key eases to the next one as that motion does: few keys, and no corners."""
    drive = getattr(step, "drive", None)

    def ease(a, b):
        if drive and a >= step.fast:
            go = drive(b) - drive(a)
            if abs(go) > 1e-3 * step.reach:
                k = (b - a) / 3 / go
                y0, y1 = (drive(a + 0.01) - drive(a)) / 0.01 * k, 1 - (drive(b) - drive(b - 0.01)) / 0.01 * k
                if max(abs(y0), abs(y1)) < 1.6:
                    return {"x": [0.333], "y": [round(y0, 2)]}, {"x": [0.667], "y": [round(y1, 2)]}
        return {"x": [0.167], "y": [0.167]}, {"x": [0.833], "y": [0.833]}
    keep = [frames[0]]
    for i in range(1, len(frames) - 1):
        if not (frames[i][1] == keep[-1][1] == frames[i + 1][1]):
            keep.append(frames[i])
    keep.append(frames[-1])
    out = []
    for i, (t, s) in enumerate(keep):
        key = {"t": t, "s": s}
        if i < len(keep) - 1:
            key["o"], key["i"] = ease(t, keep[i + 1][0])
        out.append(key)
    return out


class Glide(list):
    """The frames at which things driven by one motion are written. `drive(f)`: that motion; keys between which
    nothing but it changes need no neighbours. `fast`: up to this frame it all moves too fast to be seen
    closely, so it is written in whole pixels and straight lines."""

    def __init__(self, frames, drive=None, fast=0):
        super().__init__(sorted({*frames, 0, END}))
        self.drive, self.fast = drive, fast
        self.reach = max(abs(drive(f)) for f in range(max(fast, END - 60), END + 1)) or 1 if drive else 1


def swing(cycles=1):
    """The frames for whatever follows a sine of so many swings in a loop."""
    return Glide([END * (i + q) / (2 * cycles) for i in range(2 * cycles) for q in (0, 1 / 6, 1 / 2, 5 / 6)] if 60 % cycles == 0 else
                 range(0, END, max(3, round(15 / cycles))), lambda f: math.sin(TAU * cycles * f / END))


# ---- paths ---------------------------------------------------------------------------------------

class Path:
    """Vertices with absolute handles: (x, y, in x, in y, out x, out y)."""

    def __init__(self, pts, closed=True):
        self.pts, self.closed = pts, closed

    def at(self, _t):
        return self

    def map(self, f):
        return Path([(*f(p[0], p[1]), *f(p[2], p[3]), *f(p[4], p[5])) for p in self.pts], self.closed)

    def move(self, dx=0, dy=0):
        return self.map(lambda x, y: (x + dx, y + dy))

    def scale(self, sx, sy=None, c=(256, 256)):
        sy = sx if sy is None else sy
        return self.map(lambda x, y: (c[0] + (x - c[0]) * sx, c[1] + (y - c[1]) * sy))

    def rot(self, deg, c=(256, 256)):
        k, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
        return self.map(lambda x, y: (c[0] + (x - c[0]) * k - (y - c[1]) * s,
                                      c[1] + (x - c[0]) * s + (y - c[1]) * k))

    def mirror(self, cx=256):
        m = self.map(lambda x, y: (2 * cx - x, y))
        return m.reverse()

    def reverse(self):
        return Path([(p[0], p[1], p[4], p[5], p[2], p[3]) for p in reversed(self.pts)], self.closed)

    def flat(self, n=10):
        out, count = [], len(self.pts)
        for i in range(count if self.closed else count - 1):
            a, b = self.pts[i], self.pts[(i + 1) % count]
            for j in range(n):
                k = j / n
                u = 1 - k
                out.append(tuple(u ** 3 * a[d] + 3 * u * u * k * a[4 + d] + 3 * u * k * k * b[2 + d] + k ** 3 * b[d]
                                 for d in (0, 1)))
        if not self.closed:
            out.append(self.pts[-1][:2])
        return out

    def bbox(self):
        f = self.flat()
        xs, ys = [p[0] for p in f], [p[1] for p in f]
        return min(xs), min(ys), max(xs), max(ys)

    def area(self):
        f = self.flat(6)
        return sum(f[i - 1][0] * f[i][1] - f[i][0] * f[i - 1][1] for i in range(len(f))) / 2

    def inset(self, d):
        """The same outline `d` inside (closed) or to the right (open); handles keep their shape."""
        pts, n = self.pts, len(self.pts)
        side = 1 if not self.closed or self.area() >= 0 else -1

        def unit(x, y):
            l = math.hypot(x, y)
            return (x / l, y / l) if l > 1e-6 else None

        def toward(i, j, out):
            """The direction of the curve at vertex i on its segment to / from vertex j."""
            p, q = pts[i], pts[j]
            chain = ([p[4:6], q[2:4], q[:2]] if out else [p[2:4], q[4:6], q[:2]])
            for c in chain:
                u = unit(c[0] - p[0], c[1] - p[1])
                if u:
                    return u if out else (-u[0], -u[1])
            return (1.0, 0.0)

        moved = []
        for i, p in enumerate(pts):
            first, last = not self.closed and i == 0, not self.closed and i == n - 1
            a = toward(i, (i - 1) % n, False) if not first else None
            b = toward(i, (i + 1) % n, True) if not last else None
            a, b = a or b, b or a
            na, nb = (-a[1] * side, a[0] * side), (-b[1] * side, b[0] * side)
            dot = max(na[0] * nb[0] + na[1] * nb[1], -0.6)
            mx, my = (na[0] + nb[0]) / (1 + dot), (na[1] + nb[1]) / (1 + dot)
            moved.append((p[0] + mx * d, p[1] + my * d))
        out = []
        for i, p in enumerate(pts):
            j, h = (i - 1) % n, (i + 1) % n

            def ratio(k):
                l = math.dist(p[:2], pts[k][:2])
                return clamp(math.dist(moved[i], moved[k]) / l, 0, 3) if l > 1e-6 else 1.0

            ra, rb = ratio(j), ratio(h)
            x, y = moved[i]
            out.append((x, y, x + (p[2] - p[0]) * ra, y + (p[3] - p[1]) * ra,
                        x + (p[4] - p[0]) * rb, y + (p[5] - p[1]) * rb))
        return Path(out, self.closed)

    def lottie(self, coarse=False):
        """`coarse`: whole pixels, for a moment of a fast move that nobody can see so closely."""
        def r(v):
            v = round(v, 0 if coarse else 1)
            return int(v) if v == int(v) else v
        return {"c": self.closed,
                "v": [[r(p[0]), r(p[1])] for p in self.pts],
                "i": [[r(p[2] - p[0]), r(p[3] - p[1])] for p in self.pts],
                "o": [[r(p[4] - p[0]), r(p[5] - p[1])] for p in self.pts]}


class Morph:
    """A path that changes: `fn(frame)` gives it, always with the same number of vertices."""

    def __init__(self, fn, step=6, t0=0, t1=END):
        self.fn, self.step, self.t0, self.t1 = fn, step, t0, t1

    def at(self, t):
        return self.fn(t)

    def frames(self):
        return list(B(None, self.step, self.t0, self.t1).frames())

    def _with(self, f):
        return Morph(lambda t: f(self.fn(t)), self.step, self.t0, self.t1)

    def map(self, f):
        return self._with(lambda p: p.map(f))

    def move(self, dx=0, dy=0):
        return self._with(lambda p: p.move(dx, dy))

    def mirror(self, cx=256):
        return self._with(lambda p: p.mirror(cx))

    def inset(self, d):
        return self._with(lambda p: p.inset(d))

    def bbox(self):
        """Where it is at rest: a loop is there at both its ends, an entrance at its last frame."""
        return self.fn(END if self.t1 == END and not self.t0 else self.t0).bbox()


def poly(*pts, r=0, closed=True):
    """A polygon; a vertex is (x, y) or (x, y, its own corner radius)."""
    out, n = [], len(pts)
    for i, p in enumerate(pts):
        x, y = p[0], p[1]
        rad = p[2] if len(p) > 2 else r
        a, b = pts[(i - 1) % n], pts[(i + 1) % n]
        if rad <= 0 or (not closed and i in (0, n - 1)):
            out.append((x, y, x, y, x, y))
            continue
        ua, ub = (a[0] - x, a[1] - y), (b[0] - x, b[1] - y)
        la, lb = math.hypot(*ua), math.hypot(*ub)
        ua, ub = (ua[0] / la, ua[1] / la), (ub[0] / lb, ub[1] / lb)
        ang = math.acos(clamp(ua[0] * ub[0] + ua[1] * ub[1], -1, 1))
        if ang > math.pi - 0.02:
            out.append((x, y, x, y, x, y))
            continue
        cut = min(rad / math.tan(ang / 2), la * 0.5, lb * 0.5)
        h = cut * (1 - 4 / 3 * math.tan((math.pi - ang) / 4) * math.tan(ang / 2))
        pa, pb = (x + ua[0] * cut, y + ua[1] * cut), (x + ub[0] * cut, y + ub[1] * cut)
        out.append((*pa, *pa, x + ua[0] * h, y + ua[1] * h))
        out.append((*pb, x + ub[0] * h, y + ub[1] * h, *pb))
    return Path(out, closed)


def spline(*pts, closed=True, k=0.5):
    """A smooth curve through the points; a point (x, y, 0) is a sharp corner."""
    n, out = len(pts), []
    for i, p in enumerate(pts):
        x, y = p[0], p[1]
        a = pts[(i - 1) % n] if closed or i > 0 else p
        b = pts[(i + 1) % n] if closed or i < n - 1 else p
        if len(p) > 2 and p[2] == 0:
            out.append((x, y, lerp(x, a[0], 0.3), lerp(y, a[1], 0.3), lerp(x, b[0], 0.3), lerp(y, b[1], 0.3)))
            continue
        la, lb = math.dist((x, y), a[:2]), math.dist((x, y), b[:2])
        tx, ty = b[0] - a[0], b[1] - a[1]
        l = math.hypot(tx, ty) or 1
        tx, ty = tx / l, ty / l
        ka, kb = la * k * 0.72, lb * k * 0.72
        out.append((x, y, x - tx * ka, y - ty * ka, x + tx * kb, y + ty * kb))
    return Path(out, closed)


def ell(cx, cy, rx, ry=None, rot=0.0):
    ry = rx if ry is None else ry
    c = 0.5523
    p = Path([(cx, cy - ry, cx - rx * c, cy - ry, cx + rx * c, cy - ry),
              (cx + rx, cy, cx + rx, cy - ry * c, cx + rx, cy + ry * c),
              (cx, cy + ry, cx + rx * c, cy + ry, cx - rx * c, cy + ry),
              (cx - rx, cy, cx - rx, cy + ry * c, cx - rx, cy - ry * c)])
    return p.rot(rot, (cx, cy)) if rot else p


def arc(cx, cy, rx, ry, a0, a1, n=4):
    """An open arc; angles in degrees, 0 to the right, 90 down."""
    step = math.radians(a1 - a0) / n
    h, out = 4 / 3 * math.tan(step / 4), []
    for i in range(n + 1):
        a = math.radians(a0) + step * i
        x, y = cx + rx * math.cos(a), cy + ry * math.sin(a)
        dx, dy = -rx * math.sin(a) * h, ry * math.cos(a) * h
        out.append((x, y, x - dx if i else x, y - dy if i else y, x + dx if i < n else x, y + dy if i < n else y))
    return Path(out, False)


def join(*paths, closed=True):
    """One path along several: each starts where the last one ended (or a line goes there)."""
    out = []
    for p in paths:
        for i, q in enumerate(p.pts):
            if i == 0 and out and math.dist(out[-1][:2], q[:2]) < 0.05:
                last = out.pop()
                out.append((*last[:4], *q[4:6]))
            else:
                out.append(q)
    if closed and len(out) > 2 and math.dist(out[0][:2], out[-1][:2]) < 0.05:
        last = out.pop()
        out[0] = (*out[0][:2], *last[2:4], *out[0][4:6])
    return Path(out, closed)


def rrect(x, y, w, h, r):
    return poly((x, y), (x + w, y), (x + w, y + h), (x, y + h), r=r)


def star(cx, cy, R, r, n=5, rot=-90.0, round_out=0.0, round_in=0.0):
    pts = []
    for i in range(2 * n):
        a, q = math.radians(rot) + math.pi * i / n, r if i % 2 else R
        pts.append((cx + q * math.cos(a), cy + q * math.sin(a), round_in if i % 2 else round_out))
    return poly(*pts)


def svg(d):
    """The paths of an SVG `d` (M L H V C S Q Z and their relative forms)."""
    import re
    tok = re.findall(r"[MLHVCSQZmlhvcsqz]|-?\d*\.?\d+(?:e-?\d+)?", d)
    out, cur, i, cmd = [], [], 0, ""
    x = y = 0.0
    last = None

    def end(closed):
        nonlocal cur
        if len(cur) > 1:
            if closed and math.dist(cur[0][:2], cur[-1][:2]) < 0.05:
                q = cur.pop()
                cur[0] = (*cur[0][:2], *q[2:4], *cur[0][4:6])
            out.append(Path(cur, closed))
        cur = []

    while i < len(tok):
        if tok[i].isalpha():
            cmd = tok[i]
            i += 1
            if cmd in "Zz":
                sx, sy = cur[0][:2] if cur else (x, y)
                end(True)
                x, y = sx, sy
                continue
        rel = cmd.islower()
        c = cmd.upper()
        n = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4}[c]
        a = [float(v) for v in tok[i:i + n]]
        i += n
        if rel:
            a = [v + (y if (c == "V" or (c != "H" and j % 2)) else x) for j, v in enumerate(a)]
        if c == "M":
            end(False)
            x, y = a
            cur = [(x, y, x, y, x, y)]
            cmd = "l" if rel else "L"
            last = None
            continue
        if not cur:
            cur = [(x, y, x, y, x, y)]
        if c in "LHV":
            nx, ny = (a[0], a[1]) if c == "L" else (a[0], y) if c == "H" else (x, a[0])
            h1, h2 = (x, y), (nx, ny)
            last = None
        elif c == "Q":
            q, (nx, ny) = a[:2], a[2:]
            h1 = (x + 2 / 3 * (q[0] - x), y + 2 / 3 * (q[1] - y))
            h2 = (nx + 2 / 3 * (q[0] - nx), ny + 2 / 3 * (q[1] - ny))
            last = None
        else:
            h1 = tuple(a[:2]) if c == "C" else ((2 * x - last[0], 2 * y - last[1]) if last else (x, y))
            h2, (nx, ny) = tuple(a[-4:-2]), a[-2:]
            last = h2
        p = cur[-1]
        cur[-1] = (*p[:4], *h1)
        cur.append((nx, ny, *h2, nx, ny))
        x, y = nx, ny
    end(False)
    return out


_FONTS = {}


def text(s, font, size, cx, cy, track=0.0, sx=1.0):
    """The contours of a line of text, its capitals centred at (cx, cy)."""
    from fontTools.pens.recordingPen import DecomposingRecordingPen
    from fontTools.ttLib import TTFont
    f = _FONTS.setdefault(font, TTFont(font))
    glyphs, cmap, k = f.getGlyphSet(), f.getBestCmap(), size / f["head"].unitsPerEm
    cap = getattr(f["OS/2"], "sCapHeight", 0) or f["head"].unitsPerEm * 0.7
    names = [cmap[ord(ch)] for ch in s]
    total = sum(glyphs[n].width for n in names) * k * sx + track * (len(names) - 1)
    x0, out = cx - total / 2, []
    for n in names:
        pen = DecomposingRecordingPen(glyphs)
        glyphs[n].draw(pen)
        d = []
        for op, args in pen.value:
            p = [(x0 + a[0] * k * sx, cy + (cap / 2 - a[1]) * k) for a in args if a]
            if op == "moveTo":
                d.append("M%f %f" % p[0])
            elif op == "lineTo":
                d.append("L%f %f" % p[0])
            elif op == "curveTo":
                d.append("C" + " ".join("%f %f" % q for q in p))
            elif op == "qCurveTo":
                for j in range(len(p) - 1):
                    c = p[j]
                    e = p[j + 1] if j == len(p) - 2 else ((p[j][0] + p[j + 1][0]) / 2, (p[j][1] + p[j + 1][1]) / 2)
                    d.append("Q%f %f %f %f" % (*c, *e))
            elif op in ("closePath", "endPath"):
                d.append("Z")
        out += svg(" ".join(d))
        x0 += glyphs[n].width * k * sx + track
    return out


# ---- paint ---------------------------------------------------------------------------------------

class Grad:
    def __init__(self, kind, a, b, stops):
        self.kind, self.a, self.b, self.stops = kind, a, b, stops

    def lottie(self):
        st = [(s[0], rgb(s[1]), s[2] if len(s) > 2 else 1) for s in self.stops]
        k = []
        for t, c, _ in st:
            k += [round(t, 3), *(round(x, 3) for x in c)]
        if any(a != 1 for _, _, a in st):
            for t, _, a in st:
                k += [round(t, 3), round(a, 3)]
        return {"t": self.kind, "s": prop(self.a), "e": prop(self.b),
                "g": {"p": len(st), "k": {"a": 0, "k": k}}}


def lin(a, b, *stops):
    return Grad(1, a, b, spread(stops))


def rad(c, r, *stops):
    """From the centre out; the centre may move (K, B)."""
    edge = c.map(lambda p: (p[0] + r, p[1])) if isinstance(c, (K, B)) else (c[0] + r, c[1])
    return Grad(2, c, edge, spread(stops))


def spread(stops):
    """Bare colours get even places."""
    n = len(stops)
    return [s if isinstance(s, tuple) and not isinstance(s[0], str) and len(s) in (2, 3) and not
            (len(s) == 3 and isinstance(s[1], float)) else ((i / (n - 1)) if n > 1 else 0, s)
            for i, s in enumerate(stops)]


# ---- the drawing ---------------------------------------------------------------------------------

def _tr(pivot=(0, 0), d=(0, 0), r=0, s=(100, 100), o=100):
    place = (lambda v: (pivot[0] + v[0], pivot[1] + v[1]))
    p = d.map(place) if isinstance(d, (K, B)) else place(d)
    return {"a": prop(tuple(pivot)), "p": prop(p), "r": prop(r), "s": prop(s), "o": prop(o)}


def _sh(path):
    if isinstance(path, Morph):
        step = getattr(path, "step", None)
        fast = getattr(step, "fast", 0)
        frames = [(t, [path.at(t).lottie(t < fast)]) for t in path.frames()]
        # Lottie interpolates corresponding vertices by index. A missing vertex
        # displaces everything that follows it, including clips and outlines.
        first = frames[0][1][0]
        for t, (shape,) in frames[1:]:
            if shape["c"] != first["c"] or len(shape["v"]) != len(first["v"]):
                raise ValueError(f"Morph changes topology at frame {t}: "
                                 f"{len(first['v'])} to {len(shape['v'])} vertices, "
                                 f"closed {first['c']} to {shape['c']}")
        if all(f[1] == frames[0][1] for f in frames):
            return {"ty": "sh", "ks": {"a": 0, "k": frames[0][1][0]}}
        return {"ty": "sh", "ks": {"a": 1, "k": _linear(frames, step)}}
    return {"ty": "sh", "ks": {"a": 0, "k": path.lottie()}}


class Group:
    """Things drawn one over another, the first at the back."""

    def __init__(self, tr=None):
        self.items, self.tr = [], tr or {}

    def group(self, pivot=(0, 0), d=(0, 0), r=0, s=(100, 100), o=100):
        g = Group(dict(pivot=pivot, d=d, r=r, s=s, o=o))
        self.items.append(g)
        return g

    def _paths(self, p):
        return list(p) if isinstance(p, (list, tuple)) else [p]

    def fill(self, path, paint, o=100, even=False):
        if isinstance(paint, Grad):
            st = {"ty": "gf", "o": prop(o), "r": 2 if even else 1, **paint.lottie()}
        else:
            c = paint if isinstance(paint, (K, B)) else (*rgb(paint), 1)
            if isinstance(c, (K, B)):
                c = c.map(lambda v: (*rgb(v), 1))
            st = {"ty": "fl", "o": prop(o), "r": 2 if even else 1, "c": prop(c, lambda v: round(v, 3))}
        self.items.append([*map(_sh, self._paths(path)), st, {"ty": "tr", **_tr()}])
        return self

    def stroke(self, path, paint, w=8, o=100, trim=None, cap=2, corner=2):
        line = {"o": prop(o), "w": prop(w), "lc": cap, "lj": corner, "ml": 4}
        if isinstance(paint, Grad):
            st = {"ty": "gs", **line, **paint.lottie()}
        else:
            c = paint.map(lambda v: (*rgb(v), 1)) if isinstance(paint, (K, B)) else (*rgb(paint), 1)
            st = {"ty": "st", **line, "c": prop(c, lambda v: round(v, 3))}
        items = [*map(_sh, self._paths(path))]
        if trim:
            s, e, *off = trim
            items.append({"ty": "tm", "s": prop(s), "e": prop(e), "o": prop(off[0] if off else 0), "m": 1})
        self.items.append([*items, st, {"ty": "tr", **_tr()}])
        return self

    def paint(self, path, *paints):
        """One path under several paints, the first at the back: (paint) or (paint, opacity) fills it,
        (paint, opacity, width) strokes it. A path that turns is written once, not once for each paint."""
        styles = []
        for p in paints:
            ink, o, w = (*p, None, None)[:3] if isinstance(p, tuple) and not isinstance(p[0], (int, float)) else (p, None, None)
            one = Group()
            if w is None:
                one.fill([], ink, 100 if o is None else o)
            else:
                one.stroke([], ink, w, 100 if o is None else o)
            styles.append(one.items[0][0])
        self.items.append([*map(_sh, self._paths(path)), *reversed(styles), {"ty": "tr", **_tr()}])
        return self

    def lottie(self):
        out = []
        for it in reversed(self.items):
            if isinstance(it, Group):
                inner = it.lottie()
                if inner:
                    out.append({"ty": "gr", "it": [*inner, {"ty": "tr", **_tr(**it.tr)}]})
            else:
                out.append({"ty": "gr", "it": it})
        return out


class Layer(Group):
    def __init__(self, name, parent, tr, ip, op, null):
        super().__init__(tr)
        self.name, self.parent, self.ip, self.op, self.null, self.mask = name, parent, ip, op, null, None

    def clip(self, path):
        """Only what is inside the path shows (in this layer's own coordinates)."""
        self.mask = path
        return self


class Trophy:
    """`act`: a trophy drawn in two acts has two files of 180 frames each: "in", how it comes (once), and
    "calm", how it lives after that (round and round). None: one scene that is both."""

    def __init__(self, key, act=None):
        self.key, self.act, self.layers = key, act, []
        self.poster = 0     # the frame that stands for it while it rests
        self.fit = None     # (k, point): all of it drawn k times the size about the point

    @property
    def enters(self):
        return self.act == "in"

    def live(self, fn, wake=(64, 172)):
        """The calm motion (a function of the frame that closes its loop). While the trophy comes it is
        still asleep and wakes up by the end, so the two acts meet in the same picture at the same speed."""
        if not self.enters:
            return fn
        a, b = wake
        return lambda f: fn(f) * smooth((f - a) / (b - a))

    def layer(self, name, parent=None, pivot=(256, 256), d=(0, 0), r=0, s=(100, 100), o=100, ip=0, op=END, null=False):
        l = Layer(name, parent, dict(pivot=pivot, d=d, r=r, s=s, o=o), ip, op, null)
        self.layers.append(l)
        return l

    def null(self, name, parent=None, **kw):
        return self.layer(name, parent, null=True, **kw)

    def lottie(self):
        layers = self.layers
        if self.fit:
            k, point = self.fit
            whole = Layer("fit", None, dict(pivot=point, d=(0, 0), r=0, s=(100 * k, 100 * k), o=100), 0, END, True)
            layers = [whole, *layers]
        order = list(reversed(layers))
        ind = {id(l): i + 1 for i, l in enumerate(order)}
        out = []
        for l in order:
            d = {"ty": 3 if l.null else 4, "nm": l.name, "ind": ind[id(l)], "ip": l.ip, "op": l.op, "st": 0, "sr": 1,
                 "bm": 0, "ddd": 0, "ks": _tr(**l.tr)}
            parent = l.parent if l.parent is not None or not self.fit or l is whole else whole
            if parent is not None:
                d["parent"] = ind[id(parent)]
            if l.mask is not None:
                d["hasMask"] = True
                d["masksProperties"] = [{"inv": False, "mode": "a", "pt": _sh(l.mask)["ks"],
                                         "o": {"a": 0, "k": 100}, "x": {"a": 0, "k": 0}}]
            if not l.null:
                d["shapes"] = l.lottie()
            out.append(d)
        return {"v": "5.7.0", "fr": FPS, "ip": 0, "op": END, "w": SIZE, "h": SIZE, "nm": self.key, "ddd": 0,
                "markers": [{"cm": "poster", "tm": self.poster, "dr": 0}], "assets": [], "layers": out}

    def data(self):
        return json.dumps(self.lottie(), separators=(",", ":")).encode()

    def tgs(self):
        return gzip.compress(self.data(), 9, mtime=0)


# ---- materials -----------------------------------------------------------------------------------

class Mat:
    """How a thing is coloured: its outline, the bands of its face, its light and dark edges."""

    def __init__(self, line, fill, hi, lo, side=None, ramp=None):
        self.line, self.fill, self.hi, self.lo = line, fill, hi, lo
        self.side = side or [mix(c, lo, 0.55) for c in fill]
        self.ramp = ramp or [lo, *sorted(fill, key=lambda c: sum(rgb(c))), hi]
        self.dark = line[0]

    def shade(self, k):
        """A flat colour by how much light falls, 0..1."""
        k = clamp(k) * (len(self.ramp) - 1)
        i = min(int(k), len(self.ramp) - 2)
        return mix(self.ramp[i], self.ramp[i + 1], k - i)


GOLD = Mat(["#bd5908", "#ed9915", "#ffca37", "#c86408", "#8d340e"],
           ["#f2990c", "#ffdc51", "#ffab00", "#fffbd1", "#ffda36", "#f68205", "#ffe564", "#cb5709"],
           "#ffffd6", "#a85204", ["#b5640f", "#d9922e", "#c0741a", "#f2cf72", "#c27518", "#a2550b"],
           ["#8f4706", "#c27618", "#e09a33", "#f6c759", "#ffe68c", "#fffbd0"])
SILVER = Mat(["#506790", "#788db4", "#b3c9e6", "#6e82a9", "#343d65"],
             ["#92b6e1", "#f7ffff", "#a1b7df", "#ffffff", "#dceaff", "#8395bf", "#f1faff", "#7587ab"],
             "#ffffff", "#4a5878", ["#66748f", "#9aa7bd", "#7a88a3", "#d3dce8", "#7d8ba6", "#56647f"],
             ["#45526d", "#76849f", "#a3b0c5", "#ccd6e3", "#eef3f9", "#ffffff"])
BRONZE = Mat(["#974118", "#c75d25", "#e18a43", "#ae4d21", "#792516"],
             ["#e86a2a", "#ffb869", "#f28541", "#fff2c8", "#ffac67", "#cb4c21", "#ffb768", "#a83f22"],
             "#fff0df", "#6f2c0d", ["#83401a", "#ad6234", "#914a21", "#dba070", "#95502a", "#6f3213"],
             ["#642a0e", "#97501f", "#bf7440", "#dd9c67", "#f6c99c", "#fff0df"])
PLAT = Mat(["#3e5bba", "#5b87ea", "#8acaff", "#5550ba", "#352582"],
           ["#82c4ff", "#e3fcff", "#ad9bff", "#ffffff", "#88edff", "#9174f8", "#ecfaff", "#6453d4"],
           "#ffffff", "#4a5cc0", ["#6579cc", "#9db1f2", "#7f93e0", "#dbe6ff", "#8296e4", "#5a6dc2"],
           ["#4757ae", "#7a8ee0", "#a9bcfa", "#cfdcff", "#f0f5ff", "#ffffff"])


def enamel(c, gloss=1.0):
    """Paint, plastic, fabric: one colour, lit from above."""
    L, a, b = _oklab(c)
    # Warm colours turn towards red in shadow, greens and blues towards indigo.
    turn = 11 if 120 < math.degrees(math.atan2(b, a)) % 360 < 278 else -11
    line = tone(c, min(0.45 - L, -0.145), 0.95, turn)
    up, down = tone(c, 0.155 * gloss, 0.87, -turn), tone(c, -0.135, 1.12, turn)
    return Mat([line, mix(line, c, 0.28), line], [up, c, down], tone(c, 0.30 * gloss, 0.5, 8), tone(c, -0.22, 1.0, -8),
               [tone(c, -0.08), tone(c, -0.18, 1, -6)],
               [tone(c, -0.26, 1, -8), tone(c, -0.12, 1, -4), c, tone(c, 0.12, 0.9, 5), tone(c, 0.26, 0.5, 8)])


def diag(box, ang=58.0, over=0.0):
    """The ends of a gradient line across the box at an angle (0: to the right, 90: down)."""
    x0, y0, x1, y1 = box
    cx, cy, k, s = (x0 + x1) / 2, (y0 + y1) / 2, math.cos(math.radians(ang)), math.sin(math.radians(ang))
    h = (abs(k) * (x1 - x0) + abs(s) * (y1 - y0)) / 2 + over
    return (cx - k * h, cy - s * h), (cx + k * h, cy + s * h)


def body(g, path, mat, ang=58.0, w=8, inset=None, edge=5.0, hi=0.95, lo=0.55, line=True, sheen=None, box=None,
         fill=None):
    """A solid part: banded face, light upper edge, dark lower edge, a sheen on time, the outline."""
    first = path[0] if isinstance(path, (list, tuple)) else path
    paths = list(path) if isinstance(path, (list, tuple)) else [path]
    if box is None:
        boxes = [p.bbox() for p in paths]
        box = (min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes))
    a, b = diag(box, ang)
    bands = fill or mat.fill
    # Broad planes of colour, a break in the light and a reflected lower edge.
    # Keep narrow parts and hand-painted faces clean.
    if fill is None and len(bands) == 3 and min(box[2] - box[0], box[3] - box[1]) >= 64:
        top, mid, base = bands
        bands = [(0, top), (0.32, mix(mid, top, 0.34)), (0.33, mid),
                 (0.67, mix(mid, base, 0.29)), (0.69, mix(mid, base, 0.57)),
                 (0.88, base), (1, mix(base, mat.hi, 0.30))]
    g.fill(path, lin(a, b, *bands))
    gap = (w / 2 + edge / 2 - 0.5) if inset is None else inset
    if len(paths) == 1 and (hi or lo):
        rim = first.inset(gap)
        if lo:
            g.stroke(rim, lin(b, a, (0, mat.lo, lo), (0.28, mat.lo, lo * 0.6), (0.6, mat.lo, 0)), edge)
        if hi:
            g.stroke(rim, lin(a, b, (0, mat.hi, hi), (0.3, mat.hi, hi * 0.75), (0.62, mat.hi, 0)), edge)
    if sheen:
        shine(g, path, box, *sheen)
    if line:
        outline(g, path, mat, w, box, ang)
    return g


def outline(g, path, mat, w=8, box=None, ang=58.0):
    if box is None:
        box = (path[0] if isinstance(path, (list, tuple)) else path).bbox()
    g.stroke(path, lin(*diag(box, ang), *mat.line), w)


def shine(g, path, box, t0, t1, power=0.85, ang=32.0, width=0.5):
    """A band of light that crosses the face between two frames."""
    a, b = diag(box, ang)
    dx, dy = b[0] - a[0], b[1] - a[1]
    at = (lambda k: (a[0] + dx * k, a[1] + dy * k))
    # A narrow, fully white reflection can blink on and off in one frame at card size.
    # Let the light cover a wider area, with a soft shoulder and no hard white centre.
    width = max(width, 0.62)
    power *= 0.66
    def keys(k0, k1):
        return K((t0, at(k0), "soft"), (t1, at(k1)))
    g.fill(path, Grad(1, keys(-width - 0.05, 1.05), keys(-0.05, 1.05 + width),
                      [(0, "#c2e6ff", 0), (0.25, "#dbf5ff", power * 0.12),
                       (0.36, "#edfbff", power * 0.29), (0.44, "#ffffff", power * 0.93),
                       (0.52, "#fffcef", power), (0.66, "#fff3df", power * 0.23),
                       (1, "#ffeddf", 0)]))


def glow(g, c, r, colour, o=0.6, opacity=100):
    """Light that dies away like light: no disc with an edge round the thing, on dark or on white."""
    g.fill(ell(*c, r), rad(c, r, *[(q, colour, o * k) for q, k in
                                   ((0, 1), (0.18, 0.80), (0.36, 0.47), (0.54, 0.21), (0.74, 0.06), (1, 0))]), o=opacity)


def gloss(g, path, o=0.75, colour="#ffffff"):
    """A soft spot of light on something smooth."""
    g.fill(path, colour, o=o * 100)


# ---- sparks --------------------------------------------------------------------------------------

def spark_path(r, thin=0.16):
    pts = []
    for i in range(8):
        a, q = TAU * i / 8 - math.pi / 2, r if i % 2 == 0 else r * thin
        pts.append((q * math.cos(a), q * math.sin(a)))
    out = []
    for i, (x, y) in enumerate(pts):
        if i % 2 == 0:
            out.append((x, y, x * 0.55, y * 0.55, x * 0.55, y * 0.55))
        else:
            out.append((x, y, x, y, x, y))
    return Path(out)


def spark(t, x, y, t0, size=34, dur=46, turn=110, drift=(0, -10), colour="#ffffff", parent=None, tint=None):
    """A glint: it opens, turns and closes between t0 and t0 + dur."""
    t1 = min(t0 + dur, END)
    mid = t0 + (t1 - t0) * 0.4
    l = t.layer("spark", parent, pivot=(0, 0), ip=t0, op=t1,
                d=K((t0, (x, y), "soft"), (t1, (x + drift[0], y + drift[1]))),
                r=K((t0, 0, "soft"), (t1, turn)),
                s=K((t0, (0, 0), "soft"), (mid, (100, 100), "soft"), (t1, (0, 0))))
    glow(l, (0, 0), size * 1.12, tint or "#fff2dc", 0.57)
    l.fill(spark_path(size, 0.115), colour)
    if size >= 32:
        l.group(r=45).fill(spark_path(size * 0.56, 0.10), colour, o=78)
        l.fill(ell(0, 0, size * 0.105), "#ffffff")
    return l


def mote(t, pts, t0, t1, r=6, colour="#ffffff", parent=None, o=100, shape=None):
    """A small thing flying along points, fading at both ends."""
    n = len(pts) - 1
    keys = [(round(lerp(t0, t1, i / n)), p, "lin" if 0 < i < n - 1 else "soft") for i, p in enumerate(pts)]
    l = t.layer("mote", parent, pivot=(0, 0), ip=t0, op=t1, d=K(*keys),
                s=K((t0, (0, 0), "out"), (round(lerp(t0, t1, 0.25)), (100, 100), "soft"), (t1, (0, 0))), o=o)
    if shape:
        shape(l)
    else:
        glow(l, (0, 0), r * 2.6, colour, 0.55)
        l.fill(ell(0, 0, r), colour)
    return l


# ---- turning solids ------------------------------------------------------------------------------

class View:
    """A solid turned by yaw and pitch (degrees) and seen from the front; y goes down, z to the eye."""

    def __init__(self, yaw=0.0, pitch=0.0, roll=0.0, c=(256, 256), k=1.0, far=0.0):
        self.y, self.p, self.r = (math.radians(v) for v in (yaw, pitch, roll))
        self.c, self.k, self.far = c, k, far

    def turn(self, x, y, z):
        cy, sy, cp, sp, cr, sr = (f(v) for v in (self.y, self.p, self.r) for f in (math.cos, math.sin))
        x, y = x * cr - y * sr, x * sr + y * cr
        x, z = x * cy + z * sy, -x * sy + z * cy
        y, z = y * cp + z * sp, -y * sp + z * cp
        return x, y, z

    def at(self, x, y, z=0.0):
        x, y, z = self.turn(x, y, z)
        k = self.k * (self.far / (self.far - z) if self.far else 1)
        return self.c[0] + x * k, self.c[1] + y * k

    def flat(self, path, z=0.0):
        """A path drawn on the solid's front (its own coordinates from the centre), seen turned."""
        return path.map(lambda x, y: self.at(x, y, z))


LIGHT = (-0.46, -0.66, 0.60)


def lit(n):
    return clamp(0.5 + 0.5 * sum(a * b for a, b in zip(n, LIGHT)) / (math.hypot(*n) or 1))


def normal(a, b, c):
    u, v = [b[i] - a[i] for i in range(3)], [c[i] - a[i] for i in range(3)]
    return (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])


def solid(g, faces, view, mat, w=15, edge=3.0, step=6, paint=None, alpha=100, line=None, edge_o=70, gain=1.0):
    """A convex solid of flat faces. `faces`: lists of (x, y, z), in order round the outside;
    `view(frame)` gives the View. Every face takes its light as it turns; the ones behind hide."""
    def seen(f):
        def at(t):
            v = view(t)
            q = [v.turn(*p) for p in f]
            n = normal(q[0], q[1], q[2])
            return v, n
        return at

    back, front = g.group(), g.group()
    out = []
    for i, f in enumerate(faces):
        s = seen(f)

        def path(t, f=f, s=s):
            v, n = s(t)
            pts = [v.at(*p) for p in f]
            if n[2] <= 0:
                cx, cy = sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts)
                pts = [(cx, cy)] * len(pts)
            return Path([(x, y) * 3 for x, y in pts])

        shows = B(lambda t, s=s: 100 if s(t)[1][2] > 0 else 0, step)
        m = paint(i) if paint else mat
        colour = B(lambda t, s=s, m=m: m.shade(0.5 + (lit(s(t)[1]) - 0.5) * gain), step)
        p = Morph(path, step)
        back.group(o=shows).stroke(p, line or mat.dark, w)
        h = front.group(o=shows)
        h.fill(p, colour, o=alpha)
        if edge:
            h.stroke(p, m.hi, edge, o=edge_o)
        out.append((p, h))
    return out
