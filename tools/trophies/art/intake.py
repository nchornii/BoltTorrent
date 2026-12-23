"""Intake: the first download, 10 and 100 of them, 100 GB and 1 TB taken in."""
from art import trophy
from space import *  # noqa: F403

BLUE = enamel("#2f8cff")
CARD = enamel("#6551db")


def arrow_down(cx, cy, k=1.0, r=10):
    p = [(-30, -92), (30, -92), (30, -8), (72, -8), (0, 78), (-72, -8), (-30, -8)]
    return poly(*[(cx + x * k, cy + y * k) for x, y in p], r=r * k)


def cube(g, cx, cy, s, mat, edge=3, w=9):
    """A small block of data seen from a corner."""
    h = s * 0.56
    top = poly((cx, cy - s), (cx + s, cy - s + h), (cx, cy - s + 2 * h), (cx - s, cy - s + h), r=2)
    left = poly((cx - s, cy - s + h), (cx, cy - s + 2 * h), (cx, cy + s * 0.94 + h * 0.2), (cx - s, cy + s * 0.94 - h * 0.8), r=2)
    right = left.mirror(cx)
    g.stroke([top, left, right], mat.dark, w * 2 - 2)
    g.fill(left, lin((cx - s, cy), (cx, cy + s), mat.fill[0], mat.fill[1]))
    g.fill(right, lin((cx, cy), (cx + s, cy + s), mat.fill[-1], mix(mat.fill[-1], mat.dark, 0.35)))
    g.fill(top, lin((cx - s, cy - s), (cx + s, cy), mat.hi, mat.fill[0]))
    g.stroke(poly((cx - s, cy - s + h), (cx, cy - s + 2 * h), (cx + s, cy - s + h), closed=False), mat.hi, edge, o=85)
    g.stroke(poly((cx, cy - s + 2 * h), (cx, cy + s * 0.9), closed=False), mat.hi, edge, o=60)


def firm(*pts, closed=True):
    """`poly` for something that moves: a corner (x, y, cut) always gives two vertices, even while it is
    pressed flat, so that a Morph keeps its count."""
    out, n = [], len(pts)
    for i, p in enumerate(pts):
        x, y = p[:2]
        if len(p) < 3:
            out.append((x, y) * 3)
            continue
        ends = []
        for q in (pts[(i - 1) % n], pts[(i + 1) % n]):
            l = math.dist((x, y), q[:2]) or 1.0
            k = min(p[2], l * 0.5) / l
            ends.append((x + (q[0] - x) * k, y + (q[1] - y) * k))
        (ax, ay), (bx, by) = ends
        out.append((ax, ay, ax, ay, lerp(ax, x, 0.55), lerp(ay, y, 0.55)))
        out.append((bx, by, lerp(bx, x, 0.55), lerp(by, y, 0.55), bx, by))
    return Path(out, closed)


def toss(t, parent, items, t0, draw, floor=430, stagger=0.7):
    """Things thrown up out of an opening that fall back under their own weight and are gone before they land.
    items: (x, y, how far aside it goes, how high, size, turn) each; the frames follow from the height."""
    for i, (x, y, dx, high, k, turn) in enumerate(items):
        b = t0 + round(stagger * ((i * 3) % len(items)))
        up = 4.0 * math.sqrt(high) * 0.40                   # to the top of the arc
        life = min(round(up * (1 + math.sqrt((high + floor - y) / high))), END - b)

        def at(f, x=x, y=y, dx=dx, high=high, b=b, up=up, life=life):
            q = (f - b) / up
            return x + dx * (f - b) / life, y - high * (1 - (1 - q) ** 2)
        l = t.layer("bit", parent, pivot=(0, 0), ip=b, op=b + life, d=B(at, 3, b, b + life),
                    r=K((b, 0, "lin"), (b + life, turn)),
                    s=K((b, (30 * k, 30 * k), "out"), (b + 7, (100 * k, 100 * k), "hold"), (b + life - 13, (100 * k, 100 * k), "in"), (b + life, (0, 0))))
        draw(l, i)


@trophy("first_download", fit=(0.97, (256, 486)), acts=True)
def first_download(t):
    """A closed box lands, its flaps fall open one after another, and the arrow drops in, dips and stays hovering over it."""
    A, H = 116, 140                         # half its side, its height
    down = 34
    yaw = add(come(t, (0, 26, "out"), (down, -45), (56, -34), (76, -39), (94, -38), (END, -38)), t.live(sway(10)))
    pitch = come(t, (0, 44), (14, 40), (down, 20), (50, 24), (66, 22), (END, 22))
    up = come(t, (0, 6, "out"), (18, -34, "in"), (down, 0), (END, 0))
    size = come(t, (0, 0.0, "out"), (18, 0.84), (down, 1), (END, 1))
    land = come(t, (0, 0), (down - 6, -0.04), (down, -0.05, "out"), (down + 5, 0.08), (down + 17, -0.03), (down + 30, 0.012), (down + 44, 0), (END, 0))
    keys = Glide([*range(0, 64, 4), 64, 72, 82, 94, 110, 128, 146, 163], yaw, 40) if t.enters else swing()
    flips = sorted({*range(38, 92, 3), 92, 100, 112, *keys}) if t.enters else keys
    shadow_of(t, 466, 168, height=lambda f: up(f) - 150 * (1 - size(f)))
    root = pose(t, "box", None, (CX, 470), d=lambda f: (0, up(f)), k=size, squash=land)

    def view(f):
        return View(yaw(f), pitch(f), c=(CX, 412))

    def at(f, x, y, z):
        return view(f).at(x, y, z)
    rim = {"L": (-A, -H, A), "C": (A, -H, A), "R": (A, -H, -A), "K": (-A, -H, -A)}

    def inner(f, part):
        """The hole and, in it, the far walls to the right and to the left of the farthest corner."""
        l, c, r, k = (at(f, *rim[q]) for q in "LCRK")
        if part == "all":
            return poly(l, k, r, c)
        a, b = (l, c) if k[0] < c[0] else (c, r)
        p = (k[0], lerp(a[1], b[1], (k[0] - a[0]) / (b[0] - a[0])))
        return poly(k, r, c if c[0] > k[0] else p, p)
    back = t.layer("back", root)
    hole = Morph(lambda f: inner(f, "all"), keys)
    back.paint(hole, (CARD.dark, 100, 15), lin((CX, 220), (CX, 350), "#1c1056", "#41328e", "#3a86d0"))
    back.fill(Morph(lambda f: inner(f, "right"), keys), lin((CX, 220), (CX, 350), "#120940", "#2c1f73", "#2a6dbb"))
    glad = add(come(t, (0, 0.0), (84, 0.0, "out"), (96, 1.5), (124, 1), (END, 1)), t.live(sway(0.16, 2)))
    glow(back, (CX, 296), 150, "#6fe0ff", 0.8, opacity=B(lambda f: 52 * glad(f), 4 if t.enters else swing(2)))

    # ---- four flaps on the four edges of the rim: 0 lies shut, 90 stands up, 180 lies open
    edges = {"left": ("K", "L", (-1, 0)), "back": ("R", "K", (0, -1)), "front": ("L", "C", (0, 1)), "right": ("C", "R", (1, 0))}
    rest = {"left": (126, 58), "back": (122, 52), "front": (184, 47), "right": (180, 42)}
    long = {"left": 112, "back": 112, "front": 92, "right": 92}

    def turn(name):
        a, t0 = rest[name]
        breath = t.live(sway(2.6, 1, {"left": 0.1, "back": 0.3, "front": 0.0, "right": 0.22}[name]))
        return add(come(t, (0, 2), (t0, 2, "io"), (t0 + 15, a + 13), (t0 + 26, a - 7), (t0 + 38, a + 3), (t0 + 52, a), (END, a)), breath)

    def flap(g, name):
        a, b, n = edges[name]
        a, b, q, L = rim[a], rim[b], turn(name), long[name]

        def corners(f):
            c, s = -math.cos(math.radians(q(f))), -math.sin(math.radians(q(f)))
            tip = [[p[d] * 0.93 + v for d, v in enumerate((n[0] * c * L, s * L - 0.07 * H, n[1] * c * L))] for p in (b, a)]
            return [a, b, *tip]

        def look(f):
            v = view(f)
            m = normal(*[v.turn(*p) for p in corners(f)[:3]])
            return m if m[2] > 0 else [-i for i in m], m[2] > 0

        def path(f):
            p = [at(f, *c) for c in corners(f)]
            return firm(p[0], p[1], (*p[2], 15), (*p[3], 15))
        m = Morph(path, flips)
        h = g.group()
        # Light on the outside of the box, a shade deeper on the inside.
        sides = {s for s in (look(f)[1] for f in range(0, END + 1, 2))}
        h.stroke(m, CARD.dark, 15)
        x0, y0, x1, y1 = m.bbox()
        for s in sides:
            colour = B(lambda f, s=s: CARD.shade((0.80 if s else 0.56) * lit(look(f)[0]) + 0.05), flips)
            o = 100 if len(sides) == 1 else B(lambda f, s=s: 100 if look(f)[1] == s else 0, 1)
            h.group(o=o).fill(m, colour)
        h.fill(m, lin((x0, y0), (x1, y1), (0, "#e6d8ff", 0.26), (0.5, "#ffffff", 0.02), (1, "#26105c", 0.34)))
        h.stroke(m.inset(7), lin((x0, y0), (x1, y1), (0, "#fff0d2", 0.95), (1, "#fff0d2", 0.2)), 4)
    flap(back, "back")
    flap(back, "left")

    # ---- the arrow: a thick plate that turns over the opening
    dive = 62
    high = add(come(t, (0, 26), (dive - 6, 26, "out"), (dive + 10, -8, "io"), (dive + 27, 74, "out"), (dive + 44, -14), (dive + 60, 6), (dive + 76, 0), (END, 0)), t.live(sway(7, 1, 0.25)))
    near = come(t, (0, 0.0), (dive - 6, 0.0, "out"), (dive + 9, 1.05), (dive + 18, 1), (END, 1))
    thin = come(t, (0, 0), (dive + 10, 0.03), (dive + 20, -0.08), (dive + 28, 0.07), (dive + 42, -0.04), (dive + 58, 0), (END, 0))
    whirl = add(come(t, (0, -430), (dive - 6, -430, "out"), (dive + 74, 0), (END, 0)), t.live(sway(27, 1, 0.12)))
    glass = Mat(["#07619f", "#0b86c9", "#07619f"], ["#dcffff", "#55edff", "#009fe6"], "#ffffff", "#0a57a8", side=["#0a6db4", "#0fa3dc", "#0a5fa6"])
    arrow = t.layer("arrow", root, pivot=(CX, 132), d=B(lambda f: (0, high(f)), 3 if t.enters else swing()), s=B(lambda f: (100 * near(f) * (1 + thin(f)), 100 * near(f) / (1 + thin(f))), 3))
    a_keys = late(Glide([*range(56, 100, 4), *range(100, 140, 8), 140, 152, 166], whirl, 90), 56, 100, 4) if t.enters else swing()
    seen = (lambda f: View(whirl(f), 10, c=(CX, 132)))
    a = arrow_down(0, 0, 1.0)
    lay = slab3(arrow, a, 36, seen, glass, step=a_keys, n=5)
    # It has two faces; the one that looks at the eye is drawn.
    for z in (18, -18):
        o = B(lambda f, z=z: 100 if (cos(whirl(f)) > 0) == (z > 0) else 0, 1)
        if all(o.fn(f) == 0 for f in range(56 if t.enters else 0, END + 1)):
            continue
        g = arrow.group(o=o)
        p = lay(a, z)[0]
        g.paint(p, lin((205, 40), (300, 215), "#dcffff", "#55edff", "#009fe6", "#3055e9"), ("#0b86c9", 100, 4))
        g.stroke(lay(a.inset(7), z)[0], lin((200, 40), (300, 215), (0, "#ffffff", 1), (0.5, "#ffffff", 0.3), (1, "#ffffff", 0.05)), 5)
        g.fill(lay(poly((-59, -2), (4, -2), (0, 62)), z)[0], "#ffffff", o=30)
        g.stroke(lay(poly((-16, -76), (-16, -10), closed=False), z)[0], "#ffffff", 8, o=85)

    # ---- the near walls, each with a seal in its plane
    front = t.layer("front", root)
    walls = {"front": [rim["L"], rim["C"], (A * 0.94, 0, A * 0.94), (-A * 0.94, 0, A * 0.94)], "right": [rim["C"], rim["R"], (A * 0.94, 0, -A * 0.94), (A * 0.94, 0, A * 0.94)]}
    paths = {k: Morph(lambda f, w=w: poly(*[at(f, *p) for p in w]), keys) for k, w in walls.items()}
    for p in paths.values():
        front.stroke(p, CARD.dark, 15)
    for k, w in walls.items():
        p = paths[k]
        x0, y0, x1, y1 = p.bbox()
        front.fill(p, B(lambda f, w=w: CARD.shade(0.10 + 0.72 * lit(normal(*[view(f).turn(*q) for q in w[:3]]))), keys))
        front.fill(p, lin((x0, y0), (x1, y1), (0, "#e0ccff", 0.36), (0.45, "#ffffff", 0.03), (1, "#1c0c50", 0.45)))
        lay_ = plane(w, view, keys)
        g = front.group()
        badge = lay_(ell(0, 28, 34))
        g.stroke(badge.move(1, 3), "#210f58", 16, o=73)
        g.paint(badge, (GOLD.dark, 100, 12), ("#ffe69c", 100, 6), rad((CX - 76 if k == "front" else CX + 82, 390), 62, "#a385ff", "#562dd5", "#391585"))
        g.fill(lay_(arrow_down(0, 29, 0.3, 8) if k == "right" else star(0, 28, 26, 13, round_out=4)), "#fff5b4")
    front.stroke(Morph(lambda f: poly(at(f, A * 0.995, -H + 12, A * 0.995), at(f, A * 0.94, -5, A * 0.94), closed=False), keys), "#ffdcaa", 4, o=60)
    lids = t.layer("lids", root)
    flap(lids, "right")
    flap(lids, "front")
    if t.enters:
        # A few blocks jump as it dives in, and fall back.
        mats = [enamel(c) for c in ("#ffb825", "#29dfea", "#ff5785", "#5fd64a")]
        toss(t, root, ((214, 300, -52, 92, 0.82, -200), (300, 300, 50, 104, 0.9, 220), (246, 296, -18, 66, 0.72, 160), (276, 296, 70, 60, 0.7, -180)), dive + 27,
             lambda g, i: cube(g, 0, 0, 24, mats[i], w=6), floor=310, stagger=1.0)
        t.layers.remove(front)
        t.layers.remove(lids)
        t.layers += [front, lids]
        spark(t, 226, 76, 128, 38, parent=root, dur=40)
    else:
        spark(t, 226, 76, 24, 38, parent=root, dur=40)
        spark(t, 412, 268, 108, 32, parent=root, dur=40)


