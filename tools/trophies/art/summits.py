"""The last steps of the ladders: 100 TB given, 1000 downloads, 10 TB taken."""
from art import trophy
from art.beasts import part
from art.intake import PITCH_M, Horseshoe, brick, flat_shadow, rocking, toss
from space import *  # noqa: F403


@trophy("up_100t", acts=True)
def galaxy(t):
    """Beyond the balloon, the rocket and the planet: a star lights up in the dark, a whole galaxy unwinds out of it and
    lies down, and goes on turning slowly."""
    c, R, wound = (256, 256), 234, 0.84
    # Four arms alike, so a quarter of a turn closes the loop.
    spin_ = add(come(t, (0, 500, "go"), (124, 0), (END, 0)), lambda f: -90 * (f - (END if t.enters else 0)) / END)
    turns = come(t, (0, 1.9), (24, 1.9, "out"), (84, 0.78), (106, 0.86), (124, wound), (END, wound))
    grow = come(t, (0, 0.0), (20, 0.0, "out"), (70, 1.04), (90, 0.985), (108, 1), (END, 1))
    lay = add(come(t, (0, 0.88), (40, 0.86), (88, 0.47), (110, 0.55), (128, 0.53), (END, 0.53)), t.live(sway(0.035)))
    roll = add(come(t, (0, -10), (40, -10), (88, -26), (112, -21), (130, -22), (END, -22)), t.live(sway(2.5, 1, 0.2)))
    keys = [*range(18, 90, 4), *range(90, 126, 7), 126] if t.enters else 60
    slow = 3 if t.enters else swing()
    hold = 0.75        # the arms wind round this part of their length

    def spiral(k, tw, side=0.0, w=0.0, r0=26, r1=R, a0=0.0):
        """A point of an arm: k along it (0 in the middle), `side` across it (-1 to 1)."""
        h = w * (0.35 + 0.65 * smooth(k / 0.45)) * max(1 - smooth((k - 0.5) / 0.5), 0) ** 0.7
        r, a = max(r0 + (r1 - r0) * max(k, 0) ** 0.9 + side * h, 3), a0 + TAU * tw * (k - hold)
        return c[0] + r * math.cos(a), c[1] + r * math.sin(a)

    def run(ks, tw, **kw):
        """The curve through those points with its true handles, so that few points are enough."""
        out = []
        for i, k in enumerate(ks):
            p, a, b = spiral(k, tw, **kw), spiral(k - 0.002, tw, **kw), spiral(k + 0.002, tw, **kw)
            if k < 0.002:
                a = tuple(2 * u - v for u, v in zip(p, b))
            if k > 0.998:
                b = tuple(2 * u - v for u, v in zip(p, a))
            dx, dy = (b[0] - a[0]) / 0.004, (b[1] - a[1]) / 0.004
            u, v = (ks[i - 1] - k) / 3 if i else 0, (ks[i + 1] - k) / 3 if i < len(ks) - 1 else 0
            out.append((*p, p[0] + dx * u, p[1] + dy * u, p[0] + dx * v, p[1] + dy * v))
        return Path(out, False)

    def bent(fn):
        return Morph(fn, keys) if t.enters else fn(0)

    def arm(w, n=6, **kw):
        ks = [i / n for i in range(n + 1)]
        return bent(lambda f: join(run(ks, turns(f), side=1, w=w, **kw), run(ks[::-1], turns(f), side=-1, w=w, **kw)))
    wide = arm(27)
    ridge = bent(lambda f: run([0.16 + 0.70 * i / 4 for i in range(5)], turns(f), side=0.28, w=27))

    # ---- the sky behind
    lit_up = come(t, (0, 0.0, "out"), (16, 0.42), (26, 0.36), (70, 1.05), (92, 1), (END, 1))
    far = t.layer("halo", pivot=c, s=B(lambda f: (100 * lit_up(f) + 3 * t.live(sway(1))(f),) * 2, slow))
    glow(far, c, 250, "#8a5bff", 0.5)
    if not t.enters:
        tail = t.layer("comet", ip=70, op=122, pivot=(0, 0), d=K((70, (430, 40), "soft"), (122, (200, 152))), s=K((70, (0, 0), "out"), (86, (90, 90)), (122, (0, 0))))
        tail.fill(poly((0, -6), (86, -43), (2, 6)), lin((0, 0), (86, -43), (0, "#d2faff", 1), (1, "#64abff", 0)))
        tail.fill(spark_path(21), "#ffffff")
    tilt = t.null("tilt", pivot=c, r=B(roll, slow), d=B(lambda f: (0, t.live(sway(-5))(f)), slow))

    # ---- three worlds, thrown out of the middle to their places
    out_ = come(t, (0, 0.0), (52, 0.0, "out"), (86, 1.06), (104, 0.98), (120, 1), (END, 1))
    late_ = come(t, (0, -150), (52, -150, "out"), (118, 0), (END, 0))

    def worlds(name, front):
        for i, (r, q, m, a0) in enumerate(((212, 22, GOLD, 12), (224, 17, enamel("#34c77b"), 163), (196, 15, enamel("#ff5a6b"), 118))):
            def at(f, r=r, a0=a0, i=i):
                a = a0 + late_(f) + t.live(sway(5, 1, i / 3))(f)
                return c[0] + r * out_(f) * cos(a), c[1] + r * out_(f) * (lay(f) - 0.02) * sin(a) - 6, sin(a)
            here = B(lambda f, at=at: 100 if (at(f)[2] > 0) == front else 0, 1)
            if not any(here.fn(f) for f in range(END + 1)):
                continue
            l = t.layer(name, tilt, pivot=(0, 0), d=B(lambda f, at=at: at(f)[:2], slow), o=here, s=B(lambda f, at=at: (100 * clamp(out_(f) * 1.5 - 0.3, 0, 1.1) * (1 + 0.16 * at(f)[2]),) * 2, slow))
            p = ell(0, 0, q)
            shade_ = rad((-q * 0.35, -q * 0.4), q * 1.7, (0, "#ffffff"), (0.35, m.fill[0]), (1, m.lo))
            l.paint(p, (m.dark, 100, 13), shade_)
            if i == 0:
                l.paint(ell(0, 0, q * 1.7, q * 0.5, 8), (GOLD.dark, 100, 9), ("#ffe68c", 100, 4))
                l.fill(join(arc(0, 0, q - 2, q - 2, 188, 368, 4)), shade_)
    worlds("world back", False)

    # ---- the disc
    flat = t.null("flat", tilt, pivot=c, s=B(lambda f: (100, 100 * lay(f)), slow))
    size, turn = B(lambda f: (100 * grow(f),) * 2, 3) if t.enters else (100, 100), B(spin_, 3) if t.enters else K((0, 0, "lin"), (END, -90))
    mist = t.layer("mist", flat, pivot=c, s=size)
    mist.fill(ell(*c, 226), rad(c, 226, (0, "#ff9ee6", 0.9), (0.35, "#a05cff", 0.72), (0.7, "#4b3fd0", 0.5), (1, "#2d2a9c", 0)))
    under, top = (t.layer(n, flat, pivot=c, r=turn, s=size, **kw) for n, kw in (("thick", {"d": B(lambda f: (0, 24 * grow(f)), 4) if t.enters else (0, 24)}), ("arms", {})))
    for j in range(4):
        under.group(pivot=c, r=90 * j).paint(wide, ("#160f45", 100, 14), "#33259a")
    for j in range(4):
        g = top.group(pivot=c, r=90 * j)
        g.paint(wide, ("#1d1457", 100, 14), rad(c, R, (0, "#fff6d8"), (0.18, "#ffc4ea"), (0.36, "#f08be8"), (0.55, "#a678ff"), (0.76, "#5f7bff"), (1, "#3fd8ff")))
        g.stroke(ridge, "#ffffff", 6, o=48)
        # Stars that ride on the arms and lie on the disc with them.
        for i in range(8):
            k, off, q = 0.24 + 0.72 * ((i * 0.618) % 1), 0.7 * math.cos(i * 2.3), 3.4 + (i * 7) % 4 * 0.9
            place = (lambda f, k=k, off=off: tuple(round(v, 1) for v in spiral(k, turns(f), off, 27)))
            h = g.group(d=B(place, keys) if t.enters else place(0))
            h.fill(ell(0, 0, q, q * 1.15) if i % 4 else spark_path(q * 3.1, 0.26), ("#ffffff", "#fff3a0", "#c9f5ff")[i % 3])

    # ---- the core
    beat = add(come(t, (0, 0.0, "out"), (14, 0.62), (24, 0.5, "out"), (40, 1.16), (58, 0.94), (74, 1), (END, 1)), t.live(sway(0.03, 2)))
    core = t.layer("core", tilt, pivot=c, s=B(lambda f: (100 * beat(f),) * 2, slow if t.enters else swing(2)))
    glow(core, c, 132, "#ff9ad0", 0.75)
    glow(core, c, 100, "#ffe08a", 1.0)
    ball = ell(*c, 50, 43)
    core.paint(ball, ("#d25a26", 100, 13), rad((c[0], c[1] - 4), 54, (0, "#ffffff"), (0.38, "#fffbe2"), (0.66, "#ffe58a"), (0.86, "#ffc04a"), (1, "#ff9140")))
    core.stroke(ell(*c, 45, 38), lin((222, 222), (284, 286), (0, "#ffffff", 0.95), (0.45, "#ffffff", 0.1), (1, "#ffffff", 0)), 5)
    worlds("world front", True)
    if t.enters:
        spark(t, 256, 256, 0, 84, tint="#ffe9b0", dur=26)
        for x, y, t0, s in ((104, 122, 84, 40), (424, 372, 104, 36)):
            spark(t, x, y, t0, s, tint="#c9b4ff", dur=36)
    else:
        for x, y, t0, s in ((104, 122, 6, 38), (424, 372, 128, 38), (120, 396, 52, 32)):
            spark(t, x, y, t0, s, tint="#c9b4ff", dur=44)


