"""The four high ratio cups. Each comes in one move with what its number earns (five stars, a heap of gold,
a diamond among crystals, wings and a flame), then stands and turns a little, all of a piece."""
from space import *  # noqa: F403
from art import trophy

ICE = Mat(["#1c4f9c", "#3f86d8", "#1c4f9c"], ["#e9fbff", "#8fdcff", "#3f9cf0"], "#ffffff", "#1f5fb8",
          ramp=["#1b56b8", "#2f8cec", "#4fb0ff", "#8fdcff", "#d8f7ff", "#ffffff"])
LEAN = 15       # the handles are not quite square to the sign: one is always nearer to the eye


def plate_of(label, y, a, b):
    if label in ("X5", "X50"):
        return poly((CX - a, y), (CX - a * 0.72, y - b), (CX + a * 0.72, y - b), (CX + a, y), (CX + a * 0.72, y + b), (CX - a * 0.72, y + b), r=15)
    return poly((CX - a, y - b), (CX, y - b + 5), (CX + a, y - b), (CX + a - 13, y + b - 12), (CX, y + b + 19), (CX - a + 13, y + b - 12), r=14)


class Goblet:
    """A cup in two acts: the solid `s` (`Turned`) everything hangs on, and its layers from the back to the front.
    Draw it in that order: stand, back, bowl, sign, rim, front."""

    def __init__(self, t, mat, base, accent, prof, stem, spin=-270, turn=15, swing=0.0):
        self.t, self.mat, self.accent, self.prof, self.stem = t, mat, accent, prof, stem
        # It is thrown up spinning, seen from above, lands and comes round to the front.
        yaw = add(come(t, (0, spin, "go"), (68, 7), (92, 0), (END, 0)), t.live(sway(turn)))
        pitch = come(t, (0, 34), (14, 34), (48, 8), (64, 12.5), (80, PITCH), (END, PITCH))
        up = come(t, (0, 16, "out"), (22, -12, "in"), (42, 0), (END, 0))
        size = come(t, (0, 0.0, "out"), (22, 0.88), (42, 1), (END, 1))
        land = come(t, (0, 0), (34, -0.04), (42, -0.05, "out"), (47, 0.085), (59, -0.03), (72, 0.012), (86, 0), (END, 0))
        self.step = grid(t, yaw)
        self.s = Turned(yaw, pitch, step=self.step)
        if t.enters:
            shadow_of(t, 484, 128, height=lambda f: up(f) - 150 * (1 - size(f)))
        else:
            shadow_of(t, 484, 128)
        self.root = pose(t, "body", None, (CX, 476), d=lambda f: (0, up(f)), k=size, squash=land)
        self._stand(base)

    def layer(self, name, **kw):
        return self.t.layer(name, self.root, pivot=(CX, 476), **kw)

    def disc(self, g, r, y, h, out=4, mat=None):
        """A flat metal ring round the axis: its side and its top."""
        m = mat or self.mat
        self.s.metal(g, [(r, y, 0), (r + out, y + h, 0)], m, up=0, down=0.25, strips=False)
        g.paint(self.s.ring(r, y), lin((CX - r, y - 9), (CX + r, y + 9), *m.fill[::-1]), (lin((CX - r, y), (CX + r, y), *m.line), 100, 5))
        if r > 40:
            g.stroke(self.s.half(r - 4, y, True, 20, 160), m.hi, 2.6, o=80)

    def _stand(self, base):
        g, s, m = self.layer("stand"), self.s, enamel(base)
        r, y = self.stem[-1][0] + 24, self.stem[-1][1]

        def plaque(i, h, lay):
            # The front face carries a plate, the two beside it a stud.
            if i == 1:
                p = rrect(-30, -10, 60, 20, 5)
                h.paint(lay(p), (self.mat.dark, 100, 9), lin((CX - 32, y + 34), (CX + 32, y + 58), *self.mat.fill[:6]), (self.mat.hi, 80, 2))
        solid3(g, prism(8, r, r + 8, -22, 22), s.view(y + 45), m, step=self.step, on=plaque, gain=1.1, level=0.2, edge_o=60, edge=2.6, gloss_=0.3)
        self.disc(g, self.stem[-1][0] + 9, y, 14)
        st = s.metal(g, self.stem, self.mat, up=0, down=0.1)
        b = st.bbox()
        g.fill(st, lin((0, b[1]), (0, b[3]), (0, self.mat.lo, 0.75), (0.4, self.mat.lo, 0), (1, self.mat.lo, 0.1)))
        for yy, rr in ((325, 29), (353, 26)):
            self.disc(g, rr, yy, 8, 2)
        # Three stones round the knot: as one goes, the next comes.
        for az in (-120, 0, 120):
            j = s.spot(g, 30, 339 + 6, az)
            jewel(j, CX, 339 + 6, 12, self.accent, self.mat, 1.1)

    def back(self, handles=None, w=17, flap=None):
        """What stands behind the bowl; the near handle waits for `front`."""
        self.near = Group()
        self.rear = self.layer("back")
        if handles:
            self.s.handles(self.rear, self.near, handles, self.mat, w, 90 + LEAN, flap)
        return self.rear

    def bowl(self, extra=None, glints=()):
        g = self.g = self.layer("bowl")
        self.sh = self.s.metal(g, self.prof, self.mat, deep=True)
        if extra:
            extra(g, self.sh)
        self.s.meridians(g, self.prof, 10, 218, self.prof[-1][1] - 8, self.mat.dark, 58, 4.2)
        for a, b in glints:
            shine(g, self.sh, self.sh.bbox(), a, b, 0.55)
        return g

    def sign(self, label, size, y, a, b):
        """The enamel sign, bent to the bowl."""
        g = self.g.group(o=self.s.facing(0, 30))
        r, m, c = radius(self.prof), self.mat, self.accent
        g.paint(self.s.wrap(plate_of(label, y, a, b), r),
                (mix(m.dark, "#000000", 0.2), 45, 20), (lin((CX - a, y - b), (CX + a, y + b), m.hi, m.fill[1], m.lo, m.hi), 100, 11),
                lin((CX, y - b), (CX, y + b), (0, tone(c, -0.10)), (0.46, c), (0.47, tone(c, -0.09)), (1, tone(c, -0.25, 1, 14))))
        ls = text(label, FONT, size, CX, y, -4)
        box_ = (CX - a * 0.75, y - b * 0.6, CX + a * 0.75, y + b * 0.6)
        g.paint(self.s.wrap(ls, r), (mix(m.dark, "#000000", 0.16), 100, 11), lin(*diag(box_, 62), *[mix(q, m.hi, 0.42) for q in m.fill]),
                (lin(*diag(box_, 62), (0, m.hi, 1), (0.45, m.hi, 0.7), (1, m.hi, 0.1)), 100, 2.4))

    def rim(self, inside):
        self.s.bowl(self.g, self.prof[0][1], self.prof[0][0], self.mat, inside)

    def front(self, lip_=False):
        """The near lip over what stands in the cup, and the near handle over all of it."""
        g = self.layer("front")
        if lip_:
            self.s.lip(g, self.prof[0][1], self.prof[0][0], self.mat)
        g.items += self.near.items
        return g