def _rail(a, b):
    """A straight side with handles of its own, so that it can bend."""
    return Path([(*a, *a, lerp(a[0], b[0], 1 / 3), lerp(a[1], b[1], 1 / 3)), (*b, lerp(a[0], b[0], 2 / 3), lerp(a[1], b[1], 2 / 3), *b)], False)


def horseshoe(cx, cy, r, w, leg):
    """The outline of a U of width w open at the top: its arms, then the bend."""
    o, i, y = r + w / 2, r - w / 2, cy - leg
    return join(_rail((cx - i, y), (cx - i, cy)), arc(cx, cy, i, i, 180, 0, 3), _rail((cx + i, cy), (cx + i, y)),
                _rail((cx + o, y), (cx + o, cy)), arc(cx, cy, o, o, 0, 180, 3), _rail((cx - o, cy), (cx - o, y)))


class Horseshoe:
    """A horseshoe magnet as a solid: a thick U that stands on its bend, turned by `yaw(f)` and seen from `pitch(f)` above.
    Its own points are (x to the right, y down, z to the eye) from the middle of the bend; `at` puts them on the canvas.
    `side`: 1 if it is always its right side that is seen (yaw below 0), -1 the left one, 0 both in turn."""

    def __init__(self, yaw, pitch, step, r=106, w=80, leg=96, deep=72, foot=468, side=1):
        self.yaw, self.pitch, self.step, self.r, self.w, self.leg, self.deep, self.foot, self.side = yaw, pitch, step, r, w, leg, deep, foot, side
        self.top = -leg - 50            # the upper side of the poles

    # -- where things are
    def view(self, f, c=None):
        """The View of the whole magnet, or of something whose middle is the point c of it."""
        v = View(self.yaw(f), self.pitch(f), c=(CX, self.foot - (self.r + self.w / 2) * cos(self.pitch(f))))
        return v if c is None else View(self.yaw(f), self.pitch(f), c=v.at(*c))

    def at(self, f, x, y, z=0.0):
        return self.view(f).at(x, y, z)

    def on(self, path, z=None, step=None):
        """A flat drawing on its front (or on the plane z)."""
        z = self.deep / 2 if z is None else z
        if isinstance(path, (list, tuple)):
            return [self.on(p, z, step) for p in path]
        return Morph(lambda f: path.map(lambda x, y, v=self.view(f): v.at(x, y, z)), step or self.step)

    def shows(self, way):
        """The opacity of a side that looks to the right (1) or to the left (-1)."""
        return 100 if self.side == way else 0 if self.side else B(lambda f: 100 if sin(self.yaw(f)) * way < 0 else 0, 1)

    # -- the iron
    def light(self, mat, n):
        """The colour of a side that looks along n, as it is lit at rest."""
        return mat.shade(0.42 + (lit(View(self.yaw(END), self.pitch(END)).turn(*n)) - 0.5) * 1.15)

    def strip(self, g, mat, path, ks, way=0, up=lambda k: 0.0):
        """A piece of the side: `path` swept from the front to the back. ks: (x, y, the way it looks there) along the part that
        is seen. The light changes along the piece and is the same across it."""
        if way and self.shows(way) == 0:
            return
        z = self.deep / 2
        p = Morph(lambda f: join(*[q.map(lambda x, y, v=self.view(f), z=z_: v.at(x, y, z)) for q, z_ in ((path, z), (path.reverse(), -z))]), self.step)
        turn = self.yaw(END) or -way * 10
        v = View(turn, self.pitch(END), c=self.view(END).c)
        (x0, y0), (x1, y1) = v.at(0, 0, z), v.at(0, 0, -z)
        l = math.hypot(x1 - x0, y1 - y0)
        d = (y0 - y1) / l, (x1 - x0) / l
        us = [sum(a * b for a, b in zip(v.at(x, y, z), d)) for x, y, _ in ks]
        # The light falls on a side as it looks to the eye at rest.
        stops = [((u - us[0]) / (us[-1] - us[0]), mat.shade(0.42 + (lit(v.turn(*n, 0)) - 0.5) * 1.15 + up(i / (len(ks) - 1)))) for i, (u, (_, _, n)) in enumerate(zip(us, ks))]
        o = v.at(*ks[0][:2], z)
        g.group(o=self.shows(way) if way else 100).fill(p, lin(o, (o[0] + d[0] * (us[-1] - us[0]), o[1] + d[1] * (us[-1] - us[0])), *stops))

    def body(self, g, mat, glints=(), ends=False, above=False):
        """The U itself. `ends`: the arms are seen without their poles. `above`: it is seen from high above on its way in,
        so the inner side of the bend lies over the outer one; else it turns far aside, and it is the other way round."""
        r, w, leg, z = self.r, self.w, self.leg, self.deep / 2
        ri, ro = r - w / 2, r + w / 2
        u = horseshoe(0, 0, r, w, leg)
        face = self.on(u)
        tops = [Morph(lambda f, x=x: Path([(*self.at(f, x + i * w / 2, -leg, k * z),) * 3 for i, k in ((-1, 1), (1, 1), (1, -1), (-1, -1))]), self.step) for x in (-r, r)] if ends else []
        g.stroke([self.on(u, k * z) for k in (-1, -0.5, 0, 0.5, 1)] + tops, mat.dark, 15)
        x, y = View(self.yaw(END), self.pitch(END)).turn(0, 0, -1)[:2]
        turn = math.degrees(math.atan2(x, -y))          # where the round sides pass out of sight

        def arm(x, way):
            self.strip(g, mat, _rail((x, -leg), (x, 0)), [(x, y, (way, 0)) for y in (-leg, -leg * 0.4, 0)], way, lambda k: 0.12 * (1 - k))

        def bend(R, a0, a1, out, way=0):
            seen = [lerp(a0, a1, i / 6) for i in range(7)]
            self.strip(g, mat, arc(0, 0, R, R, 0, 180, 4) if out < 0 else arc(0, 0, R, R, 0 if way > 0 else 180, 90, 3), [(R * cos(a), R * sin(a), (out * cos(a), out * sin(a))) for a in seen], way)
        def outside():
            arm(ro, 1)
            arm(-ro, -1)
            bend(ro, 0, turn if turn > 5 else 35, 1, 1)
            bend(ro, 180, turn + 180 if turn < -5 else 145, 1, -1)
        if above:
            outside()
        arm(-ri, 1)
        arm(ri, -1)
        bend(ri, min(180, turn + 180), max(0, turn), -1)
        if not above:
            outside()
        box_ = face.bbox()
        a, b = diag(box_, 62)
        g.paint(face, lin(a, b, *mat.fill))
        g.paint(self.on(u.inset(6)), (lin(b, a, (0, mat.lo, 0.6), (0.28, mat.lo, 0.35), (0.6, mat.lo, 0)), 100, 6), (lin(a, b, (0, mat.hi, 0.95), (0.35, mat.hi, 0.75), (0.7, mat.hi, 0)), 100, 6))
        for R, a0, a1, o in ((r + 10, 26, 72, 42), (r - 8, 116, 172, 60)):
            g.stroke(self.on(arc(0, 0, R, R, a0, a1, 3)), mat.hi, 8, o=o)
        if ends:
            # The bare ends of the arms, before the poles are on.
            for p in tops:
                g.paint(p, (mat.dark, 100, 5), self.light(mat, (0, -1, 0)))
        for t0, t1 in glints:
            shine(g, face, box_, t0, t1, 0.55)
        return face

    def pull(self, t, parent, colour, o):
        """The light at the poles when they pull. `o(f)`: how strong it is, 0 to 1."""
        l = t.layer("pull", parent)
        for s in (-1, 1):
            x, y = self.at(END, s * self.r, self.top + 8)
            glow(l.group(pivot=(x, y), d=B(lambda f, s=s, p=(x, y): tuple(a - b for a, b in zip(self.at(f, s * self.r, self.top + 8), p)), self.step)), (x, y), 92, colour, 0.75,
                 opacity=B(lambda f: 100 * o(f), 4 if t.enters else swing(2)))

    def cap(self, g, s, tip, over=5):
        """A pole on the arm s (-1: the left one), with its sign."""
        x, a = s * self.r, self.w / 2 + over
        b = (x - a, self.top, -self.deep / 2 - over, x + a, -self.leg + 22, self.deep / 2 + over)
        lay = brick(g, self.view, b, tip, self.step, self.side, gloss_=0.3)
        y = (b[1] + b[4]) / 2
        sign = [poly((x - 17, y), (x + 17, y), closed=False)] + ([poly((x, y - 17), (x, y + 17), closed=False)] if s < 0 else [])
        g.paint(lay(sign), (tip.dark, 100, 19), ("#ffffff", 100, 9))

    def turn_of(self, g, wire, hot=None, behind=False, thick=20.0, over=4.0):
        """One turn of a coil round an arm, drawn about (0, 0): a round wire laid over the front and the side that is seen, or
        `behind`: over the other two. `hot`: how much it glows, an opacity."""
        a, d, k = self.w / 2 + over, self.deep / 2 + over, thick / 20
        X, O = self.side * a, -self.side * a
        pts = ((O, d - 6), (O, -d), (X, -d), (X, -d + 6)) if behind else ((O, d), (X, d), (X, -d))
        p = Morph(lambda f: Path([(*q,) * 3 for q in (View(self.yaw(f), self.pitch(f), c=(0, 0)).at(x, 0, z) for x, z in pts)], False), self.step)
        dark, low, mid, high_, white = wire if not behind else [mix(c, wire[0], 0.45) for c in wire]
        g.stroke(p, dark, thick + 9)
        g.stroke(p, low, thick)
        for i, (c, w, y) in enumerate(((mid, 13, -1.6), (high_, 6.5, -4), (white, 2.6, -5.4))):
            h = g.group(d=(0, y * k))
            h.stroke(p, c, w * k)
            if hot and i < 2:
                h.stroke(p, ("#ffb52e", "#fff0a0")[i], (15, 9)[i] * k, o=hot)

    def plate(self, g, mat, label, colour, size, half=None):
        """The number on the bend: a raised plate, enamel in metal."""
        y, half, z = self.r - 5, half or 36 + 16 * len(label), self.deep / 2
        p = rrect(-half, y - 33, 2 * half, 66, 27)
        g.stroke([self.on(p, z), self.on(p, z + 10)], mat.dark, 12)
        g.fill([self.on(p, z), self.on(p, z + 5)], mix(mat.fill[-1], mat.dark, 0.35))
        top = self.on(p, z + 10)
        g.paint(top, lin(*diag(top.bbox(), 62), *mat.fill))
        g.stroke(self.on(p.inset(3.5), z + 10), mat.hi, 2.6, o=85)
        x0, y0, x1, y1 = top.bbox()
        g.paint(self.on(p.inset(9), z + 10), (mat.line[1], 100, 5), lin((CX, y0), (CX, y1), tone(colour, -0.08), colour, tone(colour, 0.08)))
        ls = self.on(text(label, FONT, size, 0, y, -1), z + 12)
        g.paint(ls, (mix(mat.dark, "#000000", 0.16), 100, 9), lin((x0 + 14, y0 + 8), (x1 - 14, y1 - 8), *[mix(c, mat.hi, 0.42) for c in mat.fill]), (mat.hi, 75, 2.2))