@trophy("downloads_1000", fit=(1.0, (256, 480)), acts=True)
def great_magnet(t):
    """The golden magnet swings up on its feet, a ruby grows out of the light between its poles, and out of the ruby bursts
    a ring of cubes that flies round it and stays."""
    up, lit_, out = 26, 40, 68         # it stands; the light comes; the ring bursts out
    red, n = enamel("#e0222f"), 6
    pitch = come(t, (0, 82), (4, 82), (up, 7, "out"), (up + 13, 24), (up + 27, 16), (up + 41, PITCH_M), (END, PITCH_M))
    yaw = add(come(t, (0, -34), (up, -22, "out"), (up + 20, -13), (out, -16), (END, -16)), (lambda f: ring(f, out, -7, 36, 0.05)) if t.enters else (lambda f: 0.0), t.live(sway(12)))
    tilt = add((lambda f: ring(f, out, 3.2, 34, 0.05)) if t.enters else (lambda f: 0.0), t.live(sway(1.2)))
    squash = come(t, (0, 0), (up - 4, -0.03), (up, -0.02, "out"), (up + 5, 0.06), (up + 15, -0.02), (up + 26, 0), (out - 8, 0.02), (out, 0.05, "out"), (out + 7, -0.045), (out + 18, 0.025), (out + 30, 0), (END, 0))
    step = Glide([*range(0, 28, 4), 30, 36, 44, 56, out, 77, 88, 102, 118, 136, 154], yaw, 28) if t.enters else swing()
    m = Horseshoe(yaw, pitch, step, r=112, w=84, leg=118, deep=80, foot=464)
    grow = come(t, (0, 0.0, "out"), (up - 2, 1), (END, 1))
    flat_shadow(t, 484, 140, grow)
    root = rocking(t, m, tilt, squash, t.null("up", pivot=(CX, 480), d=B(lambda f: (0, -92 * max(0, sin(pitch(f)) - sin(24)) * grow(f)), 2), s=B(lambda f: (100 * grow(f),) * 2, 2)) if t.enters else None)

    # ---- what hangs between the poles, and what goes round it
    c = (CX, m.at(END, 0, m.top + 14)[1])
    hub = (CX, c[1] + 19)
    shine_ = add(come(t, (0, 0), (lit_ - 6, 0), (lit_ + 14, 0.9), (out - 2, 1.35, "out"), (out + 30, 0.85), (END, 0.8)), t.live(sway(0.08, 2)))
    halo(t, c, 205, "#ffc24a", 0.6, shine_, root)
    size = come(t, (0, 0.0), (out, 0.0, "out"), (out + 14, 1.03), (out + 27, 0.98), (out + 40, 1), (END, 1))
    # Out of its rush the ring comes to rest; then it only drifts a little to and fro.
    turn = add(come(t, (0, -315), (out, -315, "out"), (150, 15), (END, 15)), t.live(sway(17, 1, 0.1)))
    roll = add(come(t, (0, 0), (out, 0, "out"), (out + 10, 7), (out + 25, -6), (out + 40, 3), (out + 56, 0), (END, 0)), t.live(sway(2, 1, 0.25)))
    lay = come(t, (0, 100), (out, 128, "out"), (out + 12, 66), (out + 27, 116), (out + 42, 92), (out + 58, 100), (END, 100))

    def place(f, i):
        a = turn(f) + 360 / n * i
        x, y, q = 193 * size(f) * cos(a), lay(f) * size(f) * sin(a), roll(f)
        return hub[0] + x * cos(q) - y * sin(q), hub[1] + x * sin(q) + y * cos(q), sin(a)
    S, mats = 24, (enamel("#2f8cff"), enamel("#2fc98a"))
    beats = [out, *range(out + 2, 100, 3), *range(100, END, 5)] if t.enters else 5
    small = Glide([out, *[f for f in step if f > out]], yaw, 0) if t.enters else step

    def ring_of(front):
        for i in range(n):
            show = B(lambda f, i=i: 100 if (place(f, i)[2] > 0) == front and f >= (out if t.enters else 0) else 0, 1)
            l = t.layer("ring front" if front else "ring back", root, pivot=(0, 0), ip=out if t.enters else 0, d=B(lambda f, i=i: place(f, i)[:2], beats), o=show,
                        s=B(lambda f, i=i: (100 * (0.98 + 0.13 * place(f, i)[2]) * min(1, 0.3 + 0.7 * size(f)),) * 2, beats), r=(8, -7)[i % 2])
            brick(l, lambda f, i=i: View(yaw(f) + (-22, -36)[i % 2], PITCH_M + 6, c=(0, 0)), (-S, -S, -S, S, S, S), mats[i % 2], small, 1, w=14, gloss_=0.25)
    if t.enters:
        burst(t, root, c, 6, out, stars(17), power=205, up=0.75, spread_=170, dur=44, fall=0.55, seed=6, stagger=0.2)
    ring_of(False)
    l = t.layer("magnet", root)
    m.body(l, GOLD, () if t.enters else ((92, 156),), above=True)
    wire = ("#7a0f1c", "#a81526", "#e0222f", "#ff7f7a", "#ffe3dc")
    for s in (-1, 1):
        for y in (-m.leg + 68, -m.leg + 38):
            m.turn_of(l.group(d=B(lambda f, s=s, y=y: m.at(f, s * m.r, y, 0), m.step)), wire, thick=19, over=2)
        m.cap(l, s, red, 7)
    m.plate(l, GOLD, "1000", "#a81c37", 47, 88)

    # ---- the ruby: a cut stone that turns by one facet in a loop
    ruby = Mat(["#7a0633"] * 3, ["#ff8f92", "#f0123f", "#8e0036"], "#ffd9cf", "#5c0028", None, ["#6d0030", "#a80034", "#dd1040", "#f7304c", "#ff6a68", "#ffc2b4"])
    whirl = add(come(t, (0, -560), (lit_, -560, "go"), (146, 0), (END, 0)), lambda f: 60 * (f - (END if t.enters else 0)) / END + 12)
    beat = come(t, (0, 0.0), (lit_, 0.0, "out"), (lit_ + 15, 0.9), (out - 6, 0.98), (out - 1, 1.26, "out"), (out + 7, 0.88), (out + 18, 1.07), (out + 30, 1), (END, 1))
    float_ = t.live(sway(4))
    belt, table = [[(r * cos(60 * i), y, r * sin(60 * i)) for i in range(6)] for r, y in ((47, -8), (28, -39))]
    faces = [table, *[q for i in range(6) for q in ([belt[i], belt[(i + 1) % 6], table[(i + 1) % 6], table[i]], [belt[i], belt[(i + 1) % 6], (0, 60, 0)])]]
    stone = t.layer("ruby", root, ip=lit_ if t.enters else 0)
    glow(stone.group(pivot=c, d=B(lambda f: (0, float_(f)), 9), s=B(lambda f: (100 * beat(f),) * 2, 3)), c, 100, "#ff4d63", 0.75)
    solid3(stone, outward(faces), lambda f: View(whirl(f), 22, c=(c[0], c[1] + float_(f)), k=beat(f)), ruby, w=15, edge=3, edge_o=80, gain=1.25, level=0.42,
           step=[lit_, *range(lit_ + 3, out + 24, 4), *range(out + 28, END, 11)] if t.enters else 9)
    ring_of(True)

    if t.enters:
        # Sparks run together where the stone will be.
        for i, (x, y) in enumerate(((-78, -84), (74, -92), (-22, 118), (6, -122), (34, 124))):
            mote(t, [(c[0] + x, c[1] + y), (c[0] + 0.55 * x - 0.2 * y, c[1] + 0.55 * y + 0.2 * x), c], lit_ - 12 + 3 * i, lit_ + 8 + 3 * i, 7, ("#ffe27a", "#ffffff")[i % 2], parent=root)
        spark(t, 282, 120, 122, 36, parent=root, dur=40)
    else:
        spark(t, 282, 118, 30, 36, parent=root, dur=40)
        spark(t, 158, 384, 88, 36, parent=root, dur=40)
        spark(t, 372, 176, 136, 32, parent=root, dur=38)


