"""The first of the ratio cups, X2: the little sister of the four in goblets.py, made of the same `Goblet`."""
from space import *  # noqa: F403
from art import trophy
from art.goblets import Goblet

HOP, JOIN = 44, 90      # the twin steps out from behind the cup; the two are one again


class Twin(Goblet):
    """A cup that is one of two while it comes. side: -1 the first, 1 its double, which lives from HOP to JOIN."""

    def __init__(self, t, side, mat, base, accent, prof, stem):
        self.t, self.mat, self.accent, self.prof, self.stem, self.first = t, mat, accent, prof, stem, len(t.layers)
        yaw = add(come(t, (0, -300, "go"), (HOP, 0), (HOP + 18, 16 * side), (JOIN - 18, 16 * side), (JOIN + 2, 0), (END, 0)), t.live(sway(15)))
        pitch = come(t, (0, 34), (10, 34), (32, 9), (44, PITCH), (END, PITCH)) if side < 0 else (lambda f: PITCH)
        small = 0.57
        size = come(t, (0, 0.0, "out"), (20, 0.54), (32, small), (JOIN - 13, small), (JOIN + 12, 1.025), (JOIN + 24, 0.992), (JOIN + 32, 1), (END, 1))
        apart = come(t, (0, 0), (HOP, 0), (HOP + 18, 1), (JOIN - 18, 1), (JOIN, 0), (END, 0))

        def hop(f, a, b, h):
            k = (f - a) / (b - a)
            return -4 * h * k * (1 - k) if t.enters and 0 < k < 1 else 0.0
        high = come(t, (0, 0, "out"), (17, -74, "in"), (32, 0), (END, 0))
        up = (lambda f: high(f) + hop(f, HOP, HOP + 18, 30) + hop(f, JOIN - 18, JOIN + 7, 40))
        land = come(t, (0, 0), (27, -0.05), (32, -0.05, "out"), (36, 0.08), (HOP - 1, 0.03), (HOP + 5, -0.05), (HOP + 17, -0.03, "out"), (HOP + 21, 0.08), (HOP + 28, 0),
                    (JOIN - 20, 0.06), (JOIN - 13, -0.06), (JOIN + 5, -0.025, "out"), (JOIN + 11, 0.075), (JOIN + 24, -0.026), (JOIN + 36, 0.01), (JOIN + 48, 0), (END, 0))
        busy = [*range(0, 33, 4), 38, HOP, *range(HOP + 4, HOP + 19, 5), HOP + 23, JOIN - 18, JOIN - 13, JOIN - 8, JOIN - 3, JOIN + 2]
        if not t.enters:
            self.step = swing()
        elif side < 0:
            self.step = Glide([*busy, 104, 118, 134, 150, 165], yaw, JOIN + 2)
        else:
            self.step = Glide([f for f in busy if HOP <= f <= JOIN], yaw, JOIN + 2)
        self.s = Turned(yaw, pitch, step=self.step)
        self.shadow = shadow_of(t, 484, 128, height=lambda f: up(f) - 150 * (1 - size(f)))
        if t.enters:
            self.shadow.tr["d"] = B(lambda f: (side * 112 * apart(f), 0), 3)
        self.root = pose(t, "body", None, (CX, 476), d=lambda f: (side * 112 * apart(f), up(f)), k=size, squash=land)
        self._stand(base)

    def only(self, a, b):
        """Everything of it lives from a to b."""
        for l in self.t.layers[self.first:]:
            l.ip, l.op = a, b

    def sign(self, label, size, y, a, b):
        """An oval of enamel, bent to the bowl."""
        g = self.g.group(o=self.s.facing(0, 30))
        r, m, c = radius(self.prof), self.mat, self.accent
        g.paint(self.s.wrap(ell(CX, y, a, b), r),
                (mix(m.dark, "#000000", 0.2), 45, 20), (lin((CX - a, y - b), (CX + a, y + b), m.hi, m.fill[1], m.lo, m.hi), 100, 11),
                lin((CX, y - b), (CX, y + b), (0, tone(c, -0.10)), (0.46, c), (0.47, tone(c, -0.09)), (1, tone(c, -0.25, 1, 14))))
        ls = text(label, FONT, size, CX, y, -4)
        box_ = (CX - a * 0.75, y - b * 0.6, CX + a * 0.75, y + b * 0.6)
        g.paint(self.s.wrap(ls, r), (mix(m.dark, "#000000", 0.16), 100, 11), lin(*diag(box_, 62), *[mix(q, m.hi, 0.42) for q in m.fill]),
                (lin(*diag(box_, 62), (0, m.hi, 1), (0.45, m.hi, 0.7), (1, m.hi, 0.1)), 100, 2.4))


@trophy("ratio_2", fit=(1.05, (256, 498)), acts=True)
def ratio_2(t):
    """Twice over: a small cup lands, its double steps out from behind it, and the two leap together into one twice the size."""
    if t.enters:
        burst(t, None, (CX, 230), 2, JOIN + 5, stars(19, GOLD), power=236, up=0.92, spread_=400, dur=50, fall=0.42, seed=4, stagger=0.3)

    def one(side):
        c = Twin(t, side, BRONZE, "#4a3560", "#17bdc3", [(120, 98, 0), (116, 186), (94, 258), (24, 312, 0)], [(20, 300, 0), (31, 322), (17, 344), (60, 388, 0)])
        c.back([(112, 126), (154, 96), (186, 132), (166, 190), (134, 236), (98, 252)], 17)
        s, r = c.s, radius(c.prof)

        def belt(g, sh):
            # Two wires round the brow, one for each time.
            for y in (138, 154):
                g.stroke(s.half(r(y) + 1, y - r(y) * sin(PITCH), True, 0, 180), BRONZE.dark, 8)
                g.stroke(s.half(r(y) + 1, y - r(y) * sin(PITCH) - 1, True, 6, 174), BRONZE.hi, 3)
        c.bowl(belt, glints=() if t.enters else ((20, 86),))
        c.sign("X2", 76, 222, 76, 48)
        c.rim("#5a240a")
        return c, c.front()
    if t.enters:
        one(1)[0].only(HOP, JOIN)
    c, front = one(-1)
    if t.enters:
        spark(t, CX - 100, 116, JOIN + 18, 36, parent=front, dur=40)
    else:
        spark(t, 152, 112, 70, 34, parent=front, dur=40)
        spark(t, 336, 268, 124, 30, parent=front, dur=40)