def brick(g, view, b, mat, step=9, side=1, w=15, gloss_=0.0, edge=3.0, front=None):
    """A box of which the front, the top and one side are seen all the time: six corners for its outline and three faces,
    lighter than `solid3`. `side` 0: any side, then it is `solid3`. Returns lay(path): a drawing in x, y on its front."""
    x0, y0, z0, x1, y1, z1 = b

    def quad(*pts, stp=step):
        return Morph(lambda f: Path([(*q,) * 3 for q in (view(f).at(*p) for p in pts)]), stp)

    def lay(path, z=z1):
        if isinstance(path, (list, tuple)):
            return [lay(p, z) for p in path]
        return Morph(lambda f: path.map(lambda x, y, v=view(f): v.at(x, y, z)), step)
    if not side:
        solid3(g, box(*b), view, mat, w=w, step=step, gain=1.1, level=0.46, edge=edge, gloss_=gloss_)
        return lay
    X, O = (x1, x0) if side > 0 else (x0, x1)
    g.stroke(quad((O, y0, z0), (X, y0, z0), (X, y1, z0), (X, y1, z1), (O, y1, z1), (O, y0, z1)), mat.dark, w)
    f0 = quad((O, y0, z1), (X, y0, z1), (X, y1, z1), (O, y1, z1))
    s0 = quad((X, y0, z1), (X, y0, z0), (X, y1, z0), (X, y1, z1))
    t0 = quad((O, y0, z1), (X, y0, z1), (X, y0, z0), (O, y0, z0))
    fa, fb = f0.bbox()[:2], f0.bbox()[2:]
    sa, sb = s0.bbox()[:2], s0.bbox()[2:]
    ta, tb = t0.bbox()[:2], t0.bbox()[2:]
    if side > 0:
        g.paint(s0, lin(sa, sb, mat.fill[-1], mix(mat.fill[-1], mat.dark, 0.4)), (mat.hi, 35, edge * 0.8))
        g.paint(f0, lin(fa, fb, *(front or (mat.fill[0], mat.fill[1], mix(mat.fill[1], mat.fill[-1], 0.55)))), (mat.hi, 70, edge))
    else:
        g.paint(s0, lin(sa, sb, mix(mat.fill[0], mat.hi, 0.25), mat.fill[1]), (mat.hi, 60, edge * 0.8))
        g.paint(f0, lin(fa, fb, *(front or (mat.fill[1], mix(mat.fill[1], mat.fill[-1], 0.6), mix(mat.fill[-1], mat.dark, 0.25)))), (mat.hi, 60, edge))
    if gloss_:
        g.fill(f0, lin(fa, fb, (0, "#ffffff", gloss_), (0.45, "#ffffff", gloss_ * 0.2), (0.46, "#ffffff", 0), (1, "#ffffff", 0)))
    g.paint(t0, lin(ta, tb, mix(mat.fill[0], mat.hi, 0.8), mix(mat.fill[0], mat.hi, 0.35)), (mat.hi, 90, edge))
    return lay


def flat_shadow(t, y, r, grow, cx=CX):
    """The shadow on the floor under a thing that comes from far away: it is there when the thing is."""
    l = ground(t, cx, y, r)
    l.tr["s"] = B(lambda f: (100 * grow(f), 14 * grow(f)), 4)
    return l


def rocking(t, m, tilt, squash, fly=None):
    """The null a magnet stands on: it rolls on its round bend, and gives a little under a blow.
    `fly`: a null that it hangs on while it is in the air."""
    R, foot = m.r + m.w / 2, m.foot + m.deep / 2 * sin(PITCH_M)
    under = pose(t, "foot", fly, (CX, foot), squash=squash, step=2 if t.enters else swing())
    cy = m.foot - R * cos(PITCH_M)
    return t.null("rock", under, pivot=(CX, cy), d=B(lambda f: (R * math.radians(tilt(f)), 0), 2 if t.enters else swing()), r=B(tilt, 2 if t.enters else swing()))


PITCH_M = 18        # from how far above the magnets are seen


