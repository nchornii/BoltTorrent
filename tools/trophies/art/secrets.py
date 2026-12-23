"""The secret ones, and the covered trophy that stands for a secret not found yet. A bird rises out of an egg
in the fire, a seed lands like a hero, a flower opens over a pond, two sparks draw a ring for a bolt, a globe
tumbles in with a storm inside, and a cloth falls over something unseen."""
from space import *  # noqa: F403
from art import trophy


def beats(t, *busy, rest=9):
    """The frames to write a motion at: every `rest`-th, and in the entrance finer from t0 to t1: (t0, t1, step)."""
    if not t.enters:
        return list(range(0, END + 1, rest))
    fine = {f for a, b, s in busy for f in (*range(a, b, s), b)}
    return sorted(fine | {f for f in range(0, END + 1, rest) if not any(a < f < b for a, b, _ in busy)} | {END})


def once(fn):
    """A function of the frame that is worked out once for each frame."""
    seen = {}

    def at(f):
        if f not in seen:
            seen[f] = fn(f)
        return seen[f]
    return at


class Ball:
    """A round thing whose front is drawn flat: a head, a breast. As it turns by `yaw` (to the right) and nods by `nod`
    (down), all that is on it slides over the ball: what is nearer to the eye goes farther, the side that turns away narrows."""

    def __init__(self, cx, cy, rx, ry, yaw, nod=None, deep=None, step=9):
        self.cx, self.cy, self.rx, self.ry, self.yaw, self.nod = cx, cy, rx, ry, yaw, nod or (lambda f: 0.0)
        self.deep, self.step = deep or min(rx, ry), step

    def at(self, f, x, y, out=0.0):
        """Where the point (x, y) of the drawing is; `out`: how far it stands off the ball."""
        dx, dy = x - self.cx, y - self.cy
        z = self.deep * math.sqrt(max(0.0, 1 - (dx / self.rx) ** 2 - (dy / self.ry) ** 2)) + out
        a, b = self.yaw(f), self.nod(f)
        return self.cx + dx * cos(a) + z * sin(a), self.cy + dy * cos(b) + (z * cos(a) - dx * sin(a)) * sin(b)

    def wrap(self, path, out=0.0, step=None):
        """A flat drawing on it, bent as the ball is."""
        if isinstance(path, (list, tuple)):
            return [self.wrap(p, out, step) for p in path]
        return Morph(lambda f: path.map(lambda x, y: self.at(f, x, y, out)), step or self.step)

    def spot(self, g, x, y, out=0.0, step=None, **kw):
        """A group on it for something small, drawn round (x, y)."""
        def size(f):
            (x0, _), (x1, _), (_, y0), (_, y1) = (self.at(f, x + i, y + j, out) for i, j in ((-3, 0), (3, 0), (0, -3), (0, 3)))
            return 100 * clamp((x1 - x0) / 6, 0.05, 1.3), 100 * clamp((y1 - y0) / 6, 0.05, 1.3)
        return g.group(pivot=(x, y), d=B(lambda f: tuple(a - b for a, b in zip(self.at(f, x, y, out), (x, y))), step or self.step), s=B(size, step or self.step), **kw)


@trophy("phoenix", fit=(0.90, (256, 264)), acts=True)
def phoenix(t):
    """A fire is lit, and when it burns low there is an egg in it; the egg cracks, the bird rises out of it and opens its wings."""
    out = 58                        # the shell flies apart
    nest = (256, 432)
    # 1: the wings are folded round it, 0: open, less than 0: thrown up.
    fold = come(t, (0, 1), (out + 6, 1, "go"), (out + 22, -0.26), (out + 38, 0.17), (out + 54, -0.05), (out + 68, 0), (END, 0))
    size = come(t, (0, 0.0), (out - 1, 0.0, "hold"), (out, 0.42, "out"), (out + 15, 0.93), (out + 34, 1), (END, 1))
    rise = come(t, (0, 14), (out, 14, "out"), (out + 14, 0), (out + 32, 11), (out + 50, -3), (out + 66, 0), (END, 0))
    draw = come(t, (0, 0), (out, -0.10), (out + 12, -0.05), (out + 26, 0.05), (out + 42, -0.015), (out + 58, 0), (END, 0))
    yaw = add(come(t, (0, 0), (out + 4, 0), (out + 22, -9), (out + 46, 5), (out + 70, 0), (END, 0)), t.live(sway(13)))
    breath = t.live(sway(0.013, 2))
    warm = come(t, (0, 0.0), (22, 1.1), (40, 0.7), (out - 2, 0.9, "out"), (out + 8, 1.5), (out + 40, 0.85), (END, 0.8))
    light = halo(t, (256, 262), 250, "#ff8a1e", 0.5, add(warm, t.live(sway(0.09, 2, 0.1))))
    light.tr["d"] = K((0, (0, 150)), (24, (0, 78)), (out, (0, 78)), (out + 24, (0, 0)), (END, (0, 0))) if t.enters else (0, 0)
    busy = beats(t, (out - 1, out, 1), (out + 3, out + 45, 3), (out + 45, out + 72, 5))
    slow = beats(t, (out - 1, out, 1), (out + 6, out + 72, 6))

    def fire(name, k, tongues, ip, op, core=True):
        """Tongues of flame on one foot; k(f): how high they stand."""
        g = t.layer(name, pivot=(256, 484), ip=ip, op=op, s=B(lambda f: (100 * (0.3 + 0.7 * k(f)) * smooth(k(f) * 9), 100 * k(f)), 3, ip, op))
        for x, w, h, lean, seed in tongues:
            flame(g, 256 + x, 484 - abs(x) * 0.06, w, h, seed=seed, lean=lean, step=[f for f in range(ip, op + 4, 4)], cycles=5, halo=False)
    def shards():
        """The shell goes to pieces where it stood, behind the bird; every piece keeps its curve."""
        for i, a in enumerate((-158, -118, -62, -20, 24, 158)):
            u, v, k, far, life = cos(a), sin(a), 1.35 - 0.12 * (i % 3), 126 + 20 * (i % 3), 44 + 5 * (i % 3)

            def go(f, life=life):
                return clamp((f - out + 1) / life)
            l = t.layer("shell", pivot=(0, 0), ip=out - 1, op=out - 1 + life,
                        d=B(lambda f, u=u, v=v, far=far, go=go: (256 + u * (52 + far * (1 - (1 - go(f)) ** 2.4)), 376 + v * (64 + far * (1 - (1 - go(f)) ** 2.4)) + 74 * go(f) ** 2), 4, out - 1, out - 1 + life),
                        r=B(lambda f, a=a, i=i, go=go: a + 90 + (-1) ** i * 210 * go(f), 6, out - 1, out - 1 + life),
                        s=B(lambda f, k=k, go=go: (100 * k * (1 - smooth((go(f) - 0.6) / 0.4)),) * 2, 4, out - 1, out - 1 + life))
            p = Path([(-25, 4, -25, 4, -17, -14), (24, 2, 15, -15, 24, 2), (12, 14) * 3, (3, 8) * 3, (-8, 20) * 3])
            l.stroke(p, "#7a0f08", 12)
            l.fill(p, lin((0, -14), (0, 18), "#ffb52e", "#f2551c", "#b3170c"))
            l.stroke(poly((-24, 5), (-8, 19), (3, 8), (12, 13), (23, 3), closed=False), "#ffe9a0", 3)

    if t.enters:
        fire("fire behind", keyed((0, 0), (9, 0.42), (13, 0.38), (24, 1.0), (30, 0.94), (42, 0.56), (out - 4, 0.62, "out"), (out + 8, 1.0, "in"), (out + 24, 0)),
             ((-74, 130, 250, -26, 0.5), (74, 130, 264, 26, 0.8), (0, 220, 392, 0, 0.15)), 0, out + 25)
        shards()

    root = pose(t, "bird", None, nest, d=lambda f: (0, rise(f) + t.live(sway(4, 1, 0.3))(f)), squash=add(draw, breath), k=size, step=busy)
    torso_ = Ball(256, 246, 50, 100, yaw, deep=42, step=slow)

    # The tail: long plumes, shut like a fan in the egg; they open after the wings do and swing out.
    whip = add(come(t, (0, 0), (out + 8, 0), (out + 22, 20), (out + 38, -15), (out + 56, 7), (out + 74, -2), (out + 88, 0), (END, 0)))
    for i, (a, l_, w, c0, c1) in enumerate(((-38, 158, 46, "#ff5a1c", "#ffb52e"), (38, 158, 46, "#ff5a1c", "#ffb52e"), (-19, 182, 50, "#ff7a1e", "#ffd23f"),
                                            (19, 182, 50, "#ff7a1e", "#ffd23f"), (0, 196, 54, "#ff9a2a", "#fff0a0"))):
        drift = t.live(sway(7, 1, 0.06 * a / 19 + 0.1))

        def plume(f, a=a, l_=l_, w=w, i=i, drift=drift):
            late_ = max(0.0, f - 3 - i)
            close = clamp(fold(late_), -0.3, 1)
            bend = (whip(late_) + drift(f)) * (1 if a >= 0 else 0.8) + a * 0.8 * (1 - 0.85 * close) - 0.5 * yaw(f)
            p = Path([(0, 0, -w * 0.42, l_ * 0.16, w * 0.42, l_ * 0.16), (w * 0.46 + bend * 0.5, l_ * 0.5, w * 0.6 + bend * 0.25, l_ * 0.30, w * 0.34 + bend * 0.8, l_ * 0.74),
                      (bend * 1.5, l_, bend * 1.2 + w * 0.1, l_ * 0.92, bend * 1.2 - w * 0.1, l_ * 0.92), (-w * 0.46 + bend * 0.5, l_ * 0.5, -w * 0.34 + bend * 0.8, l_ * 0.74, -w * 0.6 + bend * 0.25, l_ * 0.30)])
            return p.rot(-a * (1 - 0.8 * close) * cos(yaw(f) * 1.6), (0, 0)).move(256 - 14 * sin(yaw(f)), 306)
        g = t.layer("tail", root, pivot=(256, 318))
        m = Morph(plume, slow)
        g.paint(m, ("#a11d08", 100, 15), lin((256, 306), (256, 306 + l_), "#d8290f", c0, c1))
        g.stroke(m.inset(6), lin((236, 310), (276, 306 + l_), (0, "#fff0a0", 0.1), (1, "#fff6c4", 0.95)), 4)
        eye_ = B(lambda f, p=plume: ((p(f).pts[2][0] * 0.72 + p(f).pts[0][0] * 0.28) - 256, (p(f).pts[2][1] * 0.72 + p(f).pts[0][1] * 0.28) - 306), slow)
        d = g.group(pivot=(256, 306), d=eye_)
        d.fill(ell(256, 306, 12, 15), "#a11d08")
        d.fill(ell(256, 306, 7, 9.5), "#8be4ff" if i == 4 else "#fff6c4")

    red = enamel("#f2451c")
    torso = spline((256, 148), (296, 186), (306, 246), (284, 312), (256, 346), (228, 312), (206, 246), (216, 186))
    chest = spline((256, 196), (284, 224), (280, 276), (256, 312), (232, 276), (228, 224))
    b = t.layer("body", root)
    b.stroke(torso, "#8f1606", 16)
    b.fill(torso, lin((206, 150), (306, 340), "#ff8a3c", "#f2451c", "#c4200c"))
    front = torso_.spot(b, 256, 254)
    front.fill(chest, lin((256, 196), (256, 312), "#fff3a8", "#ffd23f", "#ff9a2a"))
    for y, row in ((228, (-10, 10)), (248, (-18, 0, 18)), (270, (-18, 0, 18)), (284, (-9, 9)), (297, (0,))):
        for x in row:
            x += 256
            front.stroke(Path([(x - 9, y) * 3, (x, y + 10, x - 8, y + 9, x + 8, y + 9), (x + 9, y) * 3], False), "#d8620c", 4, o=80)
    b.stroke(torso, "#8f1606", 7)

    def wing(s):
        """Three rows of feathers on one shoulder. Open, a wing is swept back by 24 degrees: the one that comes
        nearer widens, the other narrows. Shut, they lie across the breast."""
        sh = (256 + s * 40, 210)

        def place(f):
            shut = clamp(fold(f), 0, 1)
            return s * 40 * cos(yaw(f)) - 16 * sin(yaw(f)) - s * 40 - s * 16 * shut, 6 * shut
        w = t.null("shoulder", root, pivot=sh, d=B(place, slow), s=B(lambda f: (100 * cos(24 + s * yaw(f)) / cos(24), 100), slow))
        rows = ((7, 226, 53, 18, 118, ("#7d1348", "#ff2048", "#ff7917")), (6, 162, 51, 22, 114, ("#ba1042", "#ff6910", "#ffc324")), (4, 102, 48, 30, 108, ("#f54112", "#ffd639", "#ffffbd")))
        for r, (n, l_, wd, a0, a1, cols) in enumerate(rows):
            for j in range(n):
                k = j / (n - 1)
                a, shut = lerp(a1, a0, k), lerp(195, 174, k) - 2 * r
                ln = l_ * (1 - 0.46 * (1 - k) ** 1.2) * (1 - 0.14 * max(0, k - 0.75) * 4)
                # The whole wing lifts a little, the tips after the shoulder, and every feather stirs by itself.
                stir = t.live(add(sway(2.6, 1, -0.05 * k - 0.03 * r + 0.1), sway(0.9, 2, 0.31 * j + 0.17 * r)))

                def ang(f, a=a, shut=shut, k=k, r=r, stir=stir):
                    v = fold(max(0.0, f - 3 * k - 1.2 * r))
                    return s * ((shut - a) * v if v > 0 else (a - 60) * 0.5 * v + 105 * v) - s * stir(f)
                fe = t.layer("feather", w, pivot=sh, r=B(ang, busy))
                p = Path([(0, 0, -wd * 0.22, -ln * 0.1, wd * 0.22, -ln * 0.1), (wd * 0.5, -ln * 0.62, wd * 0.5, -ln * 0.3, wd * 0.5, -ln * 0.84), (-wd * 0.10, -ln, wd * 0.24, -ln * 0.98, -wd * 0.26, -ln * 0.93),
                          (-wd * 0.44, -ln * 0.56, -wd * 0.48, -ln * 0.78, -wd * 0.42, -ln * 0.3)]).rot(a, (0, 0))
                p = (p if s > 0 else p.map(lambda x, y: (-x, y))).move(*sh)
                e = p.pts[2][:2]
                fe.stroke(p, "#a11d08", 13)
                fe.fill(p, lin(sh, e, *cols))
                # Fire runs along it, out to the tip.
                heat = t.live(lambda f, j=j, r=r: 50 * max(0.0, math.sin(TAU * (2 * f / END - 0.16 * j - 0.22 * r + (0.4 if s > 0 else 0)))))
                fe.fill(p, lin(sh, e, (0.3, "#fff2a0", 0), (0.8, "#ffe26b", 0.75), (1, "#fffbd9", 1)), o=B(heat, beats(t, (0, 60, 60), rest=12)))
                fe.stroke(poly((lerp(sh[0], e[0], 0.35), lerp(sh[1], e[1], 0.35)), (lerp(sh[0], e[0], 0.9), lerp(sh[1], e[1], 0.9)), closed=False), "#fff3b8", 3.6, o=65)
    wing(-1)
    wing(1)
    # A ruff round the neck, over the shoulders the wings grow from. Its leaves lie on the breast and turn with it.
    ruff = t.layer("ruff", root, pivot=(256, 160), d=B(lambda f: (22 * sin(yaw(f)), 0), slow))
    for a, l_, wd in ((68, 74, 34), (-68, 74, 34), (46, 86, 40), (-46, 86, 40), (23, 82, 40), (-23, 82, 40), (0, 74, 42)):
        g = ruff.group(pivot=(256, 160), r=B(lambda f, a=a: a * (-0.22 * clamp(fold(max(0.0, f - 3)), -1, 1)) + 0.12 * whip(max(0.0, f - 4)) - 0.42 * yaw(f) * cos(a), slow))
        p = leaf(256, 160, 180 + a, l_, wd)
        g.stroke(p, "#a11d08", 12)
        g.fill(p, lin((256, 160), p.pts[1][:2], "#d8290f", "#ff7a1e", "#ffd23f"))
        g.stroke(p.inset(4), lin((256, 170), p.pts[1][:2], (0, "#fff6c4", 0), (1, "#fff6c4", 0.9)), 3)
    stone = torso_.spot(t.layer("stone", root), 256, 250, 16)
    jewel(stone, 256, 250, 22, "#fb1844", GOLD, 1.24)
    stone.fill(spark_path(29, 0.20).move(256, 250), "#fffeb5", o=B(add(come(t, (0, 90), (out + 40, 90), (out + 80, 34), (END, 34)), t.live(sway(16, 2))), slow))

    bow = add(come(t, (0, 30), (out, 30, "out"), (out + 16, -9), (out + 34, 6), (out + 50, -2), (out + 64, 0), (END, 0)), t.live(sway(1.6, 2, -0.08)))
    # The eyes are shut in the egg and open wide when it is out; in the calm they blink once.
    lids = keyed((0, 0.07), (out + 14, 0.07), (out + 22, 1.14), (out + 40, 1), (END, 1)) if t.enters else keyed((0, 1), (112, 1), (116, 0.07), (120, 0.07), (126, 1), (END, 1))
    nod = t.null("nod", root, pivot=(256, 176), d=B(lambda f: (0, bow(f)), slow))
    face = add(lambda f: 1.15 * yaw(f), t.live(sway(3, 1, -0.04)))
    skull = Ball(256, 142, 62, 52, face, deep=54, step=slow)
    c = t.layer("crest", nod, d=B(lambda f: (8 * sin(face(f)), 0), slow))
    for i, (a, l_) in enumerate(((-36, 70), (-12, 88), (12, 92), (36, 76))):
        g = c.group(pivot=(258, 104), r=B(lambda f, i=i, a=a, s=t.live(sway(3.5, 1, 0.07 * i)), q=t.live(sway(1.6, 3, 0.2 * i)): -0.8 * a * clamp(fold(max(0.0, f - 4)), -0.6, 1) + 0.45 * whip(max(0.0, f - 3 - i)) + s(f) + q(f), busy))
        p = Path([(0, 0, -10, -l_ * 0.2, 10, -l_ * 0.2), (0, -l_, 13, -l_ * 0.7, -13, -l_ * 0.7)]).rot(a, (0, 0)).move(258, 104)
        g.stroke(p, "#a11d08", 12)
        g.fill(p, lin((258, 104), p.pts[1][:2], "#ff5a1c", "#ffb52e", "#fff0a0"))
    h = t.layer("head", nod)
    # Half of the turn moves the head itself on the neck, the rest what is on it.
    hd = Morph(lambda f: spline((197, 102, 0), (231, 110), (256, 98), (281, 110), (315, 102, 0),
                                (301, 142), (285, 167), (256, 184), (227, 167), (211, 142)).map(lambda x, y: (256 + (x - 256) * cos(face(f)) + (14 + 18 * clamp((y - 100) / 84)) * sin(face(f)), y)), slow)
    h.stroke(hd, "#8f1606", 16)
    body(h, hd, red, w=6, edge=6)
    for s in (-1, 1):
        brow = spline((257, 143, 0), (269, 119), (295, 119), (316, 110, 0), (299, 139), (275, 151))
        h.fill(skull.wrap(brow if s > 0 else brow.mirror()), "#ffda63")
        g = skull.spot(h, 256 + s * 23, 134).group(pivot=(256 + s * 23, 134), s=B(lambda f: (100, 100 * lids(f)), beats(t, (out + 12, out + 24, 2)) if t.enters else [0, 112, 114, 116, 120, 122, 124, 126]))
        g.fill(ell(256 + s * 23, 132, 12.5, 14.5), "#4a0c06")
        g.fill(ell(256 + s * 23, 132, 9, 11), "#ffe26b")
        g.fill(ell(256 + s * 21, 133, 5, 8), "#2a0604")
        g.fill(ell(256 + s * 23 - 3, 127, 3.4), "#ffffff")
        skull.spot(h, 256 + s * 26, 114).stroke(poly((256 + s * 38, 110), (256 + s * 14, 118), closed=False), "#8f1606", 7)
    beak = Path([(256, 142, 246, 142, 266, 142), (270, 158, 272, 150, 268, 168), (256, 184, 260, 178, 252, 178), (242, 158, 244, 168, 240, 150)])
    g = skull.spot(h, 256, 160, 20)
    g.stroke(beak, GOLD.dark, 13)
    body(g, beak, GOLD, w=5, edge=3)

    if t.enters:
        # The egg: an ember with a life in it. It rocks harder and harder, and the light breaks through.
        shake = (lambda f: 7 * math.sin((f - 34) * 0.62) * smooth((f - 34) / 20))
        grown = keyed((18, 0.7, "out"), (30, 1), (out - 10, 1), (out, 1.1))
        egg = t.layer("egg", pivot=(256, 462), ip=18, op=out, r=B(shake, 1, 32, out), s=B(lambda f: (100 * grown(f),) * 2, 2, 18, out))
        shell = Path([(256, 280, 220, 280, 292, 280), (332, 388, 328, 334, 336, 440), (256, 466, 308, 466, 204, 466), (180, 388, 176, 440, 184, 334)])
        glow(egg, (256, 384), 156, "#ffb52e", 0.8)
        egg.stroke(shell, "#7a0f08", 17)
        egg.fill(shell, rad((262, 408), 136, "#ffe26b", "#ff9a24", "#ee4416", "#a81510"))
        # Its shell is laid in scales, like the breast of the bird.
        for r in range(4):
            for k in range(-2, 3 if r % 2 else 4):
                x, y = 256 + k * 34 + (17 if r % 2 else -17), 334 + r * 28
                if abs(x - 256) < 66 - 9 * abs(r - 1.6):
                    egg.stroke(Path([(x - 14, y) * 3, (x, y + 15, x - 12, y + 14, x + 12, y + 14), (x + 14, y) * 3], False), "#b3200f", 4.5, o=55)
        crack = ((((212, 356), (232, 338), (244, 362), (266, 336), (280, 366), (300, 346), (318, 372)), 34, 46), (((244, 362), (234, 390), (256, 408), (242, 436)), 40, 50),
                 (((280, 366), (290, 396), (274, 412), (296, 434)), 43, 53), (((266, 336), (254, 314), (270, 294)), 45, 54))
        for colour, w, late_ in (("#7a0f08", 13, 0), ("#ffe26b", 7.5, 1), ("#ffffe6", 3.5, 2)):
            for q, a, e in crack:
                egg.stroke(poly(*q, closed=False), colour, w, trim=(0, K((a + late_, 0, "lin"), (e, 100))), o=K((a + late_, 0, "hold"), (a + late_ + 1, 100)))
        egg.fill(ell(214, 334, 10, 22, 24), "#ffffff", o=85)
        egg.stroke(shell.inset(7), lin((196, 290), (322, 462), (0, "#fff6c4", 0.95), (0.55, "#ffd23f", 0.2), (1, "#ffd23f", 0.7)), 5)
        egg.stroke(shell, "#8f1606", 7)
        # In front the fire covers it at first, then it only licks its foot.
        fire("fire", keyed((0, 0), (9, 0.40), (13, 0.36), (22, 1.0), (27, 0.95), (39, 0.22), (out - 4, 0.25, "out"), (out + 5, 0.42, "in"), (out + 18, 0)),
             ((-60, 120, 210, -16, 0.35), (62, 116, 196, 18, 0.65), (0, 190, 330, 0, 0.0)), 0, out + 19)
        spark(t, 404, 176, out + 34, 46)
    for i in range(6 if t.enters else 4):
        t0 = (20, 30, 41, 74, 88, 104)[i] if t.enters else 6 + 42 * i
        x = (196, 318, 262, 150, 356, 210)[i] if t.enters else (168, 350, 232, 312)[i]
        mote(t, [(x + 14 * math.sin(k * 5 + i), 420 - 300 * k) for k in (0, 0.3, 0.6, 1)], t0, t0 + 48, 6 + i % 3, ("#ffd23f", "#ff8a1e", "#fff3b8")[i % 3])
    if not t.enters:
        spark(t, 108, 140, 30, 38, dur=40)
        spark(t, 404, 176, 140, 38, dur=38)