def stone_star(g, mat, colour, R=19, flash=None):
    """An enamel star in a metal edge, about (CX, 0)."""
    p, m = star(CX, 0, R, R * 0.5, 5, round_out=3), enamel(colour)
    g.paint(p, (mat.dark, 100, 13), (lin((CX - R, -R), (CX + R, R), mat.hi, mat.fill[1], mat.lo, mat.hi), 100, 7), lin((CX - R, -R), (CX + R, R), *m.fill))
    if flash:
        g.fill(p, "#ffffff", o=flash)


@trophy("ratio_5", fit=(1.03, (256, 498)), acts=True)
def ratio_5(t):
    """Fivefold: a silver cup comes down spinning, and five stars light up on its brow, one after another."""
    c = Goblet(t, SILVER, "#2c56b0", "#3553ed", [(120, 92, 0), (116, 178), (96, 252), (24, 308, 0)],
               [(20, 296, 0), (30, 318), (17, 340), (60, 388, 0)])
    c.back([(112, 118), (150, 78), (186, 112), (160, 178), (150, 222), (104, 238)], 15)
    g = c.bowl(glints=((104, 160),) if t.enters else ((20, 84),))
    c.sign("X5", 74, 212, 76, 46)
    r = radius(c.prof)
    for i in range(5):
        az, born = 23 * (i - 2), 70 + 9 * i
        size = come(t, (0, 0), (born, 0, "out"), (born + 8, 1.3), (born + 18, 0.94), (born + 26, 1), (END, 1))
        flash = K((0, 0), (born, 0, "out"), (born + 5, 90), (born + 26, 0), (END, 0)) if t.enters else \
            K((0, 0), (36 + 12 * i, 0, "soft"), (52 + 12 * i, 70, "soft"), (76 + 12 * i, 0), (END, 0))
        h = c.s.spot(g, r(136), 140, az).group(pivot=(CX, 0), d=(0, 140), s=B(lambda f, z=size: (100 * z(f),) * 2, 2))
        stone_star(h, SILVER, "#2f7bff", 18, flash)
        if t.enters:
            x, y, _ = c.s.at(born + 4, r(136), 140 - r(136) * sin(PITCH), az)
            spark(t, x, y, born, 30, parent=c.root, dur=26, drift=(0, 0))
    c.rim("#4b5a78")
    front = c.front()
    if not t.enters:
        spark(t, 150, 104, 66, 34, parent=front, dur=40)
        spark(t, 338, 262, 118, 30, parent=front, dur=40)