@trophy("downloads_10", fit=(1.04, (256, 480)), acts=True)
def downloads_10(t):
    """Thrown like a horseshoe, it turns over in the air, lands on its bend and rocks; then three cubes come flying to its
    poles from far away and clap on, one, two, three."""
    land, slams = 34, (62, 74, 87)
    blows = tuple(zip(slams, (5.5, -6.5, 5.0)))         # when each cube hits, and how far it pushes the magnet over

    def blow(amp, period, decay):
        return (lambda f: amp * sum(ring(f, s, k, period, decay) for s, k in blows)) if t.enters else (lambda f: 0.0)
    tilt = add(come(t, (0, 8), (land, 8, "out"), (land + 7, 12.5), (land + 20, -4), (land + 32, 6), (110, 5), (END, 5)), blow(1.3, 30, 0.065), t.live(sway(1.6)))
    yaw = add(come(t, (0, -62), (land, -34, "out"), (land + 18, -18), (100, -22), (END, -22)), blow(1.0, 34, 0.06), t.live(sway(12)))
    squash = come(t, (0, 0), (land - 6, -0.03), (land, -0.03, "out"), (land + 5, 0.075), (land + 15, -0.025), (land + 26, 0), (slams[0], 0, "out"), (slams[0] + 4, 0.035), (slams[1], 0, "out"), (slams[1] + 4, 0.045),
                  (slams[2], 0, "out"), (slams[2] + 4, 0.055), (slams[2] + 14, -0.02), (slams[2] + 26, 0), (END, 0))
    step = Glide([*range(0, 40, 4), *range(40, 106, 6), 112, 124, 138, 152, 166], yaw, 34) if t.enters else swing()
    m = Horseshoe(yaw, lambda f: PITCH_M, step, r=106, w=82, leg=92, deep=80, foot=464)
    size = come(t, (0, 0.0, "out"), (land, 1), (END, 1))
    flat_shadow(t, 484, 132, come(t, (0, 0), (12, 0.1), (land, 1), (END, 1)))

    def thrown(f):
        """Up from far away on the left and down to its place; it turns about its middle."""
        q = 1 - clamp(f / land)
        return -140 * q ** 1.3, 60 * q - 150 * q * (1 - q)
    fly = t.null("fly", pivot=(CX, 300), d=B(thrown, 2), r=B(come(t, (0, -330, "lin"), (land, 0, "lin"), (END, 0)), 2), s=B(lambda f: (100 * size(f),) * 2, 2)) if t.enters else None
    root = rocking(t, m, tilt, squash, fly)
    m.pull(t, root, "#4fe3ff", add(come(t, (0, 0), (land + 8, 0), (land + 22, 1), (slams[2], 1, "out"), (slams[2] + 26, 0.3), (END, 0.3)), t.live(sway(0.2, 2))))
    l = t.layer("magnet", root)
    m.body(l, BRONZE, () if t.enters else ((96, 156),))
    for s in (-1, 1):
        for y in (-m.leg + 47, -m.leg + 76):
            x, y0 = m.at(END, s * m.r, y, m.deep / 2)
            jewel(l.group(d=B(lambda f, s=s, y=y, p=(x, y0): tuple(a - b for a, b in zip(m.at(f, s * m.r, y, m.deep / 2), p)), m.step)), x, y0, 10, "#0eeeeb", BRONZE)
    m.plate(l, BRONZE, "10", "#096069", 52)
    for s in (-1, 1):
        m.cap(l, s, enamel("#12b8bd"))

    # ---- the cubes: on which pole, on which floor, how each is turned on its place, where it comes from
    S = 33
    for i, (s, level, colour, own, start) in enumerate(((1, 0, "#ff4f66", -24, (368, 112)), (-1, 0, "#2f8cff", -17, (84, 122)), (1, 1, "#ffb52e", -44, (214, 96)))):
        hit = slams[i]
        b0 = hit - 24

        def seat(f, s=s, level=level):
            x, y = m.at(f, s * m.r, m.top - S * (1 + 2 * level), 0)
            # The upper one is late after the magnet.
            return x + (1.3 * (tilt(max(0, f - 5)) - tilt(f)) if level and t.enters else 0), y

        def way(f, seat=seat, start=start, b0=b0, hit=hit):
            q = clamp((f - b0) / (hit - b0)) if t.enters else 1
            x, y = seat(f)
            return lerp(start[0], x, q ** 3), lerp(start[1], y, q ** 3) - 22 * math.sin(math.pi * q)
        if t.enters:
            x, y = seat(hit)
            burst(t, root, (x, y + S), 6, hit, lambda g, i: g.fill(spark_path(17 if i % 2 else 13, 0.2), ("#ffffff", "#8ffcff")[i % 2]), power=84, up=0.7, spread_=230, dur=20, fall=0.1, seed=i + 2, stagger=0.1)
        frames = [b0, *range(b0 + 2, hit, 2), *range(hit, 120, 3), *range(120, END, 8)] if t.enters else swing()
        near = come(t, (0, 0), (b0, 0, "out"), (b0 + 8, 0.42, "in"), (hit, 1), (END, 1))
        bump = come(t, (0, 0), (hit, 0, "out"), (hit + 3, 0.09), (hit + 9, -0.03), (hit + 16, 0), (END, 0))
        roll = add(come(t, (0, 0), (b0, 230 * (-1) ** i, "out"), (hit, 0), (END, 0)), t.live(sway(2.2, 1, 0.12)) if level else (lambda f: 0.0))
        c = t.layer("cube", root, pivot=(0, 0), ip=b0 if t.enters else 0, d=B(way, frames), r=B(roll, frames), s=B(lambda f, g=near, b=bump: (100 * g(f) * (1 + b(f)), 100 * g(f) / (1 + b(f))), frames))
        brick(c, lambda f, own=own: View(yaw(f) + own, PITCH_M, 0, c=(0, 0)), (-S, -S, -S, S, S, S), enamel(colour), Glide([b0, *[f for f in step if f > hit]], yaw) if t.enters else step, 1, w=14, gloss_=0.25)
    if t.enters:
        spark(t, 398, 74, 112, 34, parent=root, dur=40)
    else:
        spark(t, 398, 74, 34, 34, parent=root, dur=40)
        spark(t, 150, 372, 104, 32, parent=root, dur=40)