@trophy("super_seed", fit=(0.97, (256, 484)), acts=True)
def super_seed(t):
    """The hero's landing: it comes flying from far away, fist first, drops on one knee and one fist, and stands up smiling."""
    land = 42                       # it is down
    foot = (256, 400)
    quick, soft = beats(t, (0, land + 14, 2), (land + 14, 112, 4)), beats(t, (0, land + 24, 4), (land + 24, 120, 6))
    yaw = add(come(t, (0, 0), (land - 6, 0), (land + 6, -13), (land + 24, -13), (land + 44, 6), (land + 62, 0), (END, 0)), t.live(sway(14)))

    # The flight: a dot in the sky that grows; at the top it pulls up straight and drops.
    turn = come(t, (0, 58), (14, 50), (27, 6), (33, -3), (land, 0), (END, 0))
    size = come(t, (0, 0.0, "in"), (9, 0.13, "lin"), (24, 0.56, "out"), (33, 0.66, "in"), (land, 1), (END, 1))
    fly_x = come(t, (0, 52), (27, 256), (END, 256))
    fly_y = come(t, (0, 350), (27, 208), (33, 203, "in"), (land, 290), (END, 290))
    air = (lambda f: 1 - smooth((f - land + 12) / 11)) if t.enters else (lambda f: 0.0)
    jolt = (lambda f: 8 * settle(f, land, 1, 9, 0.16) * (f > land)) if t.enters else (lambda f: 0.0)

    def way(f):
        return fly_x(f) - 256, fly_y(f) - 290 + jolt(f)
    hero = t.null("hero", pivot=(256, 290), d=B(way, quick), r=B(turn, quick), s=B(lambda f: (100 * size(f),) * 2, quick))

    sink = come(t, (0, 0), (land - 3, -6, "in"), (land + 4, 56), (land + 11, 41), (land + 18, 46), (land + 26, 44), (land + 42, -8), (land + 54, 3), (land + 66, 0), (END, 0))
    tilt = come(t, (0, 0), (land - 6, 4), (land + 4, -15), (land + 14, -11), (land + 26, -12), (land + 42, 3), (land + 56, -1), (land + 68, 0), (END, 0))
    tilt = add(tilt, t.live(sway(1.1, 1, 0.12)))
    flat = add(come(t, (0, -0.05), (land - 3, -0.08), (land + 4, 0.12), (land + 13, 0.02), (land + 21, 0.06), (land + 28, 0.04),
                    (land + 40, -0.045), (land + 52, 0.02), (land + 64, 0), (END, 0)), t.live(sway(0.013, 2)))

    def on(p, f, z=0.0):
        """A point of the seed where the seed is now; z: how far it is in front of the axis."""
        q, a = flat(f), math.radians(tilt(f))
        x, y = ((p[0] - foot[0]) * cos(yaw(f)) + z * sin(yaw(f))) * (1 + q), (p[1] - foot[1]) / (1 + q)
        return foot[0] + x * math.cos(a) - y * math.sin(a), foot[1] + sink(f) + x * math.sin(a) + y * math.cos(a)

    def limb(name, parent, a, b, l0, l1, out_, mat, w=33):
        """An arm or a leg from a(f) to b(f); its joint gives way to the side `out_` when it is not stretched."""
        def at(f):
            p, q = a(f), b(f)
            gap = max(math.dist(p, q), 1.0)
            bend = math.sqrt(max(((l0 + l1) / 2) ** 2 - (gap / 2) ** 2, 0.0))
            nx, ny = (q[1] - p[1]) / gap, -(q[0] - p[0]) / gap
            s = out_(f) if callable(out_) else out_
            m = ((p[0] + q[0]) / 2 + nx * bend * s, (p[1] + q[1]) / 2 + ny * bend * s)
            return spline(p, m, q, closed=False)
        l = t.layer(name, parent)
        l.paint(Morph(at, quick), (mat.dark, 100, w), (lin((130, 290), (392, 420), *mat.fill), 100, w - 15))
        return l
    red, blue, green = enamel("#ec2f3d"), enamel("#2f6cf0"), enamel("#4cc33f")
    shell = Mat(["#6a3a10", "#9a5e1e", "#6a3a10"], ["#ffdf9a", "#f3b552", "#cf7f26"], "#fff8dc", "#a85a12")

    if t.enters:
        g = shadow_of(t, 478, 128, height=lambda f: -150 * air(f), wide=lambda f: 0.22 * during(f, land, land + 40, 6))
        g.tr["o"] = B(lambda f: 100 * smooth((f - land + 14) / 14), 3)
        dust(t, None, 256, 474, land, 1.5, dur=26, colour="#eadfca")
        burst(t, None, (256, 470), 5, land, lambda g, i: (g.stroke(p := poly((-7, -3), (1, -8), (8, 0), (2, 7), (-6, 5), r=1.5), "#5a3c20", 6), g.fill(p, ("#c99a5c", "#a87a42")[i % 2])),
              power=150, up=0.7, spread_=150, dur=32, seed=6, stagger=0.2, fall=0.5)
    else:
        shadow_of(t, 478, 128)

    # The cape: it streams behind the flight, stands over the head in the fall and comes down last.
    hang = come(t, (0, 505), (24, 505), (land - 9, 300), (land - 1, 116), (land + 5, 96), (land + 22, 452), (land + 34, 424), (land + 48, 438), (land + 62, 432), (END, 432))
    wide = come(t, (0, 98), (24, 108), (land - 6, 150), (land + 5, 170), (land + 22, 196), (land + 38, 150), (land + 54, 160), (END, 158))
    side = come(t, (0, 20), (24, 26), (land - 2, 0), (land + 12, 26), (land + 28, -20), (land + 46, 10), (land + 62, 0), (END, 0))
    flap = (lambda f: 1 + 0.6 * air(f) + 0.6 * during(f, land - 8, land + 24, 8)) if t.enters else (lambda f: 1.0)

    def hem(f, k, inside=0.0):
        a, y = wide(f), hang(f)
        way_ = clamp((y - 250) / 120, -1, 1)
        return (256 + side(f) + (2 * k - 1) * a * (0.5 + 0.5 * cos(2 * yaw(f))) - 34 * sin(yaw(f)) + 7 * flap(f) * math.sin(TAU * f / END + k * 4),
                y + (11 * flap(f) * math.sin(TAU * 2 * f / END + k * 7.5) - 30 * math.sin(math.pi * k) - inside) * way_)

    def cape(f):
        a, b = on((190, 236), f, -30), on((322, 236), f, -30)
        pts = [hem(f, i / 6) for i in range(7)]
        bulge = 16 + 8 * flap(f)
        lm, rm = (lerp(a[0], pts[0][0], 0.55) - bulge, lerp(a[1], pts[0][1], 0.5)), (lerp(b[0], pts[-1][0], 0.55) + bulge, lerp(b[1], pts[-1][1], 0.5))
        return join(spline(a, lm, pts[0], closed=False), spline(*pts, closed=False), spline(pts[-1], rm, b, closed=False))
    cloth = beats(t, (0, land - 9, 5), (land - 9, land + 24, 3), (land + 24, 112, 5))
    cp = t.layer("cape", hero)
    cp.paint(Morph(cape, cloth), (red.dark, 100, 16), lin((120, 170), (400, 450), "#ff6a68", "#ec2f3d", "#c01228", "#8a0a1c"))
    for k in (0.12, 0.32, 0.68, 0.88):
        def fold(f, k=k):
            a, h = on((lerp(200, 312, k), 250), f, -30), hem(f, k, 14)
            return spline(a, (lerp(a[0], h[0], 0.6) + (k - 0.5) * 30, lerp(a[1], h[1], 0.5)), h, closed=False)
        m = Morph(fold, cloth)
        cp.stroke(m, red.dark, 6, o=55)
        cp.group(d=(8, 0)).stroke(m, "#ff9a94", 4, o=45)

    # Legs with boots. In the landing one foot stands and the other knee is on the ground.
    kneel = (lambda f: smooth((f - land + 3) / 6) * (1 - smooth((f - land - 27) / 15))) if t.enters else (lambda f: 0.0)
    for s in (-1, 1):
        def sole(f, s=s):
            k, a, tuck = kneel(f), air(f), math.sin(math.pi * clamp((f - land + 14) / 15)) if t.enters else 0
            x, y = 256 + s * 48 * cos(yaw(f)), 452.0 - 6 * s * sin(yaw(f))
            x, y = lerp(x, 256 + s * 21, a), lerp(y, 474 - 6 * s, a) - 34 * tuck
            return (lerp(x, 206, k), y) if s < 0 else (lerp(x, 372, k), lerp(y, 446, k))
        limb("leg", hero, lambda f, s=s: on((256 + s * 36, 380), f), sole, 42, 42, lambda f, s=s: s * (1 if s < 0 else lerp(1, -1, kneel(f))), shell, 36)
        boot = t.layer("boot", hero, pivot=(0, 0), d=B(sole, quick), r=B(lambda f, s=s: (s * 12 * air(f)) + (64 * kneel(f) if s > 0 else -4 * kneel(f)), quick))
        p = spline((-17, -14, 0), (17, -14, 0), (18 + (8 if s > 0 else 0), 2), (20 + (10 if s > 0 else 0), 16), (0, 20), (-20 - (10 if s < 0 else 0), 16), (-18 - (8 if s < 0 else 0), 2))
        boot.stroke(p, red.dark, 15)
        body(boot, p, red, w=5, edge=5)
        cuff = rrect(-22, -24, 44, 15, 7)
        boot.stroke(cuff, red.dark, 13)
        boot.fill(cuff, lin((-20, 0), (20, 0), "#ffffff", "#ffe9c8", "#e8b878"))

    root = t.null("seed", hero, pivot=foot, d=B(lambda f: (0, sink(f)), quick), r=B(tilt, quick), s=B(lambda f: (100 * (1 + flat(f)), 100 / (1 + flat(f))), quick))
    l = t.layer("body", root)
    sd = Path([(256, 74, 240, 104, 272, 104), (358, 262, 354, 168, 360, 346), (256, 408, 322, 408, 190, 408), (154, 262, 152, 346, 158, 168)])
    l.stroke(sd, shell.dark, 16)
    body(l, sd, shell, w=7, edge=8)
    # The seed is round: its stripes run down it like meridians and go round with it, the light on it stays.
    sk = t.layer("stripes", root)
    sk.clip(sd)
    for i in range(8):
        az = 45 * i + 22.5

        def stripe(f, az=az):
            x = sin(az + yaw(f))
            return spline((256, 80), (256 + 104 * x, 244), (256 + 60 * x, 414), closed=False)

        def shown(f, az=az):
            return clamp(cos(az + yaw(f)) * 5)
        if not any(shown(f) > 0.02 for f in range(END + 1)):
            continue
        m, o = Morph(frozen(stripe, lambda f, s=shown: s(f) > 0), soft), B(lambda f, s=shown: 100 * s(f), soft)
        q = sk.group(o=o)
        q.stroke(m, "#7a4312", 11, o=75)
        q.group(d=(7, 0)).stroke(m, "#fff0c4", 4, o=60)
    sk.fill(sd, rad((214, 170), 240, (0, "#ffffff", 0.45), (0.4, "#ffffff", 0), (1, "#5a2404", 0.5)))

    skin = Ball(256, 256, 104, 176, yaw, deep=92, step=soft)
    face = t.layer("face", root)
    mask = spline((156, 206), (202, 190), (256, 203), (310, 190), (356, 206), (351, 248), (312, 266), (269, 247), (256, 243), (243, 247), (200, 266), (161, 248))
    # The knot is tied at the side; its ends stream in the flight and swing in the landing.
    ends = come(t, (0, 30), (24, 34), (land - 6, -34), (land + 6, 22), (land + 20, -12), (land + 34, 7), (land + 50, -2), (land + 64, 0), (END, 0))
    knot = face.group(pivot=(352, 224), d=B(lambda f: (104 * (sin(74 + yaw(f)) - sin(74)), 0), soft), r=B(add(ends, sway(5, 2)), soft))
    ties = spline((350, 214, 0), (398, 192), (420, 205), (392, 222), (426, 240), (400, 250), (352, 238, 0))
    knot.stroke(ties, blue.dark, 13)
    body(knot, ties, blue, w=5, edge=4)
    m = skin.wrap(mask)
    face.stroke(m, blue.dark, 15)
    body(face, m, blue, w=6, edge=6)
    skin.spot(face, 256, 214, 6).fill(poly((239, 204), (256, 218), (273, 204), (256, 232), r=3), "#ffe148")
    lx = add(come(t, (0, 0), (land + 26, 0), (land + 36, 5), (land + 50, 5), (land + 62, 0), (END, 0)), t.live(sway(3.5, 1, -0.04)))
    ly = come(t, (0, -7), (24, -7), (land - 6, 7), (land + 22, 5), (land + 34, -4), (land + 50, 0), (END, 0))
    lid = keyed((0, 1), (land - 2, 1), (land + 1, 0.08), (land + 14, 0.08), (land + 21, 1), (END, 1)) if t.enters else keyed((0, 1), (98, 1), (102, 0.08), (105, 0.08), (111, 1), (END, 1))
    for s in (-1, 1):
        x = 256 + s * 46
        g = skin.spot(face, x, 230).group(pivot=(x, 230), s=B(lambda f: (100, 100 * lid(f)), beats(t, (land - 2, land + 22, 2)) if t.enters else [0, 98, 100, 102, 105, 107, 109, 111]))
        g.fill(ell(x, 228, 26, 24), blue.dark)
        g.fill(ell(x, 228, 21, 19.5), "#ffffff")
        q = g.group(pivot=(x, 228), d=B(lambda f: (lx(f), ly(f)), soft))
        q.fill(ell(x + 1, 229, 10.5, 12), "#1d1426")
        q.fill(ell(x - 3, 224, 4.4), "#ffffff")
    wide_ = come(t, (0, 1.1), (land - 8, 1.16), (land + 2, 0.72), (land + 26, 0.8), (land + 40, 1.14), (land + 56, 1), (END, 1))
    mouth_ = skin.spot(face, 256, 296).group(pivot=(256, 292), s=B(lambda f: (100 * (0.6 + 0.4 * wide_(f)), 100 * wide_(f)), soft))
    grin = Path([(217, 283) * 3, (256, 295, 236, 294, 276, 294), (295, 283) * 3, (256, 327, 290, 327, 222, 327)])
    mouth_.stroke(grin, "#6a2a08", 9)
    mouth_.fill(grin, "#ffffff")
    mouth_.stroke(spline((226, 300), (256, 309), (286, 300), closed=False), "#b9cbe0", 2.6)
    for s in (-1, 1):
        skin.spot(face, 256 + s * 62, 284).fill(ell(256 + s * 62, 284, 15, 9, -s * 10), "#ff7d4a", o=50)

    knot_ = t.layer("collar", root)
    col = skin.wrap(spline((176, 334), (214, 352), (256, 358), (298, 352), (336, 334), (332, 357), (296, 377), (256, 382), (216, 377), (180, 357)))
    knot_.stroke(col, red.dark, 15)
    body(knot_, col, red, w=6, edge=5, ang=80)
    plate = skin.spot(knot_, 256, 368, 14)
    badge = poly((256, 330, 6), (292, 354, 8), (280, 396, 10), (256, 410, 8), (232, 396, 10), (220, 354, 8))
    plate.stroke(badge, GOLD.dark, 14)
    body(plate, badge, GOLD, w=5, edge=4)
    plate.fill(poly((256, 345), (276, 369), (264, 369), (264, 393), (248, 393), (248, 369), (236, 369), r=2), red.dark)
    shine(plate, badge, badge.bbox(), *((land + 60, land + 90) if t.enters else (52, 86)), 0.9)

    whisk = come(t, (0, 0), (land, 0), (land + 6, 11), (land + 16, -8), (land + 27, 5), (land + 39, -2), (land + 52, 0), (END, 0))
    tuft = t.layer("sprout", root, pivot=(256, 90), r=B(add(whisk, sway(4, 1, 0.1), sway(1.5, 2)), soft))
    tuft.stroke(poly((256, 90), (256, 52), closed=False), green.dark, 19)
    tuft.stroke(poly((256, 90), (256, 52), closed=False), green.fill[0], 8)
    # The two leaves are laid back by the wind and spring up again.
    blow = add(come(t, (0, 58), (24, 56), (land - 4, -38), (land + 6, 46), (land + 18, -14), (land + 32, 8), (land + 46, 0), (END, 0)), t.live(sway(4, 2, 0.2)))
    for a in (58, -58):
        g = tuft.group(pivot=(256, 56), r=B(lambda f, a=a: math.copysign(blow(f), a), soft), s=B(lambda f, a=a: (100 * cos(20 + math.copysign(yaw(f), a)) / cos(20), 100), soft))
        q = leaf(256, 56, a, 62, 34)
        g.stroke(q, green.dark, 14)
        body(g, q, green, w=5, edge=4)

    # Arms: one fist ahead in the flight, one on the ground in the landing, then hands on the hips.
    ahead = (lambda f: 1 - smooth((f - land + 14) / 10)) if t.enters else (lambda f: 0.0)
    for s in (-1, 1):
        def hand(f, s=s):
            k, a = kneel(f), ahead(f)
            x, y = on((256 + s * 112, 344), f, 34)
            if not t.enters:
                return x, y
            tx, ty = (334, 34) if s > 0 else (134, 372)
            x, y = lerp(x, tx, a), lerp(y, ty, a)
            fall = during(f, land - 14, land + 8, 6)
            x, y = lerp(x, 256 + s * 172, fall), lerp(y, 186, fall)
            tx, ty = (420, 226) if s > 0 else (112, 455)
            return lerp(x, tx, k), lerp(y, ty, k)
        limb("arm", hero, lambda f, s=s: on((256 + s * 94, 284), f), hand, 58, 58, lambda f, s=s: s, shell)
        fist = t.layer("fist", hero, pivot=(0, 0), d=B(hand, quick), s=B(lambda f, s=s: (100 * (1 + (0.35 * ahead(f) if s > 0 else 0.16 * kneel(f))),) * 2, soft))
        g = ell(0, 0, 24, 22)
        fist.stroke(g, red.dark, 15)
        body(fist, g, red, w=5, edge=5)
        for q in (-8, 1, 10):
            fist.stroke(poly((q, -14), (q + 1, -4), closed=False), red.dark, 3.4, o=70)
    if t.enters:
        spark(t, 70, 340, 0, 34, dur=15)
        spark(t, 284, 300, land + 46, 46, parent=root, dur=40)
    else:
        spark(t, 196, 140, 22, 34, parent=root, dur=40)
        spark(t, 330, 300, 124, 30, parent=root, dur=36)