def coin(g, x, y, r, a=0.0, k=0.5, thick=7):
    """A gold piece lying in a heap: `a` its slope, `k` how round it is seen. The edge shows under it."""
    s = thick * math.sqrt(1 - k * k)
    top = ell(x, y, r, r * k, a)
    low = top.move(-s * sin(a), s * cos(a))
    g.stroke([low, top], GOLD.dark, 9)
    g.fill(low, lin((x - r, y), (x + r, y), *GOLD.side))
    g.paint(top, lin((x - r * 0.8, y - r * k), (x + r * 0.8, y + r * k), *GOLD.fill[:6]), (GOLD.hi, 70, 2))
    g.stroke(ell(x, y, r * 0.62, r * k * 0.6, a), GOLD.line[1], 2.6)


def coronet(g, turn, x, y, r, h, mat, step, stones=("#ff3550", "#2fa8ff", "#ff3550")):
    """A crown lying about: a ring of eight points, seen a little from above, that turns by turn(f)."""
    k = 0.3

    def at(f, az, up, out=1.0):
        a = az + turn(f)
        return x + r * out * sin(a), y - up + r * out * k * cos(a)

    def half(way):
        def now(f):
            tips = [(*at(f, 90 * way[0] + way[1] * 22.5 * i, (h if i % 2 else h * 0.42), 1.2 if i % 2 else 1.08), 0) for i in range(9)]
            foot = [at(f, 90 * way[0] + way[1] * 45 * i, 0) for i in range(4, -1, -1)]
            return spline(*tips, (*foot[0], 0), *foot[1:-1], (*foot[-1], 0))
        return Morph(now, step)
    box_ = (x - r, y - h), (x + r, y + r * k)
    far, near = half((1, 1)), half((-1, 1))
    g.stroke([far, near], mat.dark, 13)
    g.fill(far, lin(*box_, *mat.line[:3]))
    g.paint(near, lin(*box_, *mat.fill), (mat.hi, 70, 2.6))
    for a, c in zip((-45, 0, 45), stones):
        s = g.group(pivot=(0, 0), d=B(lambda f, a=a: at(f, a, h * 0.17, 1.04), step))
        s.paint(ell(0, 0, 5.4 if a else 6.4, 6.4), (mat.dark, 100, 4), c)
        s.fill(ell(-1.5, -2, 1.8), "#ffffff", o=85)