@trophy("downloads_100", fit=(1.0, (256, 480)), acts=True)
def downloads_100(t):
    """An electromagnet is put together: copper is threaded on its arms turn by turn, the poles drop on, the current climbs
    the coils, an arc leaps, and three cubes float up into the field."""
    wire = ("#7a2f0a", "#b9561c", "#f08c48", "#ffc391", "#fff1de")
    N, up, on = 5, 18, 72                               # turns on an arm; it stands; the current is on
    falls = {(s, i): 26 + 6 * i + (0 if s < 0 else 3) for s in (-1, 1) for i in range(N)}       # when each turn lands
    caps = {-1: 60, 1: 65}

    def knock(f):
        return sum(ring(f, b, 0.012, 13, 0.16) for b in falls.values()) + sum(ring(f, b, 0.05, 20, 0.10) for b in caps.values())
    tilt = add(come(t, (0, 0), (up, -9), (up + 14, -2), (up + 26, -6), (END, -5)), (lambda f: ring(f, 60, -2.2, 26, 0.08) + ring(f, 65, 3.0, 26, 0.08) + ring(f, on + 6, 2.2, 24, 0.07)) if t.enters else (lambda f: 0.0), t.live(sway(-1.6)))
    yaw = add(come(t, (0, 74, "out"), (up + 6, 16), (up + 22, 25), (100, 22), (END, 22)), t.live(sway(12)))
    squash = add(come(t, (0, -0.10), (up - 5, -0.08, "out"), (up + 2, 0.06), (up + 12, -0.02), (up + 22, 0), (END, 0)), knock if t.enters else (lambda f: 0.0))
    step = Glide([*range(0, 28, 4), 30, 36, 44, 58, 76, 94, 112, 130, 148, 165], yaw, 22) if t.enters else swing()
    m = Horseshoe(yaw, lambda f: PITCH_M, step, r=108, w=80, leg=112, deep=76, foot=464, side=-1)
    grow = come(t, (0, 0.0, "out"), (up - 2, 1.04), (up + 10, 1), (END, 1))
    flat_shadow(t, 484, 132, grow)
    root = rocking(t, m, tilt, squash, t.null("up", pivot=(CX, 480), s=B(lambda f: (100 * grow(f),) * 2, 2)) if t.enters else None)
    live = add(come(t, (0, 0), (on - 4, 0), (on + 14, 1.25), (on + 40, 0.8), (END, 0.75)), t.live(sway(0.2, 2)))

    def seat(f, s, i):
        return m.at(f, s * m.r, 19 - 24 * i, 0)

    def high(f, b, h=118):
        """How far a part is still above its place, and how large it is already; b: when it lands."""
        q = clamp((f - b + 15) / 15) if t.enters else 1.0
        return h * (1 - q ** 2.0) - (5 * math.sin(math.pi * clamp((f - b) / 8)) if t.enters and f > b else 0), smooth(q / 0.36)

    def on_arm(l, s, i):
        b = falls[s, i]
        frames = sorted({*range(b - 15, b + 9), *[f for f in step if f > b + 9]}) if t.enters else step
        return l.group(d=B(lambda f: (seat(f, s, i)[0], seat(f, s, i)[1] - high(f, b, 168 - 23 * i)[0]), frames), s=B(lambda f: (100 * high(f, b)[1],) * 2, frames) if t.enters else (100, 100))
    if t.enters:
        for (s, i), b in sorted(falls.items(), key=lambda p: p[1]):
            m.turn_of(on_arm(t.layer("turn behind", root, ip=b - 15, op=b + 10), s, i), wire, behind=True)
    l = t.layer("magnet", root)
    m.body(l, SILVER, () if t.enters else ((100, 160),), ends=t.enters)
    m.plate(l, SILVER, "100", "#263d96", 48)

    # ---- the coils: the current runs up them, first with a rush, then as a soft light
    for i in range(N):
        for s in (-1, 1):
            def lights(f, i=i):
                k = on - 12 + 3 * i
                rush = 100 * math.sin(math.pi * clamp((f - k) / 34)) ** 0.7 if t.enters and 0 < f - k < 34 else 0
                return min(100, rush + 60 * (0.5 - 0.5 * math.cos(TAU * (2 * f / END - i / 7))) * t.live(lambda f: 1.0)(f))
            m.turn_of(on_arm(l, s, i), wire, B(lights, 4 if t.enters else swing(2)))
    tip = enamel("#2f62f0")
    for s in (-1, 1):
        x, y = m.at(END, s * m.r, m.top + 36)
        b = caps[s]
        frames = [*range(b - 15, b + 10)] if t.enters else step
        m.cap(l.group(pivot=(x, y), d=B(lambda f, b=b: (0, -high(f, b)[0]), frames), s=B(lambda f, b=b: (100 * high(f, b)[1],) * 2, frames)) if t.enters else l, s, tip, 9)

    # ---- the field and what floats in it
    hub = (0, m.top - 26, 0)
    x0, y0 = m.at(END, *hub)
    field = t.layer("field", root, pivot=(x0, y0), s=B(lambda f: (100 * (0.4 + 0.6 * min(1.2, live(f))),) * 2, 4 if t.enters else swing(2)), o=B(lambda f: 100 * min(1, live(f)), 4 if t.enters else swing(2)))
    glow(field, (x0, y0), 150, "#59b4ff", 0.62)
    S = 25
    for i, (colour, px, py, pz, lean, over) in enumerate((("#ff9d2e", -52, -40, 6, -9, 80), ("#2fc98a", 45, -50, -6, 8, -80), ("#ff4f86", -3, 13, 0, 6, 0))):
        born = on + 12 + 6 * i
        out = come(t, (0, 0), (born, 0, "out"), (born + 26, 1.08), (born + 42, 1), (END, 1))
        size = come(t, (0, 0), (born, 0, "out"), (born + 18, 1.08), (born + 32, 1), (END, 1))
        wheel = come(t, (0, over), (born, over, "out"), (born + 44, 0), (END, 0))         # they rise between the poles and part
        bob = t.live(sway(5, 1, 0.33 * i))
        own = add(come(t, (0, -300), (born, -300, "out"), (150, 0), (END, 0)), lambda f, i=i: 90 * (f - (END if t.enters else 0)) / END + 28 * i + 20)

        def place(f, px=px, py=py, pz=pz, out=out, wheel=wheel, bob=bob):
            a = wheel(f)
            x, y = (px * cos(a) - py * sin(a)) * out(f), (px * sin(a) + py * cos(a)) * out(f)
            x, y = m.at(f, hub[0] + x, hub[1] + y + 60 * (1 - min(out(f), 1)), pz)
            return x, y + bob(f)
        frames = [born, *range(born + 3, born + 45, 4), *range(born + 48, END, 10)] if t.enters else 9
        c = t.layer("cube", root, pivot=(0, 0), ip=born if t.enters else 0, d=B(place, frames), s=B(lambda f, z=size: (100 * z(f),) * 2, frames), r=B(add(lambda f, k=lean: k, t.live(sway(3, 1, 0.33 * i + 0.2))), 9))
        solid3(c, box(-S, -S, -S, S, S, S), lambda f, own=own: View(own(f), PITCH_M + 6, c=(0, 0)), enamel(colour), w=14, edge=3, step=frames, gain=1.5, level=0.17, gloss_=0.22)

    if t.enters:
        # The arc: it leaps across, writhes and lets go on the other side.
        a0, a1 = on - 2, on + 26

        def bolt(f):
            p, q = m.at(f, -m.r + 38, m.top + 6, 12), m.at(f, m.r - 38, m.top + 6, 12)
            n = 8
            pts = []
            for j in range(n + 1):
                k = j / n
                e = 0 if j in (0, n) else 1
                zig = e * ((17 if j % 2 else -15) + 8 * math.sin(f * 0.5 + j * 2.1) + 5 * math.sin(f * 0.33 + j * 4.7))
                pts.append((lerp(p[0], q[0], k) + e * 6 * math.sin(f * 0.41 + j * 3.3), lerp(p[1], q[1], k) - 20 * math.sin(math.pi * k) + zig))
            return poly(*pts, closed=False)
        l = t.layer("arc", root, ip=a0, op=a1)
        z = Morph(bolt, 2, a0, a1)
        run = K((a0, 0, "lin"), (a1 - 8, 0, "in"), (a1, 100)), K((a0, 0, "out"), (a0 + 6, 100), (a1, 100))
        for colour, w in (("#1f4fe0", 21), ("#7fdcff", 13), ("#ffffff", 7)):
            l.stroke(z, colour, w, trim=run)
        spark(t, 366, 92, 122, 34, parent=root, dur=40)
    else:
        spark(t, 352, 90, 26, 32, parent=root, dur=40)
        spark(t, 168, 384, 112, 34, parent=root, dur=40)


class Cask:
    """A barrel: a solid of revolution whose axis may lean any way. All of it is drawn standing, in a group turned by
    `tip(f)[0]`; `tip(f)[1]` is how long the axis looks then (1: as it stands), `tip(f)[2]` how round its circles look."""

    def __init__(self, prof, tip, yaw, step, foot):
        self.prof, self.tip, self.yaw, self.step, self.foot = prof, tip, yaw, step, foot
        self.side = spline(*[(r, h, *(() if 0 < i < len(prof) - 1 else (0,))) for i, (r, h) in enumerate(prof)], closed=False).flat(10)

    def r(self, h):
        for (r0, h0), (r1, h1) in zip(self.side, self.side[1:]):
            if h1 <= h <= h0:
                return lerp(r0, r1, (h0 - h) / ((h0 - h1) or 1))
        return self.side[0][0] if h > self.side[0][1] else self.side[-1][0]

    def at(self, f, r, h, az, turned=True):
        """A point `r` from the axis at height h: x, y, and how near it is to the eye (1 to -1)."""
        a, (_, long, k) = az + (self.yaw(f) if turned else 0), self.tip(f)[:3]
        return CX + r * sin(a), self.foot - h * long + r * k * cos(a), cos(a)

    def ring(self, r, h, a0=0, a1=360, n=4):
        """The circle at height h, or a part of it: 0 is its right end, 90 the nearest point."""
        if a1 - a0 == 360:
            return Morph(lambda f: ell(CX, self.foot - h * self.tip(f)[1], r, r * self.tip(f)[2]), self.step)
        return Morph(lambda f: arc(CX, self.foot - h * self.tip(f)[1], r, r * self.tip(f)[2], a0, a1, n), self.step)

    def body(self):
        def now(f):
            _, long, k = self.tip(f)[:3]
            right = spline(*[(CX + r, self.foot - h * long, *(() if 0 < i < len(self.prof) - 1 else (0,))) for i, (r, h) in enumerate(self.prof)], closed=False)
            (r1, h1), (r0, _) = self.prof[0], self.prof[-1]
            return join(right, arc(CX, self.foot, r0, r0 * k, 0, 180, 3), right.mirror(CX), arc(CX, self.foot - h1 * long, r1, r1 * k, 180, 0, 3))
        return Morph(now, self.step)

    def band(self, h0, h1, out=0.0):
        """What a hoop between two heights covers of the near side."""
        def now(f):
            _, long, k = self.tip(f)[:3]
            return join(*[arc(CX, self.foot - h * long, self.r(h) + out, (self.r(h) + out) * k, *a, 3) for h, a in ((h0, (0, 180)), (h1, (180, 0)))])
        return Morph(now, self.step)

    def faces(self, az, wide=90.0):
        """1 while something `wide` degrees across at `az` is on the near side."""
        return lambda f: 1 if abs((az + self.yaw(f) + 180) % 360 - 180) < 90 + wide / 2 else 0

    def plank(self, a0, a1, h0, h1):
        """The side between two azimuths, cut where it goes out of sight."""
        hs = [lerp(h0, h1, i / 3) for i in range(4)]

        def now(f):
            y, half = self.yaw(f), (a1 - a0) / 2
            mid = ((a0 + a1) / 2 + y + 180) % 360 - 180
            l, r = [[self.at(f, self.r(h), h, clamp(mid + s * half, -90, 90) - y)[:2] for h in hs] for s in (-1, 1)]
            return join(spline(*l, closed=False), spline(*r[::-1], closed=False))
        return Morph(frozen(now, lambda f: self.faces((a0 + a1) / 2, a1 - a0)(f) > 0), self.step)

    def line(self, az, h0, h1, k=1.0):
        """A groove down the side."""
        hs = [lerp(h0, h1, i / 2) for i in range(3)]
        return Morph(frozen(lambda f: spline(*[self.at(f, self.r(h) * k, h, az)[:2] for h in hs], closed=False), lambda f: self.faces(az, 0)(f) > 0), self.step)

    def wrap(self, path, h, az=0.0):
        """A flat drawing round (0, 0) laid on the side with its middle at height h."""
        path = thirds(path)

        def now(f):
            def to(x, y):
                R = self.r(h - y)
                return self.at(f, R, h - y, clamp(az + self.yaw(f) + math.degrees(x / R), -89, 89) - self.yaw(f))[:2]
            return path.map(to)
        return Morph(frozen(now, lambda f: self.faces(az, 60)(f) > 0), self.step)