@trophy("hush", fit=(0.98, (256, 486)), acts=True)
def lotus(t):
    """A drop falls and is a pond; a bud comes up out of it and opens, petal by petal, round a light, and a dragonfly
    flies once round the flower and settles on it."""
    water, green = enamel("#2aa7c9"), enamel("#3fae5a")
    tip_ = 20                       # how far from above it is seen
    fell, up = 11, 30               # the drop is down; the bud comes out of the water
    yaw = add(come(t, (0, -13), (60, -13), (102, 4), (124, 0), (END, 0)), t.live(sway(12)))
    low = come(t, (0, 250), (up, 250, "out"), (up + 22, 8), (up + 34, 19), (up + 58, -3), (up + 74, 0), (END, 0))
    light = add(come(t, (0, 0.0), (54, 0.0), (92, 1.15), (124, 0.55), (END, 0.5)), t.live(sway(0.14, 2)))
    calm_ = beats(t, (0, 128, 8), rest=12)

    # ---- the water
    spread_ = come(t, (0, 0.0), (fell - 1, 0.0, "out"), (fell + 12, 0.94), (fell + 22, 1.03), (fell + 32, 0.99), (fell + 42, 1), (END, 1))
    grows = B(lambda f: (100 * spread_(f),) * 2, [0, *range(fell - 1, fell + 14, 2), *range(fell + 14, fell + 46, 4), END] if t.enters else END)
    pond = t.layer("pond", pivot=(256, 404), s=grows)
    e = ell(256, 400, 226, 78)
    pond.stroke([e, e.move(0, 10)], water.dark, 16)
    pond.fill(e.move(0, 10), mix(water.dark, water.fill[2], 0.4))
    pond.fill(e, rad((256, 380), 230, (0, "#b8f6ff"), (0.35, "#58d2ea"), (0.8, "#1f93bd"), (1, "#166f9c")))
    pond.stroke(ell(256, 399, 214, 70), "#d9fbff", 4, o=70)
    pond.fill(ell(256, 400, 190, 62), rad((256, 398), 190, (0, "#fff3a0", 0.95), (0.5, "#ffd2e8", 0.42), (1, "#ffd2e8", 0)), o=B(lambda f: 75 * clamp(light(f)), calm_))
    rp = t.layer("ripples", pivot=(256, 404), s=grows)
    rp.clip(ell(256, 400, 220, 73))
    # Rings on the water: where the drop fell and the bud came up, then one now and again.
    for a, dur in (((fell, 52), (up, 60), (up + 14, 70), (up + 66, 78)) if t.enters else ((0, 86), (88, 86))):
        def size(f, a=a, dur=dur):
            return clamp((f - a) / dur)
        at = [0, *range(a, a + dur, 8), a + dur, END]
        g = rp.group(pivot=(256, 404), s=B(lambda f, z=size: ((24 + 94 * z(f)),) * 2, at), o=B(lambda f, z=size: (80 if t.enters else 55) * (1 - z(f)) * smooth(z(f) * 7), at))
        g.stroke(ell(256, 404, 190, 62), "#ffffff", 6)
    # Two leaves lie on it and drift round with the flower.
    pads = t.layer("pads")
    for i, (az, far, rx, ry, a0, b0) in enumerate(((-66, 146, 78, 25, 24, 24), (56, 152, 70, 22, 196, 30))):
        def at(f, az=az, far=far):
            return 256 + far * sin(az + 0.6 * yaw(f)), 356 + far * cos(az + 0.6 * yaw(f)) * 0.62 + t.live(sway(1.5, 2, az / 90))(f)
        cx, cy = 256 + far * sin(az), 356 + far * cos(az) * 0.62
        size = come(t, (0, 0.0), (b0, 0.0, "out"), (b0 + 14, 1.08), (b0 + 24, 0.97), (b0 + 34, 1), (END, 1))
        g = pads.group(pivot=(cx, cy), d=B(lambda f, at=at, cx=cx, cy=cy: (at(f)[0] - cx, at(f)[1] - cy), calm_), r=B(t.live(sway(1.4, 1, 0.2 * i)), calm_), s=B(lambda f, z=size: (100 * z(f),) * 2, beats(t, (b0, b0 + 34, 3))))
        p = join(arc(cx, cy, rx, ry, a0, a0 + 318, 8), Path([(cx, cy) * 3], False))
        g.stroke([p, p.move(0, 5)], green.dark, 13)
        g.fill(p, lin((cx - rx, cy - ry), (cx + rx, cy + ry), "#8fe58a", "#3fae5a", "#237d46"))
        for j in range(6):
            q = math.radians(a0 + 30 + 52 * j)
            g.stroke(poly((cx, cy), (cx + rx * 0.78 * math.cos(q), cy + ry * 0.78 * math.sin(q)), closed=False), "#d2ffc8", 3, o=55)

    halo(t, (256, 262), 226, "#ff9ad8", 0.5, lambda f: 1.1 * smooth(light(f) * 1.2) if t.enters and f < 90 else 0.75 + 0.45 * light(f))

    # ---- the flower: petals round an axis, seen from a little above
    class Petal:
        """One petal: it leaves the axis at height 0 and bends up as it goes out. `az`: where round the flower it stands,
        0 is towards the eye. opened(f): 0 shut in the bud, 1 as it is at rest. The inner ones are shorter in the bud (`young`)."""

        def __init__(self, az, long, wide, shut, bloom, opened, cup, young):
            self.az, self.long, self.wide, self.shut, self.bloom, self.opened, self.cup, self.young = az, long, wide, shut, bloom, opened, cup, young

        def at(self, f, x, v):
            """The point x across and v (0 to 1) along it, on the screen."""
            k = self.opened(f)
            a, b = (math.radians(lerp(s, o, k)) for s, o in zip(self.shut, self.bloom))
            q = a + (b - a) * v
            d = b - a if abs(b - a) > 1e-3 else 1e-3
            l = self.long * lerp(self.young, 1, clamp(k))
            r, h = 6 + l * (math.cos(a) - math.cos(q)) / d, l * (math.sin(q) - math.sin(a)) / d
            s = x / (self.wide / 2)
            r -= self.cup * lerp(1.5, 1, clamp(k)) * s * s * self.wide / 2
            az = self.az + yaw(f)
            # A petal at the side stands on its edge; it is twisted a little, so that its face is seen.
            return 256 + r * sin(az) + x * cos(az), 396 - h * cos(tip_) + r * cos(az) * sin(tip_) - x * sin(az) * 0.56

        def depth(self):
            a, b = self.bloom
            return cos(self.az) * self.long * sin((a + b) / 2)

        def path(self, k=1.0, foot=0.0):
            """Its outline, k of its width and from `foot` up, as (x, v) pairs."""
            w = self.wide * k
            return lambda f: Path([(0, foot, -w * 0.42, foot + 0.06, w * 0.42, foot + 0.06), (w * 0.5, 0.50, w * 0.56, 0.32, w * 0.42, 0.74), (0, 1 - 0.12 * (1 - k), w * 0.12, 0.92, -w * 0.12, 0.92),
                                   (-w * 0.5, 0.50, -w * 0.42, 0.74, -w * 0.56, 0.32)]).map(lambda x, v: self.at(f, x, v))
    every = []
    for row, (n, off, long, wide, shut, bloom, b0, cup) in enumerate(((9, 20, 232, 104, (30, -26), (80, 28), 52, 0.24), (8, 22.5, 242, 104, (24, -20), (54, 10), 60, 0.32), (6, 0, 248, 100, (17, -14), (25, -2), 70, 0.42))):
        for i in range(n):
            az = (360 * i / n + off + 180) % 360 - 180
            b = b0 + (i * 5) % n
            opened = add(come(t, (0, 0), (b, 0), (b + 26, 1.05), (b + 37, 0.98), (b + 48, 1), (END, 1)), t.live(sway(0.022, 1, 0.25 + 0.05 * row)))
            every.append((Petal(az, long, wide, shut, bloom, opened, cup, (0.88, 0.78, 0.68)[row]), row, b))
    every.sort(key=lambda p: p[0].depth())

    def paint_petal(g, p, row, b):
        """Those beyond the heart show their inside, pale and warm from its light; those before it their back."""
        far = p.az % 360
        inside = 90 < far < 270
        at = Glide([0, b, *range(b, b + 36, 6), *range(b + 38, 170, 15), END], None, b + 37) if t.enters else swing()
        m = Morph(once(p.path()), at)
        ends = [B(lambda f, v=v: p.at(f, 0, v), [0, b, b + 13, b + 26, END]) if t.enters else p.at(0, 0, v) for v in (1, 0.04)]
        side = abs(cos(p.az))
        if inside:
            cols = ("#ffd6ef", "#ff9fd4", "#f0559f", "#b92a86")
        else:
            cols = (mix("#fff4fb", "#ffd3ec", row / 2 * 0.4), "#ff9fd3", mix("#f264b0", "#e0489f", 1 - side), "#a43fae")
        g.paint(m, ("#8c1767", 100, 13), Grad(1, *ends, spread(cols)))
        face = Morph(once(p.path(0.76, 0.12)), at)
        shine_ = 0.75 if row else 0.72 - 0.42 * side
        g.fill(face, Grad(1, *ends, [(0, "#ffffff", shine_), (0.45, "#ffffff", shine_ * 0.3), (1, "#ffffff", 0)]))
        g.stroke(Morph(once(lambda f: spline(*[p.at(f, 0, v) for v in (0.2, 0.55, 0.88)], closed=False)), at), "#c23a90", 3, o=45)
        if inside:
            g.fill(m, Grad(1, *ends, [(0, "#fff0a8", 0), (0.5, "#fff0a8", 0.25), (1, "#fff6b0", 0.9)]), o=B(lambda f: 100 * clamp(light(f)), calm_))

    # The water hides what is under it, the foot of the flower too.
    def line(f, a0=0, a1=180, less=0.0):
        k = smooth((f - 56) / 22) if t.enters else 1
        r = lerp(66, 140, k) - less
        return arc(256, lerp(390, 381, k), r, lerp(16, 22, k), a0, a1, 6)

    def shore(f):
        q = line(f)
        return join(poly((482, q.pts[0][1]), q.pts[0][:2], closed=False), q, poly((30, q.pts[0][1]), (30, -40), (482, -40), closed=False))
    ebb = [0, *range(56, 80, 3), END] if t.enters else END
    fl = t.layer("flower")
    fl.mask = Morph(shore, ebb) if t.enters else shore(0)
    foam = t.layer("foam", o=K((0, 0), (up + 2, 0), (up + 14, 80), (END, 80)) if t.enters else 80)
    foam.stroke(Morph(lambda f: line(f, 24, 156, 4), ebb), "#d9fbff", 4)
    root = fl.group(pivot=(256, 396), d=B(lambda f: (0, low(f)), beats(t, (up, up + 74, 4))))
    for p, row, b in every:
        if p.depth() < 0:
            paint_petal(root, p, row, b)
    heart = root.group(pivot=(256, 260), o=B(lambda f: 100 * clamp(light(f) * 3), beats(t, (54, 70, 3), rest=60)))
    glow(heart.group(pivot=(256, 250), s=B(lambda f: (100 * (0.75 + 0.4 * light(f)),) * 2, calm_)), (256, 250), 120, "#fff0a0", 0.95)
    for i in range(9):
        a, r, h = 40 * i + 12, (38, 20)[i % 3 == 0], (150, 164)[i % 3 == 0]

        def stamen(f, a=a, r=r, h=h):
            return r * sin(a + yaw(f)), -h * cos(tip_) + r * cos(a + yaw(f)) * sin(tip_)
        x, y = stamen(END)
        g = heart.group(d=B(lambda f, s=stamen, x=x, y=y: (s(f)[0] - x, s(f)[1] - y), calm_))
        g.stroke(poly((256 + x * 0.4, 396 + y + 60), (256 + x, 396 + y), closed=False), "#e09a1c", 5)
        g.fill(ell(256 + x, 396 + y, 8), "#9a5a08")
        g.fill(ell(256 + x, 396 + y, 5.4), "#ffe26b")
    for p, row, b in every:
        if p.depth() >= 0:
            paint_petal(root, p, row, b)

    # ---- the dragonfly
    perch = next(p for p, row, b in every if row == 2 and abs(p.az) > 179)
    off, down = 62, 132             # it comes out from behind the flower; it sits

    def home(f):
        x, y = perch.at(f, 0, 1)
        return x + 1, y - 42

    def angle(f):
        return -80 + 368 * smooth((f - off) / 60) if t.enters else 0.0

    def way(f):
        x, y = home(f)
        if not t.enters:
            return x, y
        a, k = angle(f), 1 - smooth((f - 112) / 18)
        over = -26 * math.sin(math.pi * clamp((f - 112) / 20))
        dip = 6 * settle(f, down, 1, 15, 0.12) * (f >= down)
        return lerp(x, 256 + 172 * cos(a), k), lerp(y, 268 + 80 * sin(a), k) + over + dip

    def heading(f):
        if not t.enters:
            return 6.0
        k = smooth((f - off) / 10) * (1 - smooth((f - 110) / 22))
        return lerp(6, -58 * sin(angle(f)), k)
    flying = (lambda f: 1 - smooth((f - down + 4) / 14)) if t.enters else (lambda f: 0.0)

    def dragonfly(name, front, **live):
        behind = (lambda f: f < 124 and sin(angle(f)) < -0.001)
        at = [f for f in beats(t, (off, down + 24, 2))]
        fly = t.null(name, pivot=(0, 0), d=B(way, at), r=B(add(heading, t.live(sway(2.5, 1, 0.1))), beats(t, (off, down + 24, 4))),
                     s=B(lambda f: (112 * (lerp(0.25, 1 + 0.15 * sin(angle(f)), smooth((f - off) / 22)) if f < 124 and t.enters else 1),) * 2, beats(t, (off, 130, 4))))
        shown = B(lambda f: 100 if behind(f) != front else 0, 1) if t.enters else 100
        w = t.layer(name + " wings", fly, o=shown, **live)
        for s in (-1, 1):
            for a, l_ in ((68, 76), (108, 64)):
                # At rest the wings only tremble once in a while; they are swept back, and turn with the flower.
                def lie(f, a=a, s=s):
                    q = flying(f)
                    rest = 0.95 + 0.05 * math.sin(TAU * 2 * f / END + a) + 0.10 * math.sin((f - 96) * 0.6) * (during(f, 96, 118, 8) if not t.enters else 0)
                    return lerp(rest, 0.78 + 0.22 * math.sin(f * 0.7 + a), q), cos(14 + s * yaw(f)) / cos(14)
                g = w.group(pivot=(0, -8), s=B(lambda f, z=lie: (100 * z(f)[1], 100 * z(f)[0]), beats(t, (off, down + 12, 2)) if t.enters else [*range(0, 96, 12), *range(96, 120, 3), *range(120, END + 1, 12)]),
                            r=B(lambda f, s=s, a=a: s * (9 * math.sin(f * 0.7 + a) * flying(f) + (8 * (1 - flying(f)) if a < 90 else 0)), beats(t, (off, down + 12, 2))))
                p = leaf(0, -8, s * a, l_, 25)
                g.stroke(p, "#1f6f86", 9, o=90)
                g.fill(p, lin((-40, -40), (40, 20), "#ffffff", "#bff3ff", "#7fd6ee"), o=88)
                q0, q1 = p.pts[0][:2], p.pts[1][:2]
                g.stroke(poly((lerp(q0[0], q1[0], 0.2), lerp(q0[1], q1[1], 0.2)), (lerp(q0[0], q1[0], 0.82), lerp(q0[1], q1[1], 0.82)), closed=False), "#3f9fc0", 2.6, o=70)
        b_ = t.layer(name + " body", fly, o=shown, **live)
        # The tail trails: it swings out of every bend, and stirs when it sits.
        still = t.live(sway(5, 2, 0.15))
        curl = (lambda f: -0.5 * (heading(min(f + 3, END)) - heading(max(f - 3, 0))) + still(f))
        slow = beats(t, (off, down + 20, 4))
        tail = Morph(lambda f: spline((0, 0), (curl(f) * 0.35, 32), (curl(f), 64), closed=False), slow)
        b_.stroke(tail, "#124a66", 19)
        b_.stroke(tail, lin((0, 0), (0, 64), "#4fe0d0", "#2a9ad8"), 10)
        for y in (18, 33, 48):
            b_.group(pivot=(0, y), d=B(lambda f, y=y: (curl(f) * (y / 64) ** 1.5, 0), slow)).stroke(poly((-5, y), (5, y), closed=False), "#124a66", 3.6)
        for q, c_ in ((ell(0, -8, 12, 15), "#35c9c0"), (ell(0, -30, 14, 12), "#4fe0d0")):
            b_.stroke(q, "#124a66", 11)
            b_.fill(q, lin((-10, -30), (10, 6), "#d2fff6", c_, "#1d8f9a"))
        eyes = b_.group(d=B(lambda f: (9 * sin(yaw(f)), 0), slow))
        for s in (-1, 1):
            eyes.fill(ell(s * 8, -33, 6.4, 7.4), "#1d1426")
            eyes.fill(ell(s * 8 - 1.8, -36, 2.4), "#ffffff")
    if t.enters:
        i0 = t.layers.index(fl)
        n0 = len(t.layers)
        dragonfly("fly behind", False, ip=off, op=126)
        t.layers[i0:i0] = t.layers[n0:]
        del t.layers[n0 + len(t.layers[n0:]) // 2:]
        dragonfly("fly", True, ip=off)
        # The drop all of it begins with.
        d = t.layer("drop", pivot=(0, 0), op=fell, d=K((0, (256, 120), "in"), (fell, (256, 394))), s=K((0, (0, 0), "out"), (5, (100, 100)), (fell, (88, 120))))
        q = Path([(0, -26, -2, -18, 2, -18), (15, 4, 15, -6, 15, 14), (0, 18, 9, 18, -9, 18), (-15, 4, -15, 14, -15, -6)])
        d.paint(q, (water.dark, 100, 12), lin((-8, -20), (8, 18), "#e2fbff", "#58d2ea", "#1f93bd"))
        d.fill(ell(-5, 3, 3.5, 6, 20), "#ffffff", o=90)
        for x, t0, n in ((0, fell - 1, 4), (0, up + 1, 4)):
            burst(t, None, (256, 390), n, t0, drops(9, "#58d2ea"), power=150, up=0.7, spread_=100, dur=24, fall=1.5, seed=t0, stagger=0.2, turn=0)
    if not t.enters:
        dragonfly("fly", True)
    if t.enters:
        for i in range(4):
            x = (214, 292, 240, 304)[i]
            mote(t, [(256 + (x - 256) * 0.4, 262), (x, 200), (x + 12 * math.sin(i), 140), (x - 6, 96)], 78 + 8 * i, 126 + 8 * i, 5 + i % 3, ("#fff3a8", "#ffffff", "#ffc6e8")[i % 3])
        spark(t, 330, 214, 126, 38, dur=40)
    else:
        for i in range(3):
            x = (212, 300, 236)[i]
            mote(t, [(256 + (x - 256) * 0.5, 250), (x, 196), (x + 10, 146), (x - 4, 104)], 8 + 56 * i, 64 + 56 * i, 5, ("#fff3a8", "#ffffff", "#ffc6e8")[i])
        spark(t, 150, 236, 34, 34, dur=40)
        spark(t, 350, 408, 118, 32, dur=40)


@trophy("lightspeed", fit=(0.98, (256, 256)), acts=True)
def bolt(t):
    """Two sparks run out and leave a ring of light behind them; the bolt comes from far away, from corner to corner,
    thin as a wire, and snaps home inside it. Then it floats there, and the sparks go round and round."""
    c, R = (256, 256), 216
    go, home = 24, 54               # the bolt sets out; it is there
    tilt = add(come(t, (0, 27), (home, 24, "in"), (home + 8, 40), (home + 22, 8), (home + 38, 26), (home + 54, 17), (home + 68, 19.5), (END, 19.5)), t.live(sway(5, 1, 0.2)))
    roll = add(come(t, (0, -32), (home - 2, -26, "in"), (home + 9, -12), (home + 24, -31), (home + 40, -21), (home + 56, -25), (home + 68, -24), (END, -24)), t.live(sway(3.2)))
    run = add(lambda f: 360 * f / END, come(t, (0, -182, "lin"), (24, -48, "out"), (60, 0), (END, 0)))
    drawn = (lambda f: clamp((run(f) + 180) / 180)) if t.enters else (lambda f: 1.0)
    beat = beats(t, (0, 28, 2), (home - 2, home + 70, 3), rest=12)

    warm = add(come(t, (0, 0.0), (20, 0.55), (home - 1, 0.75, "out"), (home + 6, 1.3), (home + 40, 0.92), (END, 0.9)), t.live(sway(0.12, 2)))
    halo(t, c, 246, "#4f7bff", 0.62, warm)
    hoop = t.null("ring", pivot=c, r=B(roll, beat), s=B(lambda f: (100 + 4.5 * settle(f, home + 1, 1, 20, 0.07) * smooth((f - home - 1) / 3),) * 2, beats(t, (home, home + 45, 4), rest=60)))
    blue = enamel("#3f6bff")

    def ring(f, a, off=0.0, lift=0.0):
        """The point at the angle a of the ring, `off` its middle line: nearer things are larger."""
        z = R * sin(a) * cos(tilt(f))
        k = 1 / (1 - z / 1500)
        x, y = R * cos(a), R * sin(a) * sin(tilt(f))
        nx, ny = cos(a) * sin(tilt(f)), sin(a)
        n = math.hypot(nx, ny) or 1
        w = off * (1 + 0.13 * z / R)
        return c[0] + x * k + nx / n * w, c[1] + y * k + ny / n * w - lift

    def band(a0, off, lift=0.0, more=0.0):
        def now(f):
            to = 180 * drawn(f)
            # Closer together at the two ends of the hoop, where it bends round.
            ang = [a0 - more + (to + 2 * more) * (1 - cos(180 * i / 8)) / 2 for i in range(9)]

            def line(o, back=False):
                out = []
                for i, a in enumerate(ang):
                    p = ring(f, a, o, lift)
                    q, s = ring(f, a - 0.5, o, lift), ring(f, a + 0.5, o, lift)
                    h0, h1 = (a - ang[max(i - 1, 0)]) / 3, (ang[min(i + 1, 8)] - a) / 3
                    v = (s[0] - q[0], s[1] - q[1])
                    into, away = (p[0] - v[0] * h0, p[1] - v[1] * h0), (p[0] + v[0] * h1, p[1] + v[1] * h1)
                    out.append((*p, *away, *into) if back else (*p, *into, *away))
                return out[::-1] if back else out
            return Path(line(0), False) if off is None else Path(line(off) + line(-off, True))
        return Morph(once(now), beat)

    def half(name, a0):
        more = 0 if a0 == 0 else 2.5
        if t.enters:
            # Its first end is round until the other half comes round to it.
            g = t.layer(name + " end", hoop, pivot=(0, 0), op=23, d=B(lambda f: ring(f, a0), 6), s=B(lambda f: (100 * smooth(f / 4),) * 2, [0, 1, 2, 3, 4, END]))
            g.fill(ell(0, 0, 17.6), blue.dark)
            g.fill(ell(0, 0, 10.4), "#8fe9ff" if a0 == 0 else "#7fe3ff")
        g = t.layer(name, hoop)
        g.fill(band(a0, 18.5, more=more), blue.dark)
        g.fill(band(a0, 10.8, more=more), lin((34, 220), (478, 300), "#7fe3ff", "#3f6bff", "#b98cff", "#ffffff", "#5ba8ff", "#3f49d8", "#8fe9ff"))
        g.stroke(band(a0, None, 4.4), "#ffffff", 4.6, o=85)

    def runner(name, front):
        """Two sparks that go round the ring, one after the other."""
        for j in range(2):
            def at(f, j=j):
                a = run(f) + 180 * j
                return ring(f, a), sin(a) * cos(tilt(f)), sin(a)
            g = t.layer(name, hoop, pivot=(0, 0), d=B(lambda f, at=at: at(f)[0], beats(t, (0, 60, 2), rest=4)),
                        s=B(lambda f, at=at: (100 * (1 + 0.22 * at(f)[1]) * (smooth(f / 6) if t.enters else 1),) * 2, beats(t, (0, 60, 4), rest=12)),
                        o=B(lambda f, at=at: 100 if (at(f)[2] >= -1e-6) == front else 0, 1))
            glow(g, (0, 0), 46, "#a9f0ff", 0.95)
            g.fill(ell(0, 0, 12.5), "#ffffff")
    half("ring back", 180)
    runner("run back", False)

    # The way of the dash: the head goes from point to point, the tail comes after, and the bolt is what is between.
    stops = [(go, (446, 74)), (go + 8, (104, 388)), (go + 15, (112, 118)), (go + 23, (400, 392)), (home, c)]

    def head(f):
        if not t.enters or f >= stops[-1][0]:
            return c
        if f <= stops[0][0]:
            return stops[0][1]
        for (a, p), (b, q) in zip(stops, stops[1:]):
            if f <= b:
                k = clamp((f - a) / (b - a))
                k = k * k * k * (k * (6 * k - 15) + 10)
                return lerp(p[0], q[0], k), lerp(p[1], q[1], k)
    lag = 3.2
    small = come(t, (0, 0.0), (go - 1, 0.0), (go + 5, 0.24), (go + 15, 0.44), (home - 3, 0.56, "out"), (home + 4, 1.0), (END, 1))
    white = come(t, (0, 1), (home, 1), (home + 13, 0), (END, 0))

    def streak(f):
        """(middle, along, across): where the bolt is and how far it is drawn out."""
        h, q = head(f), head(f - lag)
        far = math.dist(h, q)
        return ((h[0] + q[0]) / 2, (h[1] + q[1]) / 2), small(f) * (1 + far / 330), small(f) / (1 + far / 150)
    heading = come(t, (0, 27), (go + 7, 27), (go + 10, -20.5), (go + 13, -20.5), (go + 16, -65.5), (home - 1, -65.5, "out"), (home + 8, 16), (home + 19, -9), (home + 31, 5),
                   (home + 45, -2), (home + 58, 0), (END, 0))
    snap = (lambda f: 0.17 * settle(f, home + 2, 1, 19, 0.075) * smooth((f - home - 1) / 4) if t.enters else 0.0)
    float_ = t.live(sway(6, 1, 0.35))
    fine = beats(t, (go, home + 40, 1), rest=9)
    place = t.null("dash", pivot=c, d=B(lambda f: (streak(f)[0][0] - 256, streak(f)[0][1] - 256 + float_(f)), fine), r=B(lambda f: 20.5 + heading(f), fine))
    # Its own axis stands upright here, so that it is drawn out along its length.
    along = t.null("stretch", place, pivot=c, s=B(lambda f: (100 * streak(f)[2] * (1 - 0.6 * snap(f)), 100 * streak(f)[1] * (1 + snap(f))), fine))
    hit = t.null("bolt", along, pivot=c, r=-12.5, s=(96, 96))

    # ---- the bolt: a thick plate whose face is cut like a stone, with a ridge down it
    z = poly((300, 22), (132, 282), (238, 282), (196, 490), (384, 204), (276, 204), r=12)
    yaw = add(come(t, (0, 0), (home, 0), (home + 13, 30), (home + 32, -21), (home + 50, 11), (home + 66, -3), (home + 80, 0), (END, 0)), t.live(sway(19, 1, 0.0)))
    turn_ = beats(t, (home, home + 80, 4), rest=9)
    thick, high = 46, 20
    l = t.layer("bolt", hit, ip=go if t.enters else 0)
    slab(l, c, z, thick, yaw, GOLD, w=17, n=6, step=turn_)
    f_ = t.layer("bolt face", hit, pivot=c, d=B(lambda f: (thick / 2 * sin(yaw(f)), 0), turn_), s=B(lambda f: (100 * cos(yaw(f)), 100), turn_), ip=go if t.enters else 0)
    f_.clip(z)
    A, B_, C, D, E, F = (302, 8), (116, 288), (238, 282), (190, 506), (400, 198), (276, 204)
    P, Q = (232, 236), (284, 250)
    f_.fill(z, lin((288, 30), (220, 480), "#fff6a0", "#ffd83c", "#ffc02a", "#fb8d18", "#f05a14"))
    facets = [((A, B_, P), "#fff9b4"), ((B_, C, P), "#ffcf38"), ((C, D, Q), "#ffa21c"), ((C, Q, P), "#ffc02a"), ((A, P, Q, F), "#ffe04c"), ((F, Q, E), "#ffc22e"), ((E, Q, D), "#f7641a")]

    def turned_(f, p):
        x, y, h = p[0] - c[0], p[1] - c[1], high if p in (P, Q) else 0
        return x * cos(yaw(f)) + h * sin(yaw(f)), y, h * cos(yaw(f)) - x * sin(yaw(f))
    for pts, colour in facets:
        def shape(f, pts=pts):
            return poly(*[(p[0] + (high * sin(yaw(f)) / cos(yaw(f)) if p in (P, Q) else 0), p[1]) for p in pts])

        def light(f, pts=pts):
            n = normal(*[turned_(f, p) for p in pts[:3]])
            return lit(n if n[2] > 0 else tuple(-v for v in n))
        m = Morph(shape, turn_)
        rest = light(END)
        g = f_.group()
        g.fill(m, colour, o=88)
        g.fill(m, mix(colour, "#fffbc0", 0.55), o=B(lambda f, light=light, rest=rest: 100 * clamp((light(f) - rest) * 3.4), turn_))
        g.fill(m, tone(colour, -0.13, 1.1, -8), o=B(lambda f, light=light, rest=rest: 100 * clamp((rest - light(f)) * 2.2), turn_))
    ridge = Morph(lambda f: (lambda s: poly(A, (P[0] + s, P[1]), (Q[0] + s, Q[1]), D, closed=False))(high * sin(yaw(f)) / cos(yaw(f))), turn_)
    f_.stroke(ridge, "#ffffe6", 5, o=85)
    f_.stroke(z, lin((300, 22), (220, 490), (0, "#ffffff", 0.95), (0.5, "#fff3a0", 0.7), (1, "#ffb03a", 0.5)), 9)
    # White hot while it flies.
    if t.enters:
        f_.fill(z, "#ffffff", o=B(lambda f: 86 * white(f), beats(t, (home, home + 14, 2), rest=60)))
        shine(f_, z, z.bbox(), home + 22, home + 52, 0.85)
    else:
        shine(f_, z, z.bbox(), 96, 134, 0.8)
    half("ring front", 0)
    runner("run front", True)

    def fleck(g, i):
        col = ("#ffffff", "#8fe9ff", "#ffe26b")[i % 3]
        glow(g, (0, 0), 20, col, 0.6)
        g.fill(poly((0, -11), (4.5, 0), (0, 11), (-4.5, 0)), col)
    if t.enters:
        for n, (f0, p) in enumerate(stops[1:-1]):
            # Where it turns on its heel sparks fly on, out of the corner.
            burst(t, None, (lerp(p[0], 256, 0.1), lerp(p[1], 256, 0.1)), 5, f0 - 1, fleck, power=70, spread_=210, dur=28, seed=3 + n, stagger=0.2, fall=0.25,
                  lead=math.degrees(math.atan2(256 - p[1], 256 - p[0])))
        burst(t, None, c, 14, home + 1, fleck, power=212, up=0.78, spread_=352, dur=44, seed=17, stagger=0.2, fall=0.1)
        spark(t, 446, 74, go - 9, 36, dur=18)
        spark(t, 262, 120, home + 26, 46, parent=hit)
    else:
        spark(t, 276, 92, 14, 42, parent=hit, dur=44)
        spark(t, 226, 408, 104, 38, parent=hit, dur=44)


@trophy("new_year", fit=(0.97, (256, 490)), acts=True)
def globe(t):
    """A snow globe comes from far away, head over heels, and lands with a rock; the storm inside it lies down and the
    lights of the tree come on from the lowest up to the star. Then it snows, softly."""
    c, R, mid = (256, 220), 170, (256, 262)
    land = 36
    tip = come(t, (0, -214), (6, -204, "in"), (land - 4, 2, "lin"), (land + 1, 13, "out"), (land + 10, -9), (land + 21, 5), (land + 31, -2.4), (land + 42, 0), (END, 0))
    size = come(t, (0, 0.0, "lin"), (6, 0.10, "lin"), (20, 0.60, "lin"), (land, 1), (END, 1))
    down = come(t, (0, -60), (20, -34), (land - 9, -26, "in"), (land, 0), (END, 0))
    aside = come(t, (0, 96), (land, 0), (END, 0))
    stands = (lambda f: smooth((f - land + 4) / 5)) if t.enters else (lambda f: 1.0)
    # On the ground it rocks over the edge of its foot.
    root = pose(t, "globe", pivot=mid, d=(lambda f: (aside(f) + 150 * sin(tip(f)) * stands(f), down(f) - 150 * abs(sin(tip(f))) * stands(f))), r=tip, k=size,
                step=beats(t, (0, land + 44, 2), rest=60)) if t.enters else None
    yaw = add(come(t, (0, -26), (land - 2, -26), (land + 28, 14), (land + 54, -5), (land + 76, 0), (END, 0)), t.live(sway(14)))
    turn_ = Glide([0, 34, 40, 46, 52, 58, 64, 71, 80, 90, 101, 112, 126, 141, 157, END], yaw, 112) if t.enters else beats(t)
    shadow_of(t, 484, 158, height=(lambda f: -190 * (1 - smooth((f - 10) / (land - 10)))) if t.enters else None)

    def ball_at(f):
        """Where the middle of the ball is: what lies on the glass is light and does not turn with it."""
        a, k = math.radians(tip(f)), size(f)
        h = (aside(f) + 150 * sin(tip(f)) * stands(f), down(f) - 150 * abs(sin(tip(f))) * stands(f))
        x, y = c[0] - mid[0], c[1] - mid[1]
        return mid[0] + h[0] + k * (x * math.cos(a) - y * math.sin(a)) - c[0], mid[1] + h[1] + k * (x * math.sin(a) + y * math.cos(a)) - c[1]
    light = t.null("light on the glass", pivot=c, d=B(ball_at, beats(t, (0, land + 44, 2), rest=60)), s=B(lambda f: (100 * size(f),) * 2, beats(t, (0, land + 44, 2), rest=60))) if t.enters else None

    # ---- how the storm goes: it is over at 104
    storm = come(t, (0, 1), (land + 22, 1), (land + 62, 0), (END, 0))
    lain = come(t, (0, 0.0), (land + 14, 0.0), (land + 62, 1), (END, 1))            # the snow on the ground and on the tree
    whirl = come(t, (0, 0, "lin"), (land, 480, "lin"), (land + 30, 830, "out"), (land + 72, 1010), (END, 1010))

    ball = ell(*c, R)
    back = t.layer("glass back", light)
    back.stroke(ball, "#1f4f8a", 16)
    back.fill(ball, rad((230, 170), 240, (0, "#4a78c9"), (0.5, "#27488f"), (1, "#152a5e")))
    glow(back, (256, 250), 150, "#ffe08a", 0.3)

    ax = Turned(yaw, foot=482, step=turn_)
    sc = t.layer("scene", root)
    sc.clip(ell(*c, R - 4))

    def drifts(g, cols, spots):
        for (x, y, z, rx, ry), col in zip(spots, cols):
            h = g.group(d=B(lambda f, x=x, y=y, z=z: (round(ax.xyz(f, x, y, z)[0] - ax.xyz(END, x, y, z)[0] if not t.enters else ax.xyz(f, x, y, z)[0] - 256 - x, 1), 0), turn_))
            h.fill(ell(256 + x, y, rx, ry), lin((256 + x, y - ry), (256 + x, y + ry * 0.4), "#ffffff", col, tone(col, -0.1 if col != "#ffffff" else -0.03)))
    # Bare ground, and the snow on it.
    if t.enters:
        drifts(sc, ("#5a76c4", "#5a76c4", "#5a76c4"), ((-116, 380, -70, 130, 62), (114, 384, -70, 140, 66), (0, 400, 0, 220, 66)))
    cover = sc.group(pivot=(256, 400), d=B(lambda f: (0, 84 * (1 - lain(f))), beats(t, (land + 10, land + 64, 6), rest=60)))
    drifts(cover, ("#b9cdf0", "#cbdcf6"), ((-116, 372, -70, 130, 66), (114, 376, -70, 140, 70)))

    # ---- the cabin: a box with a gable, and two slabs of snow for its roof
    place = (-90, 299, -34)

    def cab(f):
        x, y = ax.xyz(f, place[0], place[1], place[2])
        return View(yaw(f) - 14, PITCH, c=(x, y), k=0.98)
    wood, fall_ = enamel("#a86249"), enamel("#dbe8ff")
    house = [[(x, y, z_) for x, y in ((40, 32), (-40, 32), (-40, -16), (0, -50), (40, -16))] for z_ in (27, -27)]
    a, b = house
    house += [[a[i], a[(i + 1) % 5], b[(i + 1) % 5], b[i]] for i in range(5)]

    def windows(i, g, lay):
        if i == 0:
            for x in (-17, 17):
                g.paint(lay(rrect(x - 9.5, 3, 19, 25, 4)), ("#ffc831", 55, 9), ("#6e3320", 100, 3), "#fff6a8")
    solid3(sc.group(), outward(house, (0, 0, 0)), cab, wood, w=12, edge=2, step=turn_, on=windows, gain=0.8)
    glow(sc.group(d=B(lambda f: (cab(f).at(0, 10, 27)[0] - 160, cab(f).at(0, 10, 27)[1] - 312), turn_)), (160, 312), 60, "#ffc831", 0.55)
    for s in (1, -1):
        q = [(0, -66), (0, -48), (s * 56, -1), (s * 60, -15)]
        slab_ = [[(x, y, z_) for x, y in q] for z_ in (36, -36)]
        slab_ += [[slab_[0][i], slab_[0][(i + 1) % 4], slab_[1][(i + 1) % 4], slab_[1][i]] for i in range(4)]
        mid_ = (s * 29, -32, 0)
        bare = sc.group(o=B(lambda f: 100 * (1 - 0.0 * lain(f)), 60))
        solid3(bare, outward(slab_, mid_), cab, fall_, w=11, edge=2, step=turn_, gain=0.5, level=0.72)
    near = sc.group(pivot=(256, 400), d=B(lambda f: (0, 84 * (1 - lain(f))), beats(t, (land + 10, land + 64, 6), rest=60)))
    drifts(near, ("#ffffff", "#ffffff"), ((0, 392, 0, 220, 66), (-108, 352, 10, 64, 20)))

    # ---- the storm: streaks of snow that go round the tree, behind it and before it
    rnd = random.Random(8)
    bands = [(118, 104, 0), (160, 138, 150), (206, 152, 40), (250, 152, 250), (296, 130, 110)]

    def ribbons(name, front):
        l = t.layer(name, root, op=land + 64)
        l.clip(ell(*c, R - 4))
        for i, (y, r, ph) in enumerate(bands if front else bands[1:4]):
            def now(f, y=y, r=r, ph=ph, i=i):
                a, long = (ph + whirl(f) * (1 + 0.08 * (i % 3))) % 360, 128
                lo, hi = (-90, 90) if front else (90, 270)
                for k in (-360, 0, 360):
                    p, q = max(a + k, lo), min(a + k + long, hi)
                    if q > p + 1:
                        break
                else:
                    p = q = hi if (a + 180 - hi) % 360 < 180 else lo
                return spline(*[(256 + r * sin(p + (q - p) * j / 3), y + r * 0.24 * cos(p + (q - p) * j / 3) - 10 * j / 3) for j in range(4)], closed=False)
            l.stroke(Morph(once(now), [*range(0, land, 6), *range(land, land + 60, 4), END]), "#ffffff", 15 + 5 * (i % 3) if front else 13, o=B(lambda f, i=i: (72 if front else 50) * clamp(storm(f) * (1.6 - 0.12 * i)), [0, land + 20, land + 30, land + 40, land + 50, land + 62, END]))
    if t.enters:
        ribbons("storm behind", False)

    # ---- the tree: three skirts of twigs that turn round the trunk
    tx = 278
    tree = t.null("tree", root, pivot=(tx, 330), r=B(add(come(t, (0, -6), (land, 9, "out"), (land + 10, -8), (land + 22, 4), (land + 36, -1), (land + 48, 0), (END, 0)), t.live(sway(1.1, 1, 0.15))), beats(t, (land - 4, land + 48, 5), rest=15)))
    T = Turned(yaw, cx=tx, foot=330, step=turn_)
    tr = t.layer("fir", tree)
    trunk = poly((tx - 11, 300), (tx + 11, 300), (tx + 13, 336), (tx - 13, 336), r=3)
    tr.stroke(trunk, "#4a2410", 13)
    tr.fill(trunk, lin((tx - 12, 0), (tx + 12, 0), "#7a4322", "#b9764a", "#7a4322"))
    green = enamel("#2fa655")
    tiers = ((298, 94, 92), (247, 76, 82), (197, 57, 76))
    for n, (yh, w, h) in enumerate(tiers):
        def skirt(f, yh=yh, w=w, h=h, n=n):
            """Its hem hangs in lobes, each at its own place round the trunk."""
            pts, off = [], 10 * (n % 2) + yaw(f)

            def hem(az):
                k = abs(cos((az - off) * 4.5))         # 1 at the lowest of a lobe, 0 between two
                r = w * lerp(0.93, 1.03, k)
                return tx + r * sin(az), yh + lerp(-4, 7, k) + r * cos(az) * 0.2
            for j in range(6, -7, -1):
                az = 20 * j + off
                pts.append((*hem(clamp(az, -88, 88)), *(() if j % 2 == 0 or abs(az) > 80 else (0,))))
            return spline((tx, yh - h, 0), (tx + w * 0.44, yh - h * 0.42), *pts, (tx - w * 0.44, yh - h * 0.42))
        m = Morph(once(skirt), turn_)
        tr.paint(m, (green.dark, 100, 15), lin((tx - w * 0.5, yh - h), (tx + w * 0.3, yh + w * 0.2), "#1f8a48", "#2fa655", "#57cf6d", "#35ad58"), lin((tx - w, 0), (tx + w, 0), (0, "#a6f59a", 0.5), (0.35, "#a6f59a", 0), (0.65, "#0d5c3a", 0), (1, "#0d5c3a", 0.6)),
                 lin((tx, yh - h), (tx, yh - h * 0.35), (0, "#0b4a33", 0.75), (1, "#0b4a33", 0)))
        # Snow on the lobes.
        for j in range(-4, 5):
            az = 40 * j + 20 * (n % 2)
            if not any(cos(az + yaw(f)) > 0.05 for f in range(END + 1)):
                continue

            def cap(f, az=az, yh=yh, w=w):
                q = az + yaw(f)
                return spline(*[(tx + w * 0.93 * sin(clamp(q + e, -88, 88)), yh - 9 - (4 if e == 0 else 0) + w * 0.93 * cos(clamp(q + e, -88, 88)) * 0.2) for e in (-13, 0, 13)], closed=False)
            tr.stroke(Morph(once(cap), turn_), "#ffffff", 8, o=B(lambda f, az=az: 94 * lain(f) * smooth(cos(az + yaw(f)) * 5), turn_))
    cols = ("#ff4d5e", "#ffd23f", "#4fb6ff", "#ff8ad0", "#ffffff")
    bulbs = [(0, az) for az in (-62, -22, 18, 58)] + [(1, az) for az in (-42, 2, 44)] + [(2, az) for az in (-26, 24)]
    for i, (n, az) in enumerate(bulbs):
        yh, w, _ = tiers[n]
        on = land + 58 + 4 * i
        lit = come(t, (0, 0), (on, 0, "out"), (on + 5, 1.6), (on + 17, 1), (END, 1))
        beat = (lambda f, i=i, lit=lit: lit(f) * (0.74 + 0.26 * math.sin(TAU * (2 * f / END + i * 0.37))) if lit(f) <= 1 else lit(f) * 0.8)

        def at(f, yh=yh, w=w, az=az):
            return T.at(f, w * 0.99, yh - 1 + (3 if abs(az) % 40 < 5 else 0), az)[:2]
        x, y = at(END)
        g = t.layer("light", tree, pivot=(x, y), d=B(lambda f, at=at, x=x, y=y: (at(f)[0] - x, at(f)[1] - y), turn_),
                    s=B(lambda f, lit=lit: (100 * (0.92 + 0.08 * min(lit(f), 1) + 0.8 * max(lit(f) - 1, 0)),) * 2, beats(t, (on, on + 18, 3), rest=60)))
        col = cols[i % 5]
        slow = beats(t, (on, on + 18, 3), rest=12)
        glow(g, (x, y), 28, col, 0.95, opacity=B(lambda f, beat=beat: 100 * clamp(beat(f)), slow))
        g.fill(ell(x, y, 10.4), green.dark)
        g.fill(ell(x, y, 7.6), tone(col, -0.38))
        g.fill(ell(x, y, 7.6), tone(col, 0.04), o=B(lambda f, lit=lit, beat=beat: 100 * clamp(0.35 * min(lit(f), 1) + 0.65 * beat(f)), slow))
        g.fill(ell(x - 2.4, y - 2.8, 2.5), "#ffffff", o=95)
    on = land + 58 + 4 * len(bulbs) + 4
    lit = come(t, (0, 0), (on, 0, "out"), (on + 6, 1.5), (on + 20, 1), (END, 1))
    fast = beats(t, (on, on + 20, 2), rest=15)
    sy = 112
    top = t.layer("star", tree, pivot=(tx, sy), s=B(lambda f: (100 * (0.94 + 0.06 * min(lit(f), 1) + 0.7 * max(lit(f) - 1, 0)),) * 2, fast))
    glow(top, (tx, sy), 74, "#ffe26b", 0.95, opacity=B(lambda f: 100 * clamp(lit(f)) * (0.88 + 0.12 * math.cos(TAU * 2 * f / END)), fast))
    s = star(tx, sy, 30, 13.5, 5, round_out=3)
    face = slab(top, (tx, sy), s, 13, lambda f: 1.6 * yaw(f), GOLD, w=12, n=3, step=turn_)
    face.fill(s, lin((tx - 26, sy - 28), (tx + 26, sy + 28), "#d9a24a", "#b9782a", "#93581c"))
    face.fill(s, lin((tx - 26, sy - 28), (tx + 26, sy + 28), *GOLD.fill[1:6]), o=B(lambda f: 100 * clamp(lit(f)), fast))
    face.stroke(s, "#fff6c0", 2.4, o=B(lambda f: 90 * clamp(lit(f)), fast))

    if t.enters:
        veil = t.layer("veil", root, op=land + 64)
        veil.fill(ell(*c, R - 4), rad((256, 240), 180, (0, "#f4f9ff", 0.9), (0.7, "#dbe8ff", 0.86), (1, "#b9d0f7", 0.7)), o=B(lambda f: 78 * storm(f), [0, *range(land + 20, land + 64, 6), END]))
        ribbons("storm", True)

    snow = t.layer("snow", root)
    snow.clip(ell(*c, R - 6))
    for i in range(24 if not t.enters else 36):
        x0, y0, r, z = 100 + (i * 73) % 312, (i * 97) % 360, 3.8 + (i * 7) % 4, 90 * math.sin(i * 1.9)
        ry, rr, ph = 104 + (i * 41) % 206, 70 + (i * 29) % 74, i * 137.5

        def at(f, x0=x0, y0=y0, i=i, z=z, ry=ry, rr=rr, ph=ph):
            x, y = x0 + 14 * math.sin(TAU * f / END + i) + z * sin(yaw(f)), 40 + (y0 + 360 * f / END) % 360
            if t.enters:
                a, k = ph + whirl(f) * 1.1, smooth((f - land - 26 - i % 9) / 30)
                x, y = lerp(256 + rr * sin(a), x, k), lerp(ry + 22 * cos(a), y, k)
            return x - 256, y - 220

        def seen(f, y0=y0, i=i):
            k = ((y0 + 360 * f / END) % 360) / 360
            return 100 * lerp(clamp(min(k, 1 - k) * 14), 1, 1 - smooth((f - land - 26 - i % 9) / 30) if t.enters else 0) * (1 if i < 24 else storm(f))
        # A flake that has come down begins again at the top, and nobody sees it go.
        again = round((360 - y0) / 360 * END) % END
        jump = {q for q in (again - 1, again, again + 1, again - 9, again + 9) if 0 < q < END}
        g = snow.group(pivot=c, d=B(at, sorted({*beats(t, (0, land, 9), (land, land + 66, 6), rest=30), *jump})), o=B(seen, sorted({*beats(t, rest=30), *jump})))
        g.fill(ell(*c, r), "#ffffff")

    gl = t.layer("glass", light)
    gl.fill(ball, rad(c, R, (0.62, "#bfe6ff", 0), (0.9, "#bfe6ff", 0.22), (1, "#e9f8ff", 0.5)))
    gl.stroke(ball, lin((120, 60), (390, 380), "#f2fbff", "#8fd0f5", "#4a90cf", "#cdeeff"), 8)

    # ---- the foot: turned wood between two rims of gold
    base = t.layer("base", root)
    red = enamel("#d8263a")
    side = [(124, 372, 0), (129, 396), (139, 424), (156, 452, 0)]
    foot_ = join(arc(256, 372, 124, 24, 180, 0, 6), spline((380, 372, 0), (396, 420), (412, 452, 0), closed=False), arc(256, 452, 156, 26, 0, 180, 8), spline((100, 452, 0), (116, 420), (132, 372, 0), closed=False))
    base.stroke(foot_, red.dark, 16)
    base.fill(foot_, lin((100, 380), (412, 400), "#a80f24", "#f0485a", "#ff8f94", "#e0303f", "#b01226", "#7f0819"))
    reach = radius(side)
    for az in (-76, -52, 52, 76, 100, -100):
        r_ = reach(440)
        g = ax.spot(base, r_, 440 - r_ * sin(PITCH), az)
        g.fill(poly((256, 422), (270, 440), (256, 458), (242, 440), r=3), GOLD.dark)
        g.fill(poly((256, 428), (265, 440), (256, 452), (247, 440), r=2), lin((250, 428), (262, 452), "#fff2a0", "#ffc72e", "#d97a10"))
    # Both rims are turned: nothing on them tells how far they have gone round.
    for y, r0, r1 in ((372, 126, 128), (446, 155, 158)):
        h = join(arc(256, y, r0 + 3, 25, 0, 180, 8), arc(256, y + 17, r1 + 3, 25, 180, 0, 8))
        base.stroke(h, GOLD.dark, 12)
        base.fill(h, lin((96, y), (416, y), *round_bands(GOLD)))
        base.stroke(arc(256, y + 5, r0, 24.5, 14, 166, 8), GOLD.hi, 3.4, o=90)
    plate = rrect(196, 410, 120, 42, 12)
    base.paint(ax.wrap(plate, reach), (GOLD.dark, 100, 14), lin((196, 410), (316, 452), *GOLD.fill), (GOLD.hi, 90, 4))
    base.fill(ax.wrap(text("01.01", FONT, 30, 255, 432, -1), reach), GOLD.dark)

    hi = t.layer("highlights", light)
    hi.stroke(arc(*c, R - 24, R - 24, 192, 244, 5), "#ffffff", 15, o=85)
    hi.stroke(arc(*c, R - 24, R - 24, 254, 264, 3), "#ffffff", 15, o=85)
    hi.stroke(arc(*c, R - 20, R - 20, 12, 50, 4), "#ffffff", 7, o=50)
    if t.enters:
        spark(t, tx + 4, sy - 6, on + 2, 54, parent=tree, dur=28)
        spark(t, 372, 404, land + 20, 36, parent=root)
    else:
        spark(t, 148, 120, 30, 36, dur=44)
        spark(t, 372, 404, 112, 34, dur=44)


@trophy("hidden", fit=(0.97, (256, 490)), acts=True)
def covered(t):
    """An empty stand; a cloth opens out in the air, falls on it, and hangs on something that was not to be seen. A
    question mark claps on to it. Then a corner lifts, two eyes look out, see that they are being looked at, and the
    cloth is down. What it is stays its secret."""
    vio = enamel("#7a3fe0")
    set_, opens, falls, hung, clap = 17, 9, 31, 45, 61        # the stand is there; the cloth; the sign claps on
    peek = 80
    yaw = add(come(t, (0, -34), (opens, -34, "out"), (hung, 12), (hung + 20, -5), (peek + 6, 0), (END, 0)), t.live(sway(14)))
    fly = come(t, (0, 0.0), (opens, 0.0, "lin"), (opens + 9, 0.40, "lin"), (opens + 18, 1.0), (END, 1))                # how near it is
    wide = come(t, (0, 0.42), (opens + 3, 0.42), (opens + 19, 1.05), (falls + 6, 0.98), (hung - 2, 0.90), (hung + 7, 1.07), (hung + 17, 0.975), (hung + 28, 1), (END, 1))
    hangs = come(t, (0, 0.0), (falls - 3, 0.0, "in"), (hung, 1), (END, 1))                  # 0: a canopy in the air; 1: hung on something
    top = come(t, (0, 150), (opens, 112), (opens + 18, 60), (falls, 56), (falls + 9, 52, "in"), (hung, 78), (hung + 8, 54), (hung + 18, 63), (hung + 28, 60), (clap + 14, 60), (peek + 38, 60, "in"),
               (peek + 45, 68), (peek + 54, 57), (peek + 64, 60), (END, 60))
    hem_ = come(t, (0, 200), (opens, 200), (opens + 14, 176), (falls - 2, 154, "in"), (hung, 436), (hung + 8, 415), (hung + 18, 427), (hung + 28, 424), (END, 424))
    lean = add(come(t, (0, 0.0), (hung - 4, 0), (hung + 6, 7), (hung + 18, -4), (hung + 30, 0), (clap - 1, 0, "out"), (clap + 5, -9), (clap + 14, 5), (peek, -5), (peek + 38, -7, "in"), (peek + 46, 5), (peek + 56, -2), (peek + 66, 0), (END, 0)),
               t.live(sway(2.2, 1, 0.3)))
    breath = t.live(sway(1, 2, 0.1))
    lift = add(come(t, (0, 0), (peek - 9, 0), (peek - 3, 0.26), (peek + 1, 0.18), (peek + 9, 1.04), (peek + 15, 1), (peek + 33, 1), (peek + 37, 1.08, "in"), (peek + 43, -0.05), (peek + 51, 0.05), (peek + 60, 0), (END, 0)),
               (lambda f: 0.0) if t.enters else (lambda f: 0.15 * during(f, 84, 138, 24) * (0.8 + 0.2 * math.sin(f * 0.35))))
    fall_rock = (lambda f: 6 * math.sin((f - peek - 42) * 0.42) * during(f, peek + 40, peek + 80, 30)) if t.enters else (lambda f: 0.0)

    # ---- the cloth: a bell round the axis, its hem in folds
    bell = ((0, 60), (48, 69), (88, 94), (114, 140), (124, 200), (130, 262), (138, 322), (153, 378), (174, 424))
    canopy = ((0, 0.0), (56, 0.03), (104, 0.11), (142, 0.23), (168, 0.38), (186, 0.54), (197, 0.70), (204, 0.86), (208, 1.0))

    def ring_(f, i):
        """Radius and height of the cloth at step i (0: the top, 8: the hem)."""
        j = min(int(i), 7)
        k = i - j
        r0, y0 = [lerp(a, b, k) for a, b in zip(bell[j], bell[j + 1])]
        r1, y1 = [lerp(a, b, k) for a, b in zip(canopy[j], canopy[j + 1])]
        h = lerp(y1, (y0 - 60) / 364, hangs(f))
        return lerp(r1, r0, hangs(f)) * wide(f) * (1 + 0.011 * breath(f) * math.sin(math.pi * h)), lerp(top(f), hem_(f), h) - 1.6 * breath(f) * (1 - h), h

    def surf(f, az, i, up=True):
        """Where a point of the cloth is seen: az degrees round, step i down."""
        r, y, h = ring_(f, i)
        a = clamp(az + yaw(f), -90, 90)
        if i > 0:
            fold = cos(9 * (a - yaw(f)))                # the folds go round with it
            r *= 1 + 0.05 * h * h * fold
            y += 9 * h ** 6 * fold
        x, y = 256 + r * sin(a), y + r * cos(a) * 0.2 * h
        x += lean(f) * (1 - h) ** 1.2 * 1.4 * hangs(f)
        y += (3.2 * math.sin(TAU * 2 * f / END + az * 0.06) + fall_rock(f) * math.sin(az * 0.05)) * h ** 4
        L = lift(f) if up else 0
        if L:
            k, low = smooth((x - 164) / 184), clamp((y - 246) / 200)
            y -= L * 132 * k * low
            x += L * 36 * k * low
        return x, y, cos(az + yaw(f))
    if t.enters:
        slow = [0, opens, *range(opens + 3, falls, 4), *range(falls, hung + 1, 2), *range(hung + 4, hung + 30, 4), clap + 3, clap + 8, clap + 13, *range(peek - 9, peek + 12, 3), peek + 15, peek + 24, *range(peek + 33, peek + 46, 2), *range(peek + 49, peek + 66, 4),
                156, 165, 173, END]
        slow = Glide([f for f in slow if f <= END], yaw, peek + 48)
    else:
        slow = Glide([*range(0, 84, 9), *range(84, 139, 6), *range(144, END, 9)], yaw)

    def hem_line(f, up=True, dy=0.0, far=90):
        out = []
        for j in range(-6, 7):
            az = 20 * j
            x, y, _ = surf(f, clamp(az + yaw(f), -far, far) - yaw(f), 8, up)
            out.append((x, y + dy))
        return out

    def outline_(f, up=True):
        h = hem_line(f, up)
        edge = [i for i in (1, 2, 3, 4.5, 6, 7.2)]
        right, left = ([surf(f, s * 90 - yaw(f), i, up)[:2] for i in edge] for s in (1, -1))
        x, y, _ = surf(f, 0, 0, up)
        return spline((x, y), *right, (*h[-1], 0), *h[-2:0:-1], (*h[0], 0), *left[::-1])

    # ---- the stand
    far = come(t, (0, 0.0, "lin"), (4, 0.16, "in"), (set_ - 4, 1.02), (set_, 1), (END, 1))
    at_ = come(t, (0, -140, "lin"), (4, -128, "out"), (9, -150, "in"), (set_, 0), (set_ + 6, -7), (set_ + 12, 0), (END, 0))
    shadow_of(t, 484, 172, height=(lambda f: -190 * (1 - smooth(f / set_))) if t.enters else None)
    stand = t.null("stand", pivot=(256, 470), d=B(lambda f: (0, at_(f)), beats(t, (0, set_ + 12, 2), rest=60)), s=B(lambda f: (100 * far(f),) * 2, beats(t, (0, set_, 2), rest=60)))
    base = t.layer("base", stand)
    ax = Turned(add(yaw, come(t, (0, 60), (set_ + 10, 0), (END, 0))), foot=463, step=slow if not t.enters else Glide([0, 4, 9, 14, 20, 28, 36, 44, 54, 64, 76, 90, 110, 130, 150, 165, END], yaw, 60))
    prof = [(142, 430, 0), (148, 438), (152, 463, 0)]
    ax.metal(base, prof, enamel("#544a7c"), up=0.25, down=0.45, strips=False)
    base.paint(ax.ring(142, 430), ("#1d1830", 100, 6), lin((110, 400), (400, 450), "#6d6296", "#51477a", "#322a50"))
    for y, r in ((433, 145), (461, 152)):
        base.stroke(ax.half(r, y, a0=4, a1=176), GOLD.dark, 13)
        base.stroke(ax.half(r, y, a0=4, a1=176), lin((104, 0), (408, 0), *round_bands(GOLD)), 7)
    for az in range(-150, 180, 30):
        g = ax.spot(base, 150, 449, az)
        y_ = 449 + 150 * sin(PITCH)
        g.fill(ell(256, y_, 7.4), GOLD.dark)
        g.fill(ell(256, y_, 5), "#ffd24a")

    # The far side of the cloth, seen from within when the corner goes up, and who is in there.
    if True:
        seen = dict(ip=peek - 12, op=peek + 48) if t.enters else {}
        lining = t.layer("lining", **seen)
        inner = outline_(END, False).scale(0.955, None, (256, 446)).map(lambda x, y: (x, max(y, 300)))
        lining.stroke(inner, "#1c0a48", 10)
        lining.fill(inner, rad((330, 400), 190, (0, "#1d0b49"), (0.6, "#12062f"), (1, "#0b031f")))
    if t.enters:
        p0 = peek
        blink_ = keyed((0, 0), (p0 + 4, 0), (p0 + 9, 1), (p0 + 15, 1), (p0 + 17, 0.06), (p0 + 19, 0.06), (p0 + 22, 1), (p0 + 29, 1), (p0 + 31, 1.16), (p0 + 36, 1.16), (p0 + 39, 0), (END, 0))
        look = keyed((0, -1), (p0 + 12, -1), (p0 + 17, 1), (p0 + 25, 1), (p0 + 28, 0), (END, 0))
        peep = t.null("peep", pivot=(347, 414), d=B(lambda f: (8 * look(f) * (f < p0 + 29), 14 * (1 - smooth((f - p0 - 2) / 9)) + 26 * smooth((f - p0 - 36) / 5)), 2), r=B(lambda f: 5 * look(f) + 3, 2))
        for dx in (-31, 31):
            e = t.layer("eye", peep, pivot=(347 + dx, 414), s=B(lambda f: (100 * (0.9 + 0.1 * blink_(f)) * (blink_(f) > 0.02), 100 * blink_(f)), 1), **seen)
            glow(e, (347 + dx, 414), 52, "#ffd84a", 0.55)
            w = ell(347 + dx, 414, 25, 28)
            e.fill(w, rad((347 + dx - 6, 404), 40, "#ffffd8", "#ffe45c", "#ffab1a"))
            pup = e.group(pivot=(347 + dx, 414), d=B(lambda f: (10 * look(f), 3), 2), s=B(lambda f: (100 * (1 + 0.30 * smooth((f - p0 - 28) / 4)),) * 2, 2))
            pup.fill(ell(347 + dx, 414, 11.5, 14), "#1a0638")
            pup.fill(ell(347 + dx - 4, 408, 4.4), "#ffffff")

    # ---- the cloth itself
    live = dict(ip=opens) if t.enters else {}
    near_ = t.null("cloth in the air", pivot=(256, 130), s=B(lambda f: (100 * fly(f),) * 2, beats(t, (opens, opens + 18, 2), rest=60))) if t.enters else None
    l = t.layer("cloth", near_, **live)
    l.paint(Morph(once(outline_), slow), (vio.dark, 100, 17), lin((120, 70), (420, 450), "#bb92ff", "#9560f5", "#7a3fe0", "#5a24b8", "#3f1390"))
    folds = t.layer("folds", near_, **live)

    def fold_(az, i0, half, paint):
        def now(f):
            a = az + yaw(f)
            near = clamp(a, -86, 86) - yaw(f)
            p, m0, m1, b0, b1 = surf(f, near, i0), surf(f, near - half * 0.45, 6.4), surf(f, near + half * 0.45, 6.4), surf(f, near - half, 7.9), surf(f, near + half, 7.9)
            return Path([(*p[:2],) * 3, (*b1[:2], *m1[:2], *b1[:2]), (*b0[:2], *b0[:2], *m0[:2])])
        folds.fill(Morph(once(now), slow), paint, o=B(lambda f: 100 * smooth((cos(az + yaw(f)) - 0.12) * 4), slow))
    for j in range(-3, 3):
        az = 40 * j + 20
        fold_(az, (3.2, 5.2, 4.2)[j % 3], 8.5, lin((256, 190), (256, 460), (0, "#2a0a72", 0), (0.4, "#2a0a72", 0.45), (1, "#22065f", 0.85)))
    for j in range(-2, 3):
        fold_(40 * j - 4, (4.6, 5.0, 4.0)[j % 3], 4.6, lin((256, 210), (256, 460), (0, "#dcc4ff", 0), (0.5, "#dcc4ff", 0.5), (1, "#c9a6ff", 0.55)))
    for n, (az, i, r) in enumerate(((-37, 3.2, 17), (46, 2.35, 21), (-62, 5.6, 15), (44, 5.4, 16), (2, 6.35, 14), (84, 4.3, 17), (-92, 3.9, 17))):
        def at(f, az=az, i=i):
            x, y, z = surf(f, az, i)
            return x, y
        x, y = at(END)
        stitch = folds.group(pivot=(x, y), d=B(lambda f, at=at, x=x, y=y: (at(f)[0] - x, at(f)[1] - y), slow), s=B(lambda f, az=az: (100 * clamp(cos(az + yaw(f)) * 1.1, 0.02, 1), 100), slow),
                             o=B(lambda f, az=az, n=n: (82 + 18 * math.sin(TAU * (2 * f / END + n / 7))) * smooth((cos(az + yaw(f)) - 0.08) * 5), beats(t, (opens, peek, 9), rest=15)))
        stitch.fill(spark_path(r, 0.31).move(x, y), "#ffde81" if n % 2 else "#dccbff")
    sheen = folds.group(pivot=(200, 118), d=B(lambda f: (0.8 * lean(f), top(f) - 60), slow), o=B(lambda f: 100 * hangs(f), beats(t, (falls, hung, 4), rest=60)))
    sheen.fill(ell(202, 122, 54, 31, -36), rad((202, 122), 54, (0, "#ffffff", 0.6), (1, "#ffffff", 0)))

    trim_ = t.layer("hem", near_, **live)
    band = Morph(once(lambda f: spline(*hem_line(f, dy=-8, far=74), closed=False)), slow)
    trim_.paint(band, (GOLD.dark, 100, 29), (lin((82, 430), (430, 460), *GOLD.fill), 100, 17))
    trim_.group(d=(0, -4)).stroke(band, GOLD.hi, 3.6, o=80)
    for s in (1, -1):
        def at(f, s=s):
            return surf(f, s * 65, 8)[:2]
        x, y = at(END)

        def swing_(f, at=at, s=s):
            k = clamp(1.6 * (at(max(f - 5, 0))[0] - at(f)[0]) + s * 0.55 * (at(f)[1] - at(max(f - 5, 0))[1]), -46, 46) * clamp(f / 8) if t.enters and f < 160 else 0.0
            return k * (1 - smooth((f - 140) / 20)) + 4 * math.sin(TAU * 2 * f / END + s)
        g = t.layer("tassel", near_, pivot=(x, y), d=B(lambda f, at=at, x=x, y=y: (at(f)[0] - x, at(f)[1] - y), slow), r=B(swing_, beats(t, (opens, peek + 60, 4), rest=12)), **live)
        fringe = poly((x - 7, y + 10), (x + 7, y + 10), (x + 14, y + 36), (x + 5, y + 33), (x, y + 38), (x - 5, y + 33), (x - 14, y + 36))
        g.stroke(fringe, GOLD.dark, 11)
        g.fill(fringe, lin((x - 14, y), (x + 14, y), *GOLD.fill[1:]))
        g.stroke(ell(x, y, 11.5), GOLD.dark, 11)
        g.fill(ell(x, y, 11.5), rad((x - 4, y - 5), 18, "#fff7c0", GOLD.fill[1], GOLD.fill[3]))

    # ---- the question mark: thick, of gold, a little off the cloth
    sign = (256, 236)
    comes_ = come(t, (0, 1), (clap - 20, 1, "in"), (clap, 0), (END, 0))                   # 1: far away yet
    turn_ = add(yaw, come(t, (0, -330), (clap - 20, -330, "lin"), (clap, 0), (END, 0)))
    face_ = come(t, (0, 0.0), (clap - 20, 0.0), (clap - 14, 0.24), (clap - 1, 1.18, "in"), (clap + 3, 0.97), (clap + 12, 1.02), (clap + 22, 1), (END, 1))

    def rides(f):
        x = 118 * sin(yaw(f)) + lean(f) * 0.6
        return x * (1 - comes_(f)) + 128 * comes_(f), -118 * math.sin(math.pi * comes_(f)) * 0.5 - 20 * comes_(f) + (top(f) - 60) * 0.6 * (1 - comes_(f)) - 1.2 * breath(f)
    fine = beats(t, (clap - 20, clap + 24, 2), (peek - 6, peek + 66, 5), rest=9)
    q = t.layer("question", pivot=sign, d=B(rides, fine), r=B(lambda f: 0.62 * lean(f) + 24 * comes_(f) + 1.4 * breath(f) * 0.8, fine), s=B(lambda f: (100 * face_(f),) * 2, fine), **(dict(ip=clap - 20) if t.enters else {}))
    g = text("?", FONT, 214, sign[0], sign[1] + 2)
    q.group(o=B(lambda f: 62 * smooth((f - clap + 4) / 5) if t.enters else 62, fine), d=B(lambda f: (4 - 0.35 * yaw(f), 10), fine)).stroke(g, "#2a0a66", 30)
    face = slab(q, sign, g, 22, turn_, GOLD, w=23, n=4, step=fine)
    face.fill(g, lin((190, 150), (330, 330), *GOLD.fill))
    face.stroke(g, lin((190, 150), (330, 330), (0, GOLD.hi, 1), (0.5, GOLD.hi, 0.6), (1, GOLD.hi, 0.1)), 4.5)
    if t.enters:
        spark(t, 316, 168, clap + 4, 46, dur=30)
        spark(t, 214, 176, 146, 40, dur=30)
    else:
        spark(t, 316, 168, 26, 42, dur=44)
        spark(t, 200, 300, 118, 34, dur=44)