@trophy("down_10t", fit=(0.96, (256, 470)), acts=True)
def dragon(t):
    """The hoard swells out of the ground and a dragon bursts up through it; gold dust tickles its nose, it sneezes fire with
    its wings flung open, lies down on everything that was ever downloaded and falls asleep."""
    green, belly, web = enamel("#17bd93"), enamel("#ffd36b"), enamel("#f0803c")
    out, boom, lies = 19, 48, 106           # it bursts out; it sneezes; its head is down again
    now = (lambda moving, calm_: moving if t.enters else calm_)
    calm2 = 9                               # how often what breathes and turns is written in the calm act

    # ---- the calm: it breathes twice, all of it turns a little, and once an eye opens
    yaw, look_ = now((lambda f: sway(6.5)(f) * smooth((f - 118) / 58)), sway(6.5)), t.live(sway(9))
    asleep = now((lambda f: smooth((f - lies) / 30)), (lambda f: 1.0))
    breath = (lambda f: math.sin(TAU * 2 * f / END) * asleep(f))

    def aside(z, more=None):
        """How far something `z` nearer to the eye than the middle goes aside as all of it turns."""
        return B(lambda f: (z * sin(yaw(f)) + (more(f)[0] if more else 0), more(f)[1] if more else 0), now(3 if more else END, calm2))

    # ---- how it comes
    rise = come(t, (0, 0.0), (out - 2, 0.0, "out"), (out + 12, 1.09), (out + 19, 0.97), (out + 26, 1), (END, 1))
    hx = come(t, (0, 296), (out, 296), (32, 316), (39, 312), (boom - 3, 330, "in"), (boom + 3, 296), (boom + 10, 306), (boom + 24, 300), (84, 290), (100, 246), (lies, 236), (lies + 8, 238), (END, 238))
    hy = come(t, (0, 396), (out, 396, "out"), (32, 236), (39, 246), (boom - 3, 220, "in"), (boom + 3, 280), (boom + 10, 262), (boom + 24, 255), (82, 266), (lies - 6, 330, "in"), (lies, 342, "out"), (lies + 8, 335), (lies + 17, 338), (END, 338))
    hr = come(t, (0, 24), (out, 24), (32, 5), (39, 10), (boom - 3, 31, "in"), (boom + 3, -14), (boom + 10, -3), (boom + 20, 3), (80, 0), (92, -7), (lies - 2, -3), (lies + 6, 1), (lies + 16, 0), (END, 0))
    jaw = come(t, (0, 0), (out, 0), (30, 12), (38, 5), (boom - 2, 27, "in"), (boom, 5, "out"), (boom + 4, 40), (boom + 20, 32), (boom + 28, 7), (boom + 36, 0), (END, 0))
    fan = add(come(t, (0, 0.0), (out, 0.0), (30, 0.55), (37, 0.34), (boom - 3, 0.42, "in"), (boom, 0.32, "out"), (boom + 6, 1.10), (boom + 14, 0.93), (boom + 22, 1.0), (84, 0.82), (lies, 0.10), (lies + 10, -0.04), (lies + 20, 0), (END, 0)),
              (lambda f: 0.03 * breath(f)))
    peep = come(t, (0, 1.1), (36, 1.1), (40, 0), (boom + 9, 0, "out"), (boom + 14, 1.16), (86, 1.0), (100, 0.5), (lies + 4, 0), (END, 0)) if t.enters else keyed((0, 0), (92, 0), (103, 0.5), (124, 0.46), (136, 0), (END, 0))
    tight = now((lambda f: 39 <= f < boom + 9), (lambda f: False))
    jolt = now((lambda f: settle(f, boom + 4, 1, 20, 0.07)), (lambda f: 0.0))
    thud = now((lambda f: settle(f, lies, 1, 14, 0.13)), (lambda f: 0.0))
    shove = (lambda f: 13 * during(f, 38, boom + 1, 9) * (f < boom + 1) + 15 * jolt(f))
    small = (lambda f: 0.42 + 0.58 * rise(f))
    ip = out - 2 if t.enters else 0

    swell_ = come(t, (0, 0.0, "out"), (12, 1.08), (17, 0.97), (out + 4, 1.05), (out + 12, 0.985), (out + 20, 1), (END, 1))
    flat_ = B(lambda f: (100 * min(1.03, 0.25 + 0.8 * swell_(f)) if swell_(f) < 0.97 else 100.0, 100 * swell_(f) - 2.5 * thud(f)), 2) if t.enters else (100, 100)
    g = ground(t, y=482, r=214)
    if t.enters:
        g.tr["s"] = B(lambda f: (100 * min(1, swell_(f)), 14 * min(1, swell_(f))), 4)
    light = halo(t, (256, 320), 200, "#ffc93a", 0.45, lambda f: 1 + 0.05 * breath(f) + (0.18 * during(f, boom, 80, 10) if t.enters else 0))
    if t.enters:
        light.tr["o"] = B(lambda f: 100 * smooth((f - 4) / 24), 4)
    back = t.null("back", pivot=(300, 430), d=B(lambda f: (shove(f), 46 * (1 - rise(f))), 2) if t.enters else (0, 0), r=B(lambda f: 0.22 * shove(f), 2) if t.enters else 0,
                  s=B(lambda f: (small(f) * (100 + 1.0 * breath(f) + 5 * jolt(f)), small(f) * (100 + 2.6 * breath(f) - 7 * jolt(f) - 2 * thud(f))), now(2, swing(2))))

    # ---- wings: a shoulder, a wrist and three fingers with the skin hung between them
    def wing(name, S, A, arms, tips, late_, mat, bone, z):
        """arms, tips: (folded, open) as (degrees, length) of the upper arm and of the three fingers."""
        def rig(f):
            o = fan(max(0, f - late_))

            def ray(p, a, l):
                q = lerp(a[0], a[1], o)
                return p[0] + lerp(*l, o) * cos(q), p[1] + lerp(*l, o) * sin(q)
            W = ray(S, *zip(*arms))
            return W, [ray(W, *zip(*p)) for p in tips]

        def skin(f):
            W, F = rig(f)
            ends, dip = [*F, A], lerp(0.10, 0.20, clamp(fan(max(0, f - late_))))
            pts = [(*S, 0), (*W, 0), (*F[0], 0)]
            for a, b in zip(ends, ends[1:]):
                m = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
                pts += [(lerp(m[0], W[0], dip), lerp(m[1], W[1], dip)), (*b, 0)]
            return spline(*pts)
        l = t.layer(name, back, ip=ip, d=aside(z))
        stp = now([*range(ip, out + 14, 3), *range(out + 16, 90, 4), *range(92, 130, 5), 140, 152, 165, 173, END], calm2)
        m = Morph(skin, stp)
        l.stroke(m, mat.dark, 16)
        l.fill(m, lin(B(lambda f: rig(f)[0], stp), B(lambda f: rig(f)[1][1], stp), *mat.fill) if t.enters else lin(rig(0)[0], rig(0)[1][1], *mat.fill))
        bones = [Morph(lambda f: poly(S, rig(f)[0], rig(f)[1][0], closed=False), stp)]
        bones += [Morph(lambda f, i=i: poly(rig(f)[0], rig(f)[1][i], closed=False), stp) for i in (1, 2)]
        thumb = Morph(lambda f: poly(rig(f)[0], (rig(f)[0][0] - 13, rig(f)[0][1] - 17), closed=False), stp)
        l.stroke(thumb, belly.dark, 15)
        l.stroke(thumb, belly.fill[0], 6)
        l.stroke(bones, green.dark, 20)
        l.stroke(bones, bone, 9)
        return l
    dim = Mat([green.dark] * 3, [tone(c, -0.08) for c in web.fill], web.hi, web.lo)
    dim.dark = tone(web.dark, -0.04)
    wing("far wing", (290, 290), (330, 300), ((-100, 14), (-110, 96)), (((-126, 10), (-122, 132)), ((-150, 10), (-154, 138)), ((-176, 10), (-186, 112))), 1, dim, tone(green.fill[1], -0.02), -60)

    # ---- the body
    b = t.layer("body", back, ip=ip)

    def spike(g, x, y, a, k=1.0):
        p = Path([(-19, 12) * 3, (5, -34, -9, -16, 8, -14), (20, 12) * 3]).scale(k, None, (0, 0)).rot(a, (0, 0)).move(x, y)
        g.stroke(p, web.dark, 14)
        g.fill(p, lin((x - 12, y - 24), (x + 14, y + 10), *web.fill))
    for x, y, a in ((250, 260, -34), (288, 241, -12), (330, 238, 8), (412, 280, 48), (437, 328, 68)):
        spike(b, x, y, a)
    hump = spline((184, 430, 0), (194, 340), (236, 268), (310, 238), (390, 264), (438, 338), (436, 430, 0))
    part(b, hump, green, w=8, edge=9)
    dots = b.group(d=aside(50))
    for x, y, r in ((264, 292, 12), (288, 276, 8), (412, 366, 9)):
        dots.fill(ell(x, y, r, r * 0.8), "#0c8f74", o=70)

    # ---- the neck, seen when the head goes up
    def head_at(f):
        q = small(f)
        return lerp(300, hx(f), q) + 0.6 * shove(f), hy(f) + 60 * (1 - q) - 2.0 * breath(f) + 5 * jolt(f)

    if t.enters:
        def neck(f):
            """It comes out of the gold, bulges forward and bends back to the head."""
            x, y = head_at(f)
            up = clamp((338 - y) / 110)
            c1, c2 = (246 - 26 * up, 398 - 86 * up), (x + 34 * cos(hr(f)) - 52 * up * sin(hr(f)), y + 34 * sin(hr(f)) + 52 * up * cos(hr(f)))
            return Path([(250, 420, 250, 420, *c1), (x + 4, y, *c2, x + 4, y)], False)
        gone = lies + 4                     # behind the head it is not seen
        n = t.layer("neck", ip=out + 3, op=gone)
        beats = [out + 3, *range(out + 5, 92, 3), 96, 100, 104, gone]
        m = Morph(neck, beats, out + 3, gone)
        n.stroke(m, green.dark, 108)
        n.stroke(m, lin((190, 300), (300, 400), *belly.fill), 92)

        def rung(f, u):
            p, q = neck(f).pts
            pts = (p[:2], p[4:], q[2:4], q[:2])
            w = ((1 - u) ** 3, 3 * u * (1 - u) ** 2, 3 * u * u * (1 - u), u ** 3)
            v = (-3 * (1 - u) ** 2, 3 * (1 - u) * (1 - 3 * u), 3 * u * (2 - 3 * u), 3 * u * u)
            (x, y), (dx, dy) = (tuple(sum(a * p_[d] for a, p_ in zip(k, pts)) for d in (0, 1)) for k in (w, v))
            return (x, y), math.degrees(math.atan2(dx, -dy))
        for i in range(5):
            g = n.group(d=B(lambda f, i=i: rung(f, 0.16 + 0.17 * i)[0], 3, out + 3, gone), r=B(lambda f, i=i: rung(f, 0.16 + 0.17 * i)[1], 3, out + 3, gone))
            g.stroke(spline((-42, -5), (-22, 3), (6, 2), closed=False), belly.dark, 5, o=75)
        n.stroke(m.move(19, 2), green.dark, 74)
        n.stroke(m.move(21, 2), lin((250, 240), (370, 330), *green.fill), 62)
    wing("near wing", (322, 296), (374, 338), ((-74, 62), (-74, 90)), (((11, 134), (-56, 134)), ((29, 126), (-24, 124)), ((49, 104), (12, 108))), 0, web, green.fill[0], 42)

    # ---- the tail: it comes up behind the gold, the sneeze straightens it like a poker, then it lies down round the front
    curl = ((426, 352, -20), (480, 384, 10), (474, 436, 60), (408, 458, 95), (338, 456, 105), (296, 436, 100))
    stiff = ((424, 358), (452, 388), (468, 352), (460, 300), (466, 252), (458, 208))
    raised = ((424, 358), (458, 390), (482, 350), (470, 304), (436, 296), (420, 262))
    proud = come(t, (0, 1), (boom - 1, 1, "out"), (boom + 6, 0), (END, 0))
    snap = come(t, (0, 0.7), (out, 0.7), (34, 1.06), (boom - 2, 0.9), (boom, 0.88, "out"), (boom + 8, 1.12), (boom + 17, 0.95), (boom + 27, 1), (82, 0.97), (lies, 0.08), (lies + 9, -0.05), (lies + 20, 0), (END, 0))

    def tail(f):
        q, y = snap(f), sin(yaw(f))
        w = 6 * math.sin(TAU * 2 * f / END + 0.6) * asleep(f) + (6 * during(f, boom + 18, 104) * math.sin(f * 0.22) if t.enters else 0)
        up = [tuple(lerp(a, b_, proud(f)) for a, b_ in zip(*p)) for p in zip(stiff, raised)]
        pts = [(lerp(a[0] + a[2] * y, b_[0], q), lerp(a[1], b_[1], q)) for a, b_ in zip(curl, up)]
        (x4, y4), (x5, y5) = pts[4:]
        k = clamp(q)
        return spline(*pts[:4], (x4 + w * 0.4 * k, y4 + w * 0.4 * (1 - k)), (x5 + w * k, y5 + w * (1 - k)), closed=False)

    def tail_of(parent, ip=0, op=END):
        tl = t.layer("tail", parent, ip=ip, op=op)
        m = Morph(tail, now([ip, *[f for f in (*range(out, boom, 5), *range(boom, 82, 4), *range(82, lies + 24, 4), lies + 32) if ip < f < op], op], calm2), ip, op)
        tl.stroke(m, green.dark, 42)
        tl.stroke(m, lin((300, 350), (470, 450), *green.fill), 26)
        tl.stroke(m.move(-4, -5), green.hi, 4.5, o=70)

        def tip_turn(f):
            p = tail(f).pts
            return math.degrees(math.atan2(p[5][1] - p[4][1], p[5][0] - p[4][0])) + 180
        tg = tl.group(d=B(lambda f: tail(f).pts[-1][:2], now(3, calm2), ip, op), r=B(tip_turn, now(3, calm2), ip, op))
        spade = Path([(12, 13) * 3, (-34, 0, -10, 24, -10, -24), (12, -13) * 3])
        tg.stroke(spade, web.dark, 14)
        tg.fill(spade, lin((-20, -14), (10, 14), *web.fill))
    if t.enters:
        tail_of(back, ip, boom)

    # ---- the head. It turns: what lies nearer to the eye goes farther aside, and the snout gets shorter and longer
    J, G = (236, 330), (228, 350)
    beats = now(2, calm2)
    hd = t.null("head", pivot=J, d=B(lambda f: (head_at(f)[0] - J[0] + 56 * sin(yaw(f)), head_at(f)[1] - J[1]), beats),
                r=B(lambda f: hr(f) + 1.5 * breath(f) - 4 * jolt(f) + (1.2 * during(f, 39, boom, 5) * math.sin(f * 1.4) if t.enters else 0), beats),
                s=B(lambda f: (92 * small(f) + 2.5 * thud(f) + 3 * jolt(f), 92 * small(f) - 4 * thud(f) - 3 * jolt(f)), now(3, END)))
    slide = (lambda z: 0 if t.enters else B(lambda f: (z * sin(look_(f)), 0), swing()))
    on = (lambda g, z, **kw: g.group(d=(0, 0) if t.enters else slide(z), **kw))

    def snout(path, z=0.0):
        """A part of the head from the eye to the nose, as it turns."""
        if t.enters:
            return path
        return Morph(lambda f: path.map(lambda x, y: (x + (z + 74 * clamp((176 - x) / 120)) * sin(look_(f)), y)), swing())
    lag = (lambda f: clamp(1.7 * (hr(max(0, f - 3)) - hr(f)) + 0.35 * (hy(f) - hy(max(0, f - 3))), -26, 26) if t.enters else 0.0)

    def head_of(ip, op):
        fins = t.layer("fins", hd, ip=ip, op=op)
        for k, (x, y, a) in enumerate(((246, 300, 66), (250, 332, 92), (238, 362, 118))):
            p = leaf(x, y, a, 58 - 6 * k, 32)
            g = fins.group(pivot=(x, y), d=slide(-24) or (0, 0), r=B(lambda f, k=k: (0.8 + 0.25 * k) * lag(f) + 3.2 * math.sin(TAU * 2 * f / END - 0.7 - 0.4 * k) * asleep(f), now(3, calm2)))
            g.stroke(p, web.dark, 14)
            g.fill(p, lin((x, y - 14), (x + 40, y + 14), *web.fill))
            g.stroke(spline(*[(x + q * sin(a), y - q * cos(a)) for q in (12, 40 - 5 * k)], closed=False), web.dark, 4, o=60)
        ho = t.layer("horns", hd, ip=ip, op=op)
        for x0, y0, a, z in ((226, 262, 34, -30), (194, 250, 18, 26)):
            horn = Path([(x0 - 15, y0) * 3, (x0 + 10, y0 - 78, x0 - 14, y0 - 46, x0 + 8, y0 - 44), (x0 + 17, y0 + 4) * 3]).rot(a, (x0, y0))
            g = on(ho, z)
            part(g, horn, belly, w=5, edge=4, skirt=14)
            for q in (18, 34):
                g.stroke(Path([(x0 - 9 + q * 0.12, y0 - q) * 3, (x0 + 13 - q * 0.05, y0 - q + 4) * 3], False).rot(a, (x0, y0)), belly.lo, 3.4, o=55)
        l = t.layer("head", hd, ip=ip, op=op)

        def hung(f, x, y):
            """A point of the lower jaw, which hangs from its hinge."""
            x, y, a = x - G[0], y - G[1], -jaw(f)
            return G[0] + x * cos(a) - y * sin(a), G[1] + x * sin(a) + y * cos(a)
        if t.enters:
            throat = Morph(lambda f: poly((238, 336), (78, 348), hung(f, 86, 366), hung(f, 160, 384), hung(f, 236, 366)), [*range(0, boom, 3), *range(boom, 90, 3), END])
            l.stroke(throat, green.dark, 12)
            l.fill(throat, lin((90, 360), (220, 360), "#c22546", "#8a1236", "#4e0a26"))
        low = l.group(pivot=G, r=B(lambda f: -jaw(f) - 0.8 * breath(f), now(2, swing(2))))
        if t.enters:
            tongue = spline((104, 354), (136, 340), (186, 346), (212, 356), (160, 372), (116, 368))
            low.stroke(tongue, "#8a1236", 8)
            low.fill(tongue, lin((110, 344), (190, 372), "#ff9fb0", "#ff6f8a"))
        part(low, snout(spline((80, 360), (118, 394), (186, 402), (238, 380), (246, 350), (200, 366), (120, 366))), belly, w=6, edge=5)
        skull = spline((54, 338), (66, 306), (106, 298), (136, 284), (160, 256), (204, 246), (246, 270), (260, 318), (240, 358), (188, 370), (120, 368), (72, 364))
        part(l, snout(skull), green, w=8, edge=8)
        l.stroke(snout(spline((66, 354), (120, 362), (180, 360), (216, 340), closed=False)), green.dark, 7)
        teeth = on(l, 48)
        for x, y in ((104, 372), (134, 375)):
            teeth.fill(poly((x - 8, y - 10), (x + 8, y - 10), (x, y + 9), r=1.5), "#ffffff")
            teeth.stroke(poly((x - 8, y - 10), (x, y + 9), (x + 8, y - 10), closed=False), green.dark, 3)
        flare = (lambda f: 0.12 * breath(f) + 0.75 * during(f, 32, boom + 2, 8) + 0.35 * during(f, 34, boom, 8) * math.sin(f * 0.62)) if t.enters else (lambda f: 0.12 * breath(f))
        nostril = on(l, 78)
        nose = nostril.group(pivot=(80, 318), s=B(lambda f: (100 * (1 + 0.7 * flare(f)), 100 * (1 + flare(f))), now(2, swing(2))))
        nose.fill(ell(80, 318, 8.5, 6.5, -24), green.dark)
        nostril.stroke(arc(80, 314, 15, 12, 195, 330, 3), green.hi, 4, o=70)
        cheek = on(l, 66)
        cheek.fill(ell(204, 340, 15, 9), "#ffa07e")
        for x, y, r in ((226, 278, 7), (240, 302, 6), (216, 300, 5)):
            cheek.fill(ell(x, y, r, r * 0.8), "#0c8f74", o=70)

        # ---- the eye: shut in sleep, wide open, screwed up before the sneeze
        face = on(l, 72)
        face.group(o=B(lambda f: 100 if peep(f) < 0.12 and not tight(f) else 0, 1)).stroke(arc(168, 298, 23, 14, 8, 172, 4), green.dark, 8)
        if t.enters:
            face.group(o=B(lambda f: 100 if tight(f) else 0, 1)).stroke(poly((188, 288), (150, 303), (188, 319), closed=False), green.dark, 9)
        op = face.group(pivot=(168, 306), s=B(lambda f: (100, 100 * max(peep(f), 0.05)), 2), o=B(lambda f: 100 if peep(f) >= 0.12 and not tight(f) else 0, 1))
        op.fill(ell(168, 303, 28, 27), green.dark)
        op.fill(ell(168, 303, 22, 21), rad((162, 296), 32, (0, "#fffbd0"), (0.5, "#ffd02e"), (1, "#f0860c")))
        glance = come(t, (0, -2), (40, -8), (62, -4), (78, -8), (90, 0), (END, 0)) if t.enters else keyed((0, -7), (106, -7), (112, 5), (122, 5), (END, 5))
        iris = op.group(d=B(lambda f: (glance(f), 0), 2))
        iris.fill(ell(168, 304, 7.5, 15.5), "#14101c")
        iris.fill(ell(163, 296, 5.5), "#ffffff")
        iris.fill(ell(173, 312, 2.8), "#ffffff", o=85)
        brow = face.group(pivot=(166, 280), d=B(lambda f: (0, -9 * clamp(peep(f)) - (5 * during(f, 36, boom + 12, 4) if t.enters else 0)), 3))
        brow.stroke(spline((134, 284), (164, 268), (196, 274), closed=False), green.dark, 9)

    clear = out + 9 if t.enters else 0      # up to here it comes up behind the gold, then it is before it
    if t.enters:
        head_of(ip, clear)

    # ---- the hoard, and what the dragon does to it
    def hops(f, i):
        if not t.enters:
            return 0.0

        def one(t0, h, d):
            k = (f - t0) / d
            return -h * 4 * k * (1 - k) if 0 < k < 1 else 0.0
        return one(11 + i, 7, 8) + one(out + 2 + 2 * i, 26 - 3 * i, 16) + one(boom + 3 + 2 * i, 20 - 3 * i, 14) + one(lies + i, 10, 11)
    if t.enters:
        toss(t, None, ((250, 372, -96, 150, 1.0, 300), (300, 366, 24, 176, 1.0, -260), (352, 366, 104, 138, 1.0, 340), (206, 384, -150, 92, 0.95, -300), (400, 382, 72, 96, 0.9, 260)), out + 1, lambda g, i: coins(17)(g, i), floor=440)
    pile = t.null("pile", pivot=(256, 480), s=flat_)
    h = t.layer("hoard", pile)
    heap = spline((30, 484), (18, 466), (38, 442), (92, 414), (160, 394), (236, 382), (306, 366), (372, 360), (426, 384), (472, 426), (496, 464), (484, 484), (256, 489))
    h.stroke(heap, GOLD.dark, 16)
    h.fill(heap, lin((60, 370), (440, 480), *GOLD.fill))
    h.fill(heap, lin((256, 372), (256, 490), (0, "#fff3b0", 0.35), (0.35, "#b5560a", 0), (1, "#a84a06", 0.4)))
    depth = (46, 92, 66, 104)
    heaps = [h.group(d=B(lambda f, i=i: (-0.3 * (i - 1.5) * hops(f, i) + depth[i] * sin(yaw(f)), hops(f, i)), now(3, calm2))) for i in range(4)]
    # (x, y, slope, roundness, which heap), the farther ones first
    for x, y, a, k, i in ((132, 408, -18, 0.5, 0), (196, 394, -8, 0.42, 0), (454, 420, 38, 0.5, 0), (92, 424, -30, 0.62, 2), (156, 420, 14, 0.55, 2), (212, 412, -10, 0.5, 2), (328, 398, 8, 0.5, 0), (384, 400, 18, 0.5, 0), (306, 380, 6, 0.5, 0), (264, 394, -8, 0.5, 2),
                          (38, 456, -34, 0.6, 1), (112, 448, 12, 0.5, 1), (302, 440, -14, 0.55, 3), (360, 432, 10, 0.5, 2), (470, 456, 34, 0.62, 1), (206, 444, -16, 0.6, 3), (424, 434, -12, 0.5, 2),
                          (100, 478, -4, 0.4, 1), (186, 480, 5, 0.42, 3), (318, 480, -4, 0.4, 1), (400, 480, 4, 0.42, 3), (54, 478, 6, 0.42, 3), (142, 480, -6, 0.44, 3), (274, 481, 6, 0.42, 3), (358, 480, -5, 0.42, 1), (230, 480, 6, 0.44, 1), (448, 479, -6, 0.42, 1)):
        coin(heaps[i], x, y, 22, a, k)

    def jewel_(x, y, z, S, colour, turn, lean, i, late_=1.0):
        g = h.group(pivot=(0, 0), d=B(lambda f: (x + z * sin(yaw(f)), y + 1.3 * hops(f, i)), now(2, calm2)), r=B(lambda f: lean + (i - 1.4) * 0.9 * hops(f, i), 2) if t.enters else lean)
        brick(g, lambda f: View(turn + 2.2 * yaw(f), 27, c=(0, 0)), (-S, -S, -S, S, S, S), enamel(colour), now(END, swing()), 1, w=14, gloss_=0.2)
    jewel_(366, 378, 30, 18, "#2f8cff", -34, 8, 0)
    jewel_(420, 404, 40, 17, "#ff4d63", -26, -14, 1)
    jewel_(76, 446, 84, 16, "#ff8ad0", -38, -10, 3)
    cr = h.group(pivot=(176, 456), d=B(lambda f: (88 * sin(yaw(f)), 1.2 * hops(f, 2)), now(2, calm2)), r=B(lambda f: -11 - 0.9 * hops(f, 1), 2) if t.enters else -11)
    coronet(cr, lambda f: 2.4 * yaw(f) + 8, 176, 458, 32, 42, SILVER, now(END, calm2))
    jewel_(246, 452, 98, 18, "#9a6bff", -30, 14, 2)

    if t.enters:
        tail_of(None, boom)
    else:
        tail_of(None)

    # ---- the front paw holds on to the gold
    slam = come(t, (0, 0.0), (out + 4, 0.0), (out + 12, 1.0, "in"), (out + 16, 1.0), (END, 1))
    lift = come(t, (0, -40), (out + 4, -40), (out + 11, -34, "in"), (out + 15, 5, "out"), (out + 21, 0), (END, 0))
    paw = t.layer("paw", ip=out + 4 if t.enters else 0, pivot=(292, 380), s=B(lambda f: (60 + 40 * slam(f),) * 2, 2) if t.enters else (100, 100),
                  d=aside(72, lambda f: (0.5 * shove(f) + 0.4 * lift(f), lift(f) + 0.7 * hops(f, 0) * (f > out + 24) + 0.8 * breath(f))))
    part(paw, spline((258, 400), (252, 362), (284, 334), (326, 346), (338, 380), (328, 406)), green, w=6, edge=6)
    for x in (254, 284, 314):
        part(paw, spline((x - 17, 400), (x - 11, 374), (x + 11, 374), (x + 19, 400), (x + 2, 411)), green, w=5, edge=4, skirt=13)
        claw = Path([(x - 7, 402) * 3, (x - 3, 424, x - 9, 415, x + 4, 417), (x + 10, 402) * 3])
        paw.stroke(claw, belly.dark, 10)
        paw.fill(claw, belly.fill[0])

    head_of(clear, END)

    if t.enters:
        # ---- the sneeze itself
        def mouth(f):
            x, y = head_at(f)
            a = hr(f) - 0.3 * jaw(f)
            return x - 128 * cos(a) - 34 * sin(a), y - 128 * sin(a) + 34 * cos(a)
        end = boom + 30
        size = keyed((0, 0), (boom, 0.12, "out"), (boom + 6, 1.10), (boom + 11, 0.95), (boom + 16, 1.04), (boom + 21, 0.9, "in"), (end, 0.0), (END, 0))
        tongues = ((156, 122), (181, 138), (207, 150), (236, 138))

        def blaze(k, ph):
            def at(f):
                x0, y0 = mouth(f)
                up = 46 * smooth((f - boom - 15) / 15)
                x0, y0, g = x0 - 0.5 * up, y0 - up, size(f) * k

                def ray(a, r):
                    a = math.radians(a + 5 * math.sin(f * 0.55 + a + ph))
                    r *= g * (1 + 0.10 * math.sin(f * 0.8 + 2.1 * a + ph))
                    return x0 + r * math.cos(a), y0 + r * math.sin(a)
                pts = [(x0 + 10 * g, y0 + 14 * g), ray(126, 60)]
                for i, (a, r) in enumerate(tongues):
                    pts.append((*ray(a, r), 0))
                    pts.append(ray((a + tongues[i + 1][0]) / 2, 98) if i < 3 else ray(262, 70))
                return spline(*pts, (x0 + 14 * g, y0 - 14 * g))
            return Morph(at, 3, boom, end)

        def ember(g, i):
            """A lick of flame that has come off."""
            k = (1.0, 0.72, 0.85)[i % 3]
            p = Path([(2, -21, 2, -21, 2, -21), (10, 3, 12, -7, 9, 12), (0, 13, 6, 14, -7, 14), (-10, 3, -10, 11, -10, -6)]).scale(k, None, (0, 0))
            g.stroke(p, "#c93814", 8)
            g.fill(p, lin((0, -16), (0, 12), "#ff8a1e", "#ffe04a"))
        burst(t, None, (118, 262), 5, boom + 17, ember, power=104, up=0.5, spread_=140, dur=38, fall=-0.35, seed=3, stagger=1.2, lead=212, turn=60)
        fire = t.layer("fire", ip=boom, op=end)
        shine_ = fire.group(d=B(lambda f: (mouth(f)[0] - 58 * size(f), mouth(f)[1] - 18 * size(f)), 3, boom, end), s=B(lambda f: (100 * min(1, size(f)),) * 2, 3, boom, end))
        glow(shine_, (0, 0), 122, "#ff8a1e", 0.8)
        outer = blaze(1.0, 0)
        fire.stroke(outer, "#c93814", 16)
        fire.fill(outer, lin((30, 160), (130, 340), "#ff4a26", "#ff7b1a"))
        fire.fill(blaze(0.72, 0.9), "#ffa51e")
        fire.fill(blaze(0.44, 1.8), "#ffe667")
        spark(t, 414, 392, 134, 38, dur=30)
        return

    # ---- it breathes out: a little steam from the nostril
    for t0 in (28, 118):
        x, y, t1 = 66, 300, t0 + 54
        l = t.layer("steam", hd, pivot=(0, 0), ip=t0, op=t1, d=K((t0, (x + 6, y + 8), "out"), (t0 + 26, (x - 12, y - 20)), (t1, (x - 16, y - 48))), r=K((t0, -10), (t1, 14)),
                    s=K((t0, (14, 14), "out"), (t0 + 20, (100, 100)), (t0 + 36, (122, 122), "in"), (t1, (34, 34))), o=K((t0, 0, "out"), (t0 + 8, 100), (t1 - 8, 100), (t1, 0)))
        cloud = [ell(0, 0, 15, 13), ell(-14, 5, 10, 9), ell(13, 6, 9, 8)]
        l.stroke(cloud, "#7fb3a8", 6)
        for p in cloud:
            x0, y0, x1, y1 = p.bbox()
            l.fill(p, lin((x0, y0), (x1, y1), "#ffffff", "#d3f1e8"))
    spark(t, 128, 402, 8, 38, dur=36)
    spark(t, 414, 392, 74, 38, dur=36)
    spark(t, 176, 428, 140, 34, dur=36)