@trophy("down_100g", fit=(1.0, (256, 480)), acts=True)
def barrel(t):
    """It comes whirling round on its rim like a coin that is running down, and stands with a thump; the thump throws up what
    lies in it, and the cubes fall back into a heap over the brim."""
    P, down = 16.0, 58
    CP, SP = cos(P), sin(P)
    prof = [(134, 292), (158, 222), (166, 148), (156, 72), (128, 0)]

    # ---- how the axis leans: round and round, lower and lower, faster and faster
    much = come(t, (0, 0.62), (16, 0.52, "lin"), (30, 0.36, "lin"), (44, 0.17, "lin"), (down - 4, 0.04), (down, 0), (END, 0))

    def axis(f):
        q = clamp(f / down)
        a = 205 + 830 * q ** 1.55
        ax, az = much(f) * sin(a), much(f) * cos(a)
        az = az if az > 0 else -0.2 * math.tanh(-az / 0.2)          # from under it is never seen
        n = math.sqrt(ax * ax + az * az + 1)
        x, up = ax / n, (CP - az * SP) / n
        return math.degrees(math.atan2(x, up)), math.hypot(x, up) / CP, (SP + az * CP) / n, math.hypot(ax, az) / n
    known = {f: axis(f) for f in range(-12, END + 1)} if t.enters else {}
    tip = (lambda f: known[max(-12, min(END, round(f)))]) if t.enters else (lambda f: (0.0, 1.0, SP, 0.0))
    # Its calm turn to and fro begins under the end of the entrance, so the one runs into the other.
    yaw = add(come(t, (0, -250), (down, -14, "out"), (down + 34, 0), (END, 0)), (lambda f: sway(13)(f) * smooth((f - 116) / 60)) if t.enters else sway(13))
    size = come(t, (0, 0.0, "out"), (30, 0.94), (down - 4, 1), (END, 1))
    path = come(t, (0, -120, "go"), (40, 0), (END, 0))
    step = [*range(0, down, 3), down, down + 8, down + 18, down + 34, 118, 134, 148, 164, END] if t.enters else swing()
    beats = 2 if t.enters else swing()
    cask = Cask(prof, tip, yaw, step, 452)

    # ---- the cubes: (colour, to the right, to the eye, height, half a side, turn, lean, when it is thrown, how high)
    heap = (("cyan", -82, -34, 292, 25, -34, -14, 2, 40), ("red", 84, -36, 290, 25, -26, 13, 4, 44), ("green", 52, -66, 316, 27, -40, 9, 0, 34), ("blue", -52, -62, 318, 28, -24, -8, 1, 30),
            ("gold", 2, -10, 343, 30, -31, 4, 10, 48), ("violet", -47, 40, 300, 27, -38, -12, 6, 58), ("red", 48, 44, 298, 27, -22, 11, 8, 54))
    mats = {"blue": BLUE, "green": enamel("#34c77b"), "gold": enamel("#ffb52e"), "red": enamel("#ff4f66"), "violet": enamel("#9a6bff"), "cyan": enamel("#25c9e6")}
    lands = [down + 2 + w + 30 for *_, w, _ in heap]

    # ---- the ground, and the nulls it stands on
    thump = keyed((0, 0), (down - 2, 0, "out"), (down + 4, 0.075), (down + 13, -0.05), (down + 24, 0.02), (lands[1], 0.0, "out"), (lands[1] + 5, 0.035), (lands[4], 0.012, "out"), (lands[4] + 5, 0.045),
                  (lands[4] + 15, -0.016), (lands[4] + 28, 0), (END, 0)) if t.enters else (lambda f: 0.0)
    g = ground(t, y=458, r=168, o=42)
    g.tr["s"] = B(lambda f: ((100 - 45 * tip(f)[3]) * size(f), (16 - 7 * tip(f)[3]) * size(f)), 4)
    g.tr["d"] = B(lambda f: (0.8 * path(f), 0.5 * path(f)), 4)
    if t.enters:
        dust(t, None, 160, 462, down, 0.9, side=-1, dur=30)
        dust(t, None, 352, 462, down, 0.9, side=1, dur=30)
    far = t.null("far", pivot=(CX, 470), d=B(lambda f: (0.8 * path(f), 0.5 * path(f)), 2), s=B(lambda f: (100 * size(f),) * 2, 2)) if t.enters else None
    root = pose(t, "root", far, (CX, 476), squash=thump, step=beats)
    # It leans on one edge of its foot, so the middle of the foot is up in the air; and the foot swings out against the head.
    tilt = t.null("tilt", root, pivot=(CX, cask.foot), d=B(lambda f: (-70 * sin(tip(f)[0]), -128 * tip(f)[3] * CP), beats), r=B(lambda f: tip(f)[0], beats)) if t.enters else root

    wood = Mat(["#6b3410", "#8a4c1c", "#5a2a0c"], ["#f3c084", "#cf8a48", "#99571f"], "#ffe6bd", "#5a2a0c")
    top = prof[0][1]
    mouth = t.layer("mouth", tilt)
    mouth.paint(cask.ring(134, top), (wood.dark, 100, 15), lin((130, 120), (390, 200), "#7a4419", "#b8733a", "#e9b272"))
    mouth.paint(cask.ring(117, top), lin((150, 120), (370, 200), "#1f0d03", "#3a1d08", "#6b3d17"), (wood.dark, 100, 4))
    for i in range(10):
        mouth.stroke(Morph(frozen(lambda f, a=36 * i: poly(cask.at(f, 115, top - 1, a)[:2], cask.at(f, 115, top - 60, a)[:2], closed=False), lambda f, a=36 * i: cask.at(f, 1, 0, a)[2] < 0), step),
                     "#1a0a02", 4, o=B(lambda f, a=36 * i: 60 * clamp(-3 * cask.at(f, 1, 0, a)[2]), 3))
    warm = come(t, (0, 0), (down, 0), (down + 14, 1.25), (lands[4], 1), (lands[4] + 26, 0.55), (END, 0.55))
    glow(mouth.group(o=B(lambda f: 100 * min(1, add(warm, t.live(sway(0.12)))(f)), 6)), (CX, 160), 150, "#ffb648", 0.75)

    for i, (name, x, z, h, S, turn, lean, wait, high) in enumerate(heap):
        go, end, low = down + 2 + wait, lands[i], 176
        r, az = math.hypot(x, z), math.degrees(math.atan2(x, z))
        up = math.sqrt(h + high - low) / (math.sqrt(h + high - low) + math.sqrt(high))     # its way up, a part of the flight

        def height(f, h=h, high=high, go=go, end=end, up=up, low=low, i=i):
            q = (f - go) / (end - go)
            if not t.enters or q >= 1:
                nudge = 0.0 if not t.enters else 11 * abs(math.sin((f - end) * 0.24)) * math.exp(-0.11 * (f - end)) + sum(5 * math.exp(-0.16 * (f - e)) * math.sin((f - e) * 0.4) for e in lands if e > end and f > e)
                return h + nudge
            if q <= 0:
                return low
            return h + high - (h + high - low) * (1 - q / up) ** 2 if q < up else h + high - high * ((q - up) / (1 - up)) ** 2

        def seat(f, r=r, az=az, height=height):
            x, y, _ = cask.at(f, r, height(f), az + (0 if not t.enters else -yaw(f) * (f < go)))
            return x, y
        tumble = come(t, (0, -150 * (1 if x < 0 else -1)), (go, -150 * (1 if x < 0 else -1), "lin"), (end, 9 * (1 if x < 0 else -1), "out"), (end + 9, -4 * (1 if x < 0 else -1)), (end + 20, 0), (END, 0))
        l = t.layer("cube", tilt, pivot=(0, 0), d=B(seat, [*range(0, down, 3), *range(go, 124, 2), *range(126, END, 9)] if t.enters else swing()), r=B(lambda f, lean=lean, tumble=tumble: lean + tumble(f), 3 if t.enters else 60))
        brick(l, lambda f, a=turn: View(a + (yaw(f) if f > 110 or not t.enters else 0), 30, c=(0, 0)), (-S, -S, -S, S, S, S), mats[name], [0, 118, 134, 148, 164, END] if t.enters else swing(), 1, w=15, gloss_=0.2)

    # ---- its side
    side = t.layer("barrel", tilt)
    shape = cask.body()
    side.stroke(shape, wood.dark, 15)
    side.fill(shape, lin((92, 300), (420, 316), "#8b4c1a", "#d08f4c", "#f2bf82", "#dc9b58", "#b8733a", "#8d4f20", "#6b3611"))
    for i in range(10):
        a = 36 * i + 18
        if i % 2:
            side.fill(cask.plank(a, a + 36, top, 0), "#6b3108", o=B(lambda f, a=a: 20 * cask.faces(a + 18, 36)(f), 1))
        side.stroke(cask.line(a, top, 0, 0.995), "#6b3611", 5, o=B(lambda f, a=a: 85 * clamp(5 * cask.at(f, 1, 0, a)[2]), 3 if t.enters else 9))
    for a, h0, h1 in ((9, 205, 188), (47, 128, 96), (-50, 214, 190), (-28, 28, 12), (62, 214, 196), (24, 26, 14), (-62, 120, 92)):
        side.stroke(cask.line(a, h0, h1), "#7a4014", 3.4, o=B(lambda f, a=a: 60 * clamp(5 * cask.at(f, 1, 0, a)[2]), 3 if t.enters else 9))
    side.fill(shape, lin((CX, 150), (CX, 476), (0, "#fff0d0", 0.25), (0.4, "#000000", 0), (1, "#3a1604", 0.6)))
    # The mark of the house, painted on: an arrow down between two sprigs.
    sign = [arrow_down(0, -4, 0.56, 7), *[leaf(s * (66 + n * 9 - 14), 26 - n * 25, s * (66 - n * 12), 33, 14) for s in (-1, 1) for n in range(3)]]
    seen = B(lambda f: 100 * cask.faces(0, -10)(f), 1)
    laid = [cask.wrap(q, 148) for q in sign]
    h = side.group(o=seen)
    h.stroke(laid, "#6b3410", 11)
    h.fill(laid, lin((CX, 246), (CX, 366), "#fffdf0", "#ffe9bf", "#f3c480"))
    for h0, h1 in ((258, 222), (74, 38)):
        m = cask.band(h0, h1, 4)
        side.stroke(m.move(0, 7), "#3a1604", 10, o=45)
        side.paint(m, (BRONZE.dark, 100, 13), lin((96, 0), (416, 30), *round_bands(BRONZE)))
        side.stroke(cask.ring(cask.r(h0) + 3, h0 - 6, 14, 166, 3), BRONZE.hi, 3.6, o=85)
        side.stroke(cask.ring(cask.r(h1) + 3, h1 + 4, 8, 172, 3), BRONZE.lo, 3.6, o=55)
        for i in range(6):
            def on(f, a=60 * i + 30, h=(h0 + h1) / 2):
                x, y, z = cask.at(f, cask.r(h) + 3, h, a)
                return round(x, 1), round(y, 1), z
            on = frozen(on, lambda f, on=on: on(f)[2] > 0.04)
            v = side.group(pivot=(0, 0), d=B(lambda f, on=on: on(f)[:2], 3 if t.enters else 9), s=B(lambda f, on=on: (100 * max(on(f)[2], 0.2), 100), 6 if t.enters else 9), o=B(lambda f, a=60 * i + 30: 100 if cask.at(f, 1, 0, a)[2] > 0.2 else 0, 1))
            v.fill(ell(0, 0, 7.5), BRONZE.dark)
            v.fill(ell(-1, -1.5, 4.4), BRONZE.hi)
    rim = cask.ring(126, top, 0, 180, 4)
    side.stroke(rim, wood.dark, 30)
    side.stroke(rim, lin((122, 190), (390, 196), "#b87335", "#f6cd92", "#ffe6bb", "#dc9b58", "#8d4f20"), 15)
    side.stroke(cask.ring(125, top + 3, 20, 160, 3), "#fff3d6", 3.4, o=80)
    if t.enters:
        spark(t, 262, 74, 128, 40, dur=40, parent=root)
    else:
        spark(t, 262, 76, 22, 40, dur=42, parent=root)
        spark(t, 128, 232, 84, 34, dur=40, parent=root)
        spark(t, 338, 122, 128, 34, dur=40, parent=root)