@trophy("ratio_10", fit=(1.0, (256, 498)), acts=True)
def ratio_10(t):
    """Tenfold: the gold cup lands, the coins well up in it to the brim, and it stays full."""
    c = Goblet(t, GOLD, "#a01a3c", "#f82450", [(130, 98, 0), (124, 190), (98, 262), (24, 312, 0)],
               [(20, 300, 0), (33, 322), (18, 344), (64, 388, 0)], spin=270)
    s, r = c.s, radius(c.prof)
    c.back([(122, 128), (158, 74), (198, 100), (182, 160), (150, 190), (162, 226), (108, 246)], 16)

    def belt(g, sh):
        # Two gold wires with rubies between them, all the way round.
        for y in (132, 160):
            g.stroke(s.half(r(y) + 1, y - r(y) * sin(PITCH), True, 0, 180), GOLD.dark, 7)
            g.stroke(s.half(r(y) + 1, y - r(y) * sin(PITCH) - 1, True, 6, 174), GOLD.hi, 2.6)
        for i in range(12):
            q = s.spot(g, r(146), 146, 30 * i)
            col = ("#ff3550", "#2fbf7a")[i % 2]
            q.fill(ell(CX, 146, 12), GOLD.dark)
            q.fill(ell(CX, 146, 8.5), rad((CX - 3, 143), 13, (0, "#ffffff"), (0.35, tone(col, 0.1)), (1, tone(col, -0.2))))
    g = c.bowl(belt, glints=() if t.enters else ((24, 90),))
    c.sign("X10", 62, 216, 82, 43)
    c.rim("#8a4606")
    # The gold is a heap inside the cup; it rises from below the rim.
    rise = come(t, (0, 92), (50, 92), (78, -7), (92, 3), (104, 0), (END, 0))
    heap = c.layer("heap")
    heap.mask = join(arc(CX, 99, 118, 118 * sin(PITCH), 0, 180, 6), Path([(120, -20) * 3, (392, -20) * 3], False))
    up = heap.group(pivot=(CX, 98), d=B(lambda f: (0, rise(f)), 3), o=K((0, 0, "hold"), (48, 100, "hold"), (END, 100)) if t.enters else 100)
    under = Path([(CX - 116, 98) * 3, (CX, 62, CX - 64, 62, CX + 64, 62), (CX + 116, 98) * 3, (CX, 128, CX + 90, 124, CX - 90, 124)])
    up.fill(under, lin((CX, 62), (CX, 124), GOLD.dark, "#7a3a04"))
    rnd = random.Random(4)
    lying = [(92, 360 * i / 11 + 9, 4) for i in range(11)] + [(56, 360 * i / 7, 21) for i in range(7)] + [(20, 120 * i + 40, 34) for i in range(3)]
    lying.sort(key=lambda p: p[0] * cos(p[1]) + p[2] * 2.2)
    for d, az, h in lying:
        lean, turn = rnd.uniform(18, 40), az + rnd.uniform(-40, 40)
        n = (sin(lean) * sin(turn), -cos(lean), sin(lean) * cos(turn))
        disc(up, lambda f, d=d, az=az, h=h: s.at(f, d, 98 - h, az)[:2], n, 25, s.seen, GOLD, thick=7, step=None if t.enters else 15, w=8)
    for d, az, h, col, k, wild in ((62, 24, 34, "#ff2f55", 17, 20), (58, -58, 32, "#22c1a0", 14, 50)):
        solid3(up, gem(k), lambda f, d=d, az=az, h=h, wild=wild: View(s.yaw(f) + wild, s.pitch(f) + 14, 12, c=s.at(f, d, 98 - h, az)[:2]), enamel(col), w=9, edge=2, step=c.step, gain=1.5)
    front = c.front(True)
    if t.enters:
        # Three of them are in a hurry: up out of the cup and back.
        for i, (x, h, b) in enumerate(((-46, 44, 62), (38, 54, 66), (4, 36, 74))):
            e = b + 34
            l = t.layer("coin", c.root, pivot=(0, 0), ip=b, op=e, d=B(lambda f, x=x, h=h, b=b: (CX + x * (0.7 + 0.5 * (f - b) / 34), 92 - h * 4 * ((f - b) / 34) * (1 - (f - b) / 34)), 3, b, e),
                        s=B(lambda f, i=i: (100, 100 * max(abs(math.cos(f * 0.19 + i)), 0.16)), 2, b, e))
            coins(21)(l, 0)
        t.layers.remove(front)
        t.layers.append(front)
        spark(t, CX - 40, 60, 92, 34, parent=c.root, dur=40)
    else:
        spark(t, CX + 26, 62, 20, 34, parent=front, dur=40)
        spark(t, 146, 122, 92, 32, parent=front, dur=40)
        spark(t, 330, 268, 134, 30, parent=front, dur=40)