def tipped(s, at, yaw, pitch, roll=0.0):
    """The faces of a cube of half side s that lies tipped at the point `at` of a bigger solid."""
    v = View(yaw, pitch, roll)
    return [[tuple(a + b for a, b in zip(at, v.turn(*p))) for p in f] for f in box(-s, -s, -s, s, s, s)]


@trophy("down_1t", fit=(0.94, (246, 480)), acts=True)
def chest(t):
    """A shut chest lands heavily, the lid is thrown open by the light inside, and the gold swells up to the brim."""
    W_, D_, H_, UP_ = 158, 100, 154, 98                  # half as wide, half as deep, how high, how high the lid is vaulted
    down, out = 32, 50
    wood = Mat(["#5b2415", "#7a3420", "#4a1a10"], ["#d98a58", "#b05f37", "#7d3b21"], "#ffd9ad", "#4a1a10")
    yaw = add(come(t, (0, -62, "out"), (down, -18), (54, -29), (74, -24), (92, -25), (END, -25)), t.live(sway(9)))
    pitch = come(t, (0, 38), (14, 35), (down, 14), (50, 19), (68, 17), (END, 17))
    up = come(t, (0, 4, "out"), (17, -34, "in"), (down, 0), (out + 4, 0, "out"), (out + 11, -9, "in"), (out + 19, 0), (END, 0))
    size = come(t, (0, 0.0, "out"), (17, 0.84), (down, 1), (END, 1))
    squash = come(t, (0, 0), (down - 5, -0.03), (down, -0.04, "out"), (down + 5, 0.07), (out - 4, -0.01), (out + 1, 0.05, "out"), (out + 8, -0.045), (out + 20, 0.05), (out + 32, -0.02), (out + 46, 0), (END, 0))
    swing_ = add(come(t, (0, 0), (out, 0, "in"), (out + 7, 48, "go"), (out + 16, 130), (out + 27, 103), (out + 39, 116), (out + 53, 111), (out + 66, 112), (END, 112)), t.live(sway(2.2, 1, 0.3)))
    keys = Glide([*range(0, 56, 5), 56, 63, 72, 82, 94, 110, 128, 146, 163], yaw, 40) if t.enters else swing()
    flips = Glide([*[f for f in keys if f <= out], *range(out, out + 42, 3), out + 48, out + 56, out + 66, *[f for f in keys if f > out + 70]], yaw, out + 30) if t.enters else keys

    def view(f):
        return View(yaw(f), pitch(f), c=(246, 262), k=1.03, far=1700)

    def at(f, *p):
        return view(f).at(*p)

    def flat(*pts, step=None, closed=True):
        return Morph(lambda f: poly(*[at(f, *p) for p in pts], closed=closed), step or keys)
    shadow_of(t, 454, 200, cx=246, height=lambda f: up(f) - 150 * (1 - size(f)), wide=squash)
    root = pose(t, "root", None, (246, 470), d=lambda f: (0, up(f)), k=size, squash=squash)
    theta = swing_
    bright = add(come(t, (0, 0.0), (out, 0.0, "out"), (out + 16, 1.5), (out + 50, 1), (END, 1)), t.live(sway(0.12, 2)))
    halo(t, (258, 204), 214, "#ffd24a", 0.62, bright, root)

    # ---- the lid in space: 0 is shut, 112 stands open
    LW = W_ + 5

    def prof(s):
        """Round the lid, from its front edge (0) over the top to the hinge (1): (z, y) and which way it faces."""
        if s < 0.14:
            return (D_ + 3, -24 * s / 0.14), (1.0, 0.0)
        if s > 0.86:
            return (-D_, -24 * (1 - s) / 0.14), (-1.0, 0.0)
        q = math.pi * (s - 0.14) / 0.72
        return ((D_ + 1.5) * math.cos(q) + 1.5, -24 - (UP_ - 24) * math.sin(q)), (math.cos(q) / D_, -math.sin(q) / (UP_ - 24))

    def turned_(z, y, a):
        c, s = math.cos(a), math.sin(a)
        return z * c + y * s, -z * s + y * c

    def on(f, x, s, k=1.0):
        """A point of the lid at frame f; k < 1: that much nearer to its axis."""
        (z, y), _ = prof(s)
        z, y = turned_(z * k + D_, y * k, math.radians(theta(f)))
        return at(f, x, y, z - D_)

    def seen(f, s):
        (nz, ny) = turned_(*prof(s)[1], math.radians(theta(f)))
        return view(f).turn(0, ny, nz)[2] > 0

    def edge_(f):
        """How far round the outside is seen."""
        if not seen(f, 0):
            return 0.0
        lo, hi = 0.0, 1.0
        for _ in range(12):
            m = (lo + hi) / 2
            lo, hi = (m, hi) if seen(f, m) else (lo, m)
        return lo
    shown_out, shown_in = (lambda f: seen(f, 0)), (lambda f: theta(f) > 17)
    has_out = t.enters
    outside, inside = B(lambda f: 100 if shown_out(f) else 0, 1), B(lambda f: 100 if shown_in(f) else 0, 1) if t.enters else 100

    def skin(x0, x1, s0=0.0, s1=1.0, n=5):
        def now(f):
            e = edge_(f)
            ss = [lerp(min(s0, e), min(s1, e), i / (n - 1)) for i in range(n)]
            a, b = [on(f, x0, s) for s in ss], [on(f, x1, s) for s in reversed(ss)]
            return spline((*a[0], 0), *a[1:-1], (*a[-1], 0), (*b[0], 0), *b[1:-1], (*b[-1], 0))
        return Morph(frozen(now, shown_out), flips)

    def inner(fn):
        return Morph(frozen(fn, shown_in), flips)
    behind = t.layer("hold", root)
    rim = [(-W_, 0, D_), (W_, 0, D_), (W_, 0, -D_), (-W_, 0, -D_)]
    behind.paint(flat(*rim), (SILVER.dark, 100, 17), lin((150, 220), (330, 320), "#2a0d08", "#5a1f12", "#a8541a"))
    if t.enters:
        crack = Morph(frozen(lambda f: poly(at(f, *rim[0]), on(f, -LW, 0), on(f, LW, 0), at(f, *rim[2]), at(f, *rim[1])), lambda f: theta(f) < 24), 2)
        behind.fill(crack, lin((60, 280), (430, 280), "#fff6c0", "#ffe36a", "#ffc02e"), o=B(lambda f: 100 if out < f and theta(f) < 24 else 0, 1))
    lid = t.layer("lid", root)
    cap_pts = [0, 0.14, 0.32, 0.5, 0.68, 0.86, 1]

    def cap(x, k=1.0, step=flips):
        return Morph(lambda f: spline(*[(*on(f, x, s, k), *((0,) if s in (0, 1) else ())) for s in cap_pts], k=0.46), step)
    far_end = cap(LW)
    mouth_ = inner(lambda f: poly(on(f, -LW, 0), on(f, LW, 0), on(f, LW, 1), on(f, -LW, 1)))
    if has_out:
        shell = skin(-LW, LW, n=6)
        lid.group(o=outside).stroke(shell, SILVER.dark, 17)
    lid.stroke(far_end, SILVER.dark, 17)
    lid.group(o=inside).stroke(mouth_, SILVER.dark, 17)
    if has_out:
        o = lid.group(o=outside)
        o.fill(shell, lin((200, 90), (250, 300), "#b9683c", "#efad78", "#d68750", "#ad5c34", "#8a4527"))
        for s in (0.30, 0.45):
            o.stroke(Morph(frozen(lambda f, s=s: poly(on(f, -LW, min(s, edge_(f))), on(f, LW, min(s, edge_(f))), closed=False), shown_out), flips), wood.dark, 5, o=80)
        for x0, x1 in ((-LW, -LW + 34), (LW - 34, LW)):
            o.paint(skin(x0, x1, 0.0, 1.0), (SILVER.dark, 100, 9), lin((60, 130), (420, 320), "#ffffff", "#c9d8ee", "#ffffff", "#dfeafa", "#9fb3d4", "#7f93b8"))
        o.paint(skin(-LW, LW, 0.0, 0.14, 2), (SILVER.dark, 100, 9), lin((60, 250), (380, 330), *SILVER.fill[:6]))
        for x in (-LW + 17, -70, 70, LW - 17):
            rv = o.group(d=B(frozen(lambda f, x=x: on(f, x, 0.07), shown_out), flips))
            rv.fill(ell(0, 0, 6.5), SILVER.dark)
            rv.fill(ell(-1.2, -1.5, 3.8), "#ffffff")
    # Its near end, wood in a rim of metal.
    lid.fill(far_end, lin((452, 220), (384, 100), "#4c1d11", "#7b3c22", "#a35a35"))
    hoop = Morph(lambda f: spline(*[on(f, LW, s, 0.92) for s in cap_pts], closed=False, k=0.46), flips)
    lid.paint(hoop, (SILVER.dark, 100, 21), (lin((390, 140), (470, 260), "#e8f0fb", "#a9bbd8", "#c9d6ea", "#7487ab"), 100, 13))
    # What the open lid shows: red velvet, quilted, in a silver frame.
    velvet = t.layer("velvet", root, o=inside)
    velvet.fill(mouth_, lin((230, 80), (200, 260), "#c22044", "#8c1030", "#6a0a24"))
    velvet.group(o=B(lambda f: 100 if theta(f) > 74 else 0, 1) if t.enters else 100).fill(inner(lambda f: spline(*[(*on(f, -LW, s), *((0,) if s in (0, 1) else ())) for s in cap_pts], k=0.46)), "#e0405c", o=45)
    for s in (0.3, 0.5, 0.7):
        velvet.stroke(inner(lambda f, s=s: spline(*[on(f, x, 0.5 + (s - 0.5) * q, 1) for x, q in ((-LW, 1), (0, 1.04), (LW, 1))], closed=False)), "#5c0820", 5, o=50)
    frame = t.layer("frame", root, o=inside)
    frame.paint(mouth_, (SILVER.dark, 100, 23), (lin((160, 40), (460, 240), *SILVER.fill[:6]), 100, 13), ("#ffffff", 70, 2.6))

    # ---- the hoard: a mound of coins that swells up when the lid is off it
    rise = come(t, (0, 0.0), (out + 8, 0.0, "out"), (out + 25, 1.12), (out + 38, 0.95), (out + 52, 1.02), (out + 64, 1), (END, 1))

    def mound(x, z):
        return 66 * (1 - (x / W_) ** 2) * (1 - 0.72 * (z / D_) ** 2) + 5

    def lift_(f, x, y, z):
        return at(f, x, -y * rise(f) + 40 * (1 - rise(f)), z)
    shows = B(lambda f: 100 if f >= out + 7 else 0, 1) if t.enters else 100
    pile = t.layer("pile", root, o=shows)
    after = late(flips, out + 6) if t.enters else flips
    heap = Morph(lambda f: spline((*at(f, -W_ + 8, 0, D_ - 4), 0), (*at(f, -W_ + 8, 0, -D_ + 10), 0), *[lift_(f, x, mound(x, -20) + 3, -20) for x in (-112, -56, 0, 56, 112)],
                                  (*at(f, W_ - 8, 0, -D_ + 10), 0), (*at(f, W_ - 8, 0, D_ - 4), 0)), after)
    pile.paint(heap, (GOLD.dark, 100, 13), lin((120, 190), (380, 320), *GOLD.fill))
    rnd = random.Random(8)
    spots = [(x + rnd.uniform(-9, 9) + (14 if i % 2 else 0), z + rnd.uniform(-7, 7)) for i, z in enumerate((-58, -22, 14, 48, 80)) for x in (-128, -88, -48, -8, 32, 72, 112)]
    for x, z in sorted(spots, key=lambda p: p[1]):
        if abs(x) > W_ - 18:
            continue
        n = (0.45 * x / W_ + rnd.uniform(-0.3, 0.3), -1.0, 0.45 * z / D_ + rnd.uniform(-0.1, 0.45))
        q = math.hypot(*n)
        disc(pile, lambda f, x=x, z=z: lift_(f, x, mound(x, z) + 2, z), tuple(v / q for v in n), 21, lambda f, n: view(f).turn(*n), GOLD, thick=6,
             step=None if t.enters else keys, w=7)
    stones = (("#2f8cff", -78, -34, 23, 30, 18, -14), ("#ff4d63", 74, -34, 24, 55, 22, 12), ("#34c77b", -4, -42, 28, 20, 16, 3), ("#9a6bff", 124, 4, 19, 70, 20, 14), ("#25c9e6", -126, 6, 18, 48, 14, -14))
    for colour, x, z, s, a, b, r in stones:
        faces = tipped(s, (x, -mound(x, z) - s * 0.5, z), a, b, r)
        g = pile.group(d=B(lambda f, x=x: (0, (1 - rise(f)) * (mound(x, 0) + 40)), 3)) if t.enters else pile
        solid3(g, faces, view, enamel(colour), w=13, edge=3, step=after, gain=1.15, level=0.42, edge_o=60)
    if t.enters:
        toss(t, root, ((200, 230, -96, 96, 1.0, 380), (292, 225, 84, 104, 1.0, -340), (246, 220, 22, 118, 1.0, -300), (226, 230, -30, 74, 0.9, 260), (320, 240, 118, 64, 0.95, 280), (170, 240, -128, 60, 0.9, -260)),
             out + 10, lambda g, i: coins(19)(g, i), floor=300, stagger=1.2)

    # ---- the box
    def wall(x, y, z):
        k = 1 - 0.07 * y / H_
        return x * k, y, z * k

    def face(x0, y0, x1, y1, z=0):
        return flat(wall(x0, y0, D_ + z), wall(x1, y0, D_ + z), wall(x1, y1, D_ + z), wall(x0, y1, D_ + z))

    def end(z0, y0, z1, y1, x=0):
        return flat(wall(W_ + x, y0, z0), wall(W_ + x, y0, z1), wall(W_ + x, y1, z1), wall(W_ + x, y1, z0))
    front = t.layer("chest", root)
    a, b = face(-W_, 0, W_, H_), end(D_, 0, -D_, H_)
    front.stroke([a, b], SILVER.dark, 17)
    front.fill(a, lin((60, 280), (330, 470), "#dd9160", "#b96a40", "#8a4427"))
    front.fill(b, lin((350, 320), (430, 420), "#7d3f26", "#5b2817", "#431a0f"))
    for y in (62, 96):
        front.stroke(flat(wall(-W_, y, D_), wall(W_, y, D_), closed=False), "#6b2d1a", 5, o=85)
        front.stroke(flat(wall(W_, y, D_), wall(W_, y, -D_), closed=False), "#3a140b", 5, o=85)
    steel, shade = SILVER, Mat(SILVER.line, ["#a9bad6", "#dfe9f7", "#8ea1c2", "#c2d0e6", "#7487ab"], "#f2f7ff", SILVER.lo)

    def plate(p, mat):
        x0, y0, x1, y1 = p.bbox()
        front.paint(p, (SILVER.dark, 100, 13), lin((x0, y0), (x1, y1), *mat.fill), (mat.hi, 85, 3))
    for z0, z1 in ((D_, D_ - 34), (-D_ + 34, -D_)):
        plate(end(z0, 20, z1, H_ - 8), shade)
    for x0, x1 in ((-W_, -W_ + 34), (W_ - 34, W_)):
        plate(face(x0, 20, x1, H_ - 8), steel)
    plate(end(D_, H_ - 30, -D_, H_), shade)
    plate(face(-W_, H_ - 30, W_, H_), steel)
    plate(end(D_ + 5, -2, -D_, 28), shade)
    plate(face(-W_ - 5, -2, W_ + 5, 28), steel)
    for x, y in ((-W_ + 17, 14), (W_ - 17, 14), (-W_ + 17, 78), (W_ - 17, 78), (-W_ + 17, H_ - 15), (W_ - 17, H_ - 15), (-80, H_ - 15), (80, H_ - 15), (-80, 14), (80, 14)):
        g = front.group(d=B(lambda f, p=wall(x, y, D_): at(f, *p), keys))
        g.fill(ell(0, 0, 6.5), SILVER.dark)
        g.fill(ell(-1.2, -1.6, 3.8), "#ffffff")
    for x in (-82, 82):
        # Stones that stand out of the wall: they slide a little against it.
        jewel(front.group(d=B(lambda f, p=wall(x, 78, D_ + 7): at(f, *p), keys)), 0, 0, 17, "#23e5cf")
    # The lock hangs from the rim, a thick plate; its tongue goes up with the lid.
    shield = poly((-34, -26), (34, -26), (34, 34), (0, 58), (-34, 34), r=10)

    def plate3(path, z, y0=24):
        return Morph(lambda f: path.map(lambda x, y: at(f, x, y0 + y, D_ + z)), keys)
    for z in (2, 7, 12):
        front.stroke(plate3(shield, z), GOLD.dark, 15)
    front.fill([plate3(shield, z) for z in (2, 7)], GOLD.side[0])
    lock = plate3(shield, 12)
    x0, y0, x1, y1 = lock.bbox()
    front.paint(lock, lin((x0, y0), (x1, y1), *GOLD.fill), (GOLD.hi, 90, 4))
    front.fill([plate3(ell(0, 2, 10), 12), plate3(poly((-5, 4), (5, 4), (8, 30), (-8, 30)), 12)], GOLD.dark)
    if t.enters:
        tongue = front.group(d=B(frozen(lambda f: tuple(p - q for p, q in zip(on(f, 0, 0), at(f, 0, 0, D_))), shown_out), flips), o=B(lambda f: 100 if theta(f) < 26 else 0, 1))
        tg = Morph(frozen(lambda f: poly((-19, -24), (19, -24), (17, 25), (0, 34), (-17, 25), r=7).map(lambda x, y: at(f, x, y, D_ + 16)), lambda f: f <= out), keys)
        tongue.paint(tg, (GOLD.dark, 100, 13), lin((220, 250), (270, 330), *GOLD.fill), (GOLD.hi, 90, 4))
        leak = t.layer("leak", root, o=B(lambda f: 100 * during(f, out - 6, out + 16, 6), 2))
        glow(leak, (246, 296), 170, "#ffe27a", 0.7)
        for i, x in enumerate((60, 150, 260, 360, 420)):
            mote(t, [(x, 270 - i % 2 * 12), (x - 18 + 9 * i, 226), (x - 26 + 13 * i, 190)], out + 4 + i % 3, out + 30 + i % 4, 6, ("#ffe27a", "#ffffff")[i % 2], parent=root)
        spark(t, 262, 152, 124, 42, parent=root, dur=40)
    else:
        shine(front, a, a.bbox(), 88, 134, 0.4)
        spark(t, 262, 152, 14, 42, parent=root, dur=40)
        spark(t, 334, 190, 70, 36, parent=root, dur=40)
        spark(t, 158, 196, 128, 38, parent=root, dur=40)