@trophy("ratio_50", fit=(0.89, (256, 498)), acts=True)
def ratio_50(t):
    """Fiftyfold: crystals grow up behind the cup and a diamond rises out of it; it hangs there and turns."""
    c = Goblet(t, PLAT, "#3a30a0", "#7245fa", [(128, 98, 0), (123, 188), (98, 260), (24, 310, 0)],
               [(20, 298, 0), (32, 320), (18, 342), (62, 388, 0)], spin=-270)
    s, r = c.s, radius(c.prof)
    rear = c.back()
    ice = [Mat([d], [a, b], "#ffffff", d, None, ramp) for d, a, b, ramp in (
        ("#3a3ab4", "#8ff0ff", "#4e6cf0", ["#3436a8", "#4a62e8", "#3fa6ff", "#7be4ff", "#d2fbff", "#ffffff"]),
        ("#5a2fb0", "#d9b8ff", "#7c4cf0", ["#4a2aa6", "#6a48e0", "#9a78ff", "#c4a8ff", "#ecdcff", "#ffffff"]))]
    # (azimuth, how far it leans out, length, radius, colour), the farthest first.
    grown = [(180, 0, 205, 25, 0), (152, 20, 236, 27, 1), (208, 20, 236, 27, 0), (128, 40, 226, 28, 0), (232, 40, 226, 28, 1),
             (110, 66, 172, 25, 1), (250, 66, 172, 25, 0)]
    for i, (az, lean, long, wide, m) in enumerate(grown):
        side = sin(az)
        root = (66 * side, 262 - 26 * (i // 5 == 0), 66 * cos(az) * 0.6)
        out = abs(side) and (1 if side > 0 else -1)
        faces = crystal((sin(lean) * out, -cos(lean), -0.16), long, wide, n=5)
        b = 54 + 5 * [0, 2, 1, 4, 3, 6, 5][i]
        grow = come(t, (0, 0.0), (b, 0.0, "out"), (b + 15, 1.07), (b + 27, 0.985), (b + 38, 1), (END, 1))
        at = s.xyz(0 if not t.enters else 92, *root)
        solid3(rear.group(pivot=at, s=B(lambda f, z=grow: (100 * z(f),) * 2, 3)), faces, lambda f, root=root: View(s.yaw(f), s.pitch(f), c=s.xyz(f, *root)),
               ice[m], w=13, edge=2.6, step=late(c.step, 54, 68, 7), edge_o=85, gain=1.25, level=0.36)

    def belt(g, sh):
        for i in range(12):
            q = s.spot(g, r(136), 136, 30 * i)
            p = poly((CX, 120), (CX + 12, 136), (CX, 152), (CX - 12, 136), r=2)
            q.paint(p, (PLAT.dark, 100, 9), lin((CX - 10, 124), (CX + 10, 150), "#ffffff", ("#8fe0ff", "#c9b4ff")[i % 2], ("#2f8cf0", "#7a52e8")[i % 2]))
    c.bowl(belt, glints=() if t.enters else ((20, 90),))
    c.sign("X50", 62, 212, 80, 43)
    c.rim("#26348f")
    high = come(t, (0, 150), (58, 150), (90, -12), (108, 4), (124, 0), (END, 0))
    size = come(t, (0, 0.5), (58, 0.62), (88, 1), (END, 1))
    float_ = add(high, t.live(lambda f: 4 * math.sin(TAU * f / END)))
    # It turns by an eighth in a loop, and comes to that pace from a fast spin.
    way = add(come(t, (0, -230), (58, -230, "out"), (140, 0), (END, 0)), lambda f: 45 * (f - (END if t.enters else 0)) / END + 10)
    g = c.layer("diamond", o=K((0, 0, "hold"), (56, 100, "hold"), (END, 100)) if t.enters else 100)
    if t.enters:
        g.mask = join(arc(CX, 99, 116, 116 * sin(PITCH), 0, 180, 6), Path([(60, -120) * 3, (452, -120) * 3], False))
    glow(g.group(pivot=(CX, 26), d=B(lambda f: (0, float_(f)), 4)), (CX, 26), 112, "#8fdcff", 0.5)
    solid3(g, cut_stone(), lambda f: View(way(f), 20, c=(CX, 26 + float_(f)), k=58 * size(f)), ICE, w=14, edge=2.2,
           step=[56, *range(58, 93, 5), 104, *range(116, END, 13), END] if t.enters else 9, gain=1.5, level=0.42, edge_o=80)
    front = c.front(True)
    if t.enters:
        spark(t, CX - 34, 0, 96, 40, parent=front, tint="#8fdcff")
    else:
        spark(t, CX - 34, 0, 30, 36, parent=front, tint="#8fdcff")
        spark(t, 150, 128, 84, 32, parent=front, dur=40)
        spark(t, 336, 262, 128, 32, parent=front, dur=40)


@trophy("ratio_100", fit=(0.86, (256, 498)), acts=True)
def ratio_100(t):
    """A hundredfold: the cup lands with its wings folded, opens them, and the fire in it lights up."""
    c = Goblet(t, PLAT, "#2a3aa8", "#0f99ff", [(136, 92, 0), (130, 188), (102, 264), (24, 314, 0)],
               [(20, 302, 0), (34, 324), (19, 346), (70, 388, 0)], spin=270)
    s, r = c.s, radius(c.prof)
    roar = come(t, (0, 0.0), (74, 0.0, "out"), (90, 1.14), (106, 0.92), (124, 1), (END, 1))
    rear = c.back()
    glow(rear.group(pivot=(CX, 66), s=B(lambda f: (100 * roar(f),) * 2, 4)), (CX, 66), 165, "#4fa8ff", 0.5)
    # A ring of nine stars goes round it, one place on in a loop.
    reach = come(t, (0, 0.3), (66, 0.3, "out"), (92, 1.05), (108, 1), (END, 1))
    whirl = add(come(t, (0, -200), (66, -200, "out"), (140, 0), (END, 0)), lambda f: 40 * (f - (END if t.enters else 0)) / END)

    def beats(n):
        return [66, *range(68, 100, n), *range(100, END, 2 * n), END] if t.enters else n

    def ring_of_stars(front):
        for i in range(9):
            def ang(f, i=i):
                return 40 * i + whirl(f) + 20
            near = B(lambda f, ang=ang: 100 if (cos(ang(f)) > 0) == front and (reach(f) > 0.4) else 0, 1)
            if not any(near.fn(f) for f in range(END + 1)):
                continue
            l = t.layer("star", c.root, pivot=(0, 0), d=B(lambda f, ang=ang: (CX + 222 * reach(f) * sin(ang(f)), 268 + 46 * reach(f) * cos(ang(f))), beats(5)),
                        s=B(lambda f, ang=ang: ((80 + 22 * cos(ang(f))) * clamp(reach(f) * 1.4 - 0.42),) * 2, beats(6)), o=near, r=K((0, 0), (END, 72)))
            p = star(0, 0, 24, 11, 5, round_out=3, round_in=1)
            l.paint(p, (GOLD.dark, 100, 12), lin((-20, -20), (20, 20), *GOLD.fill[1:6]))
    ring_of_stars(False)
    # The wings stand on hinges at the sides of the bowl; `fold` is how far they are swept back.
    fold = add(come(t, (0, 86), (58, 86, "go"), (80, 2), (94, 30), (110, 22), (END, 22)), t.live(sway(7, 2)))
    spring = come(t, (0, 0.0), (54, 0.0, "out"), (66, 1), (END, 1))
    wings = c.layer("wings", o=100)

    def wing(side):
        def on(path):
            def now(f):
                a = fold(f)
                return path.map(lambda u, v: s.xyz(f, side * (112 + u * cos(a)), 214 - v, -u * sin(a)))
            return Morph(now, late(c.step, 54, 100, 7))
        g = wings.group(pivot=(CX + side * 100, 214), s=B(lambda f: (100 * spring(f),) * 2, 3))
        for i in range(5):
            tip = [(118, 58), (142, 98), (156, 140), (158, 182), (146, 222)][i]
            low, high = (8, -14 + 6 * i), (2, 18 + 8 * i)
            f_ = Path([(*low, *low, tip[0] * 0.6, tip[1] * 0.32 - 12), (*tip, tip[0] * 1.06, tip[1] * 0.72, tip[0] * 0.8, tip[1] * 0.92), (*high, tip[0] * 0.36, tip[1] * 0.62 + 12, *high)])
            p = on(f_)
            x0, y0, x1, y1 = p.bbox()
            a, b = ((x0, y0), (x1, y1)) if side < 0 else ((x1, y0), (x0, y1))
            g.paint(p, (GOLD.dark, 100, 13), lin(a, b, *GOLD.fill), (GOLD.hi, 60, 2.4))
            g.stroke(on(Path([(*high, *high, tip[0] * 0.3, tip[1] * 0.42 + 10), (tip[0] * 0.86, tip[1] * 0.84, tip[0] * 0.62, tip[1] * 0.66, *tip)], False)), GOLD.line[1], 3, o=80)
        for i, (u, v, k) in enumerate(((44, 48, 23), (30, 76, 21), (22, 20, 21))):
            p = on(ell(u, v, k * 1.25, k * 0.8, 40))
            g.paint(p, (GOLD.dark, 100, 11), lin(*[(p.bbox()[j], p.bbox()[j + 1]) for j in (0, 2)], *GOLD.fill[3:]), (GOLD.hi, 70, 2.4))
    for side in (-1, 1):
        wing(side)

    def dress(g, sh):
        for y, w in ((143, 13), (284, 12)):
            q = s.half(r(y) + 1, y - r(y) * sin(PITCH), True)
            g.stroke(q, GOLD.dark, w + 9, cap=1)
            g.stroke(q, lin((CX - r(y), 0), (CX + r(y), 0), *round_bands(GOLD)), w, cap=1)
        for i in range(12):
            q = s.spot(g, r(143) + 1, 143, 30 * i)
            col = ("#ff3550", "#34c77b")[i % 2]
            q.fill(ell(CX, 143, 12.5), GOLD.dark)
            q.fill(ell(CX, 143, 9), rad((CX - 3, 140), 13, (0, "#ffffff"), (0.35, tone(col, 0.1)), (1, tone(col, -0.2))))
    c.bowl(dress, glints=() if t.enters else ((24, 96),))
    c.sign("X100", 52, 215, 88, 41)
    c.rim("#141d66")
    fire = c.layer("fire")
    fire.tr.update(pivot=(CX, 104), s=B(lambda f: (100 * (0.4 + 0.6 * roar(f)) if roar(f) > 0.02 else 0, 100 * roar(f)), 3))
    for x, w, h, lean, seed in ((-46, 64, 78, -10, 0.5), (46, 64, 82, 10, 0.8), (0, 100, 124, 0, 0.15)):
        flame(fire, CX + x, 98, w, h, BLUE_FIRE, seed=seed, lean=lean, cycles=2, halo=False, step=[74, *range(80, END, 7), END] if t.enters else 7)
    front = c.front(True)
    ring_of_stars(True)
    if t.enters:
        for i, x in enumerate((-58, 52, -20)):
            mote(t, [(CX + x * 0.5, 70), (CX + x, 30), (CX + x * 1.25, 0)], 80 + 5 * i, 112 + 5 * i, 6, ("#8be4ff", "#ffffff")[i % 2], parent=c.root)
    else:
        for i in range(3):
            mote(t, [(CX - 40 + 41 * i, 34), (CX - 34 + 38 * i, 6), (CX - 44 + 41 * i, -22)], 20 + 48 * i, 62 + 48 * i, 5, ("#8be4ff", "#ffffff", "#4fa8ff")[i], parent=front)
        spark(t, 146, 128, 60, 32, parent=front, dur=40)
        spark(t, 340, 268, 126, 32, parent=front, dur=40)
