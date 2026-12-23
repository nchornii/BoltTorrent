"""More beasts of the secret awards: a pelican, a snail, a faithful dog, a wolf under the moon."""
from space import *  # noqa: F403
from art import trophy
from art.beasts import Pace, bend_leg, gaze, lid, once, part, sea, sway, tube, whole
from art.secrets import Ball, beats


def fishy(g, colour, k=1.0):
    """A small round fish about (0, 0), looking to the right."""
    m = enamel(colour)
    tail = spline((-14, 0), (-33, -16, 0), (-27, 0), (-33, 16, 0)).scale(k, c=(0, 0))
    trunk = spline((26, 1), (10, -16), (-10, -12), (-20, 0), (-10, 12), (10, 16)).scale(k, c=(0, 0))
    g.stroke([tail, trunk], m.dark, 9 * k)
    g.fill(tail, m.fill[2])
    g.fill(trunk, lin((0, -16 * k), (0, 16 * k), *m.fill))
    g.fill(spline((-6, -9), (4, -11), (12, -9), (3, -7)).scale(k, c=(0, 0)), "#ffffff", o=70)
    g.fill(ell(13 * k, -3 * k, 6.4 * k), "#ffffff")
    g.fill(ell(14.6 * k, -2.6 * k, 3.4 * k), "#14101c")


@trophy("big_catch", fit=(0.97, (252, 492)), acts=True)
def pelican(t):
    """A pelican glides in from far away and lands on two posts; five fish jump out of the water, one after another, and
    it catches them all. Then it stands there with its pouch full."""
    white = Mat(["#4a5a80", "#7486b0", "#4a5a80"], ["#ffffff", "#eef3fb", "#b9c8e2"], "#ffffff", "#7488b4")
    beak, wood = enamel("#ffa21f"), enamel("#9a6238")
    land = 36
    ups = [land + 8 + 8 * i for i in range(5)]             # when each fish leaps
    air = 23                                               # how long it flies
    yaw = add(come(t, (0, -16), (land, -13), (land + 22, 8), (100, 6), (126, 0), (END, 0)), t.live(sway(14)))
    aside = (lambda f, z: z * sin(yaw(f)))                 # what is nearer to us goes the other way than what is farther
    soft = beats(t, (0, 126, 6), rest=12)

    def heave(f, x):
        """The water stands up where a fish comes out, and where the posts do."""
        if not t.enters:
            return 0.0
        return sum(15 * math.exp(-((x - 392) / 26) ** 2) * during(f, a - 5, a + 11, 6) for a in ups) + 9 * math.exp(-((x - 216) / 70) ** 2) * during(f, 6, 24, 8)
    pond = t.null("pond", pivot=(236, 468), s=B(lambda f: (100 * come(t, (0, 0.0, "out"), (11, 1.05), (18, 0.985), (25, 1), (END, 1))(f),) * 2, beats(t, (0, 25, 3), rest=60)))
    sea(t, "water behind", 450, 4, 3, 0.8, enamel("#2378c9"), deep=20, x0=64, x1=418, foam=False, step=9, m=8, parent=pond)
    post = t.layer("post")
    post.clip(rrect(40, 0, 400, 474, 2))
    rise = come(t, (0, 74), (6, 74, "out"), (18, -8), (25, 3), (31, 0), (END, 0))
    pushed = come(t, (0, 0), (land - 1, 0, "out"), (land + 4, 7), (land + 14, -2), (land + 22, 0), (END, 0))
    timber = post.group(d=B(lambda f: (0, rise(f) + pushed(f)), beats(t, (6, 32, 3), (land - 1, land + 22, 3), rest=60)))
    for x, y0 in ((178, 446), (254, 448)):
        p = rrect(x - 27, y0 - 30, 54, 64, 8)
        part(timber, p, wood, w=6, edge=5, ang=10)
        part(timber, ell(x, y0 - 30, 31, 10), wood, w=5, edge=0.1, hi=0, lo=0)
        for j in range(2):
            wrap = arc(x, y0 - 6 + j * 11, 29, 8, 0, 180)
            timber.stroke(wrap, "#693211", 14)
            timber.stroke(wrap, "#ecbd67", 7)
        k = timber.group(d=B(lambda f: (aside(f, 29), 0), soft))
        part(k, ell(x + 4, y0 + 8, 8, 10), enamel("#ecbd67"), w=3, edge=2, skirt=9)
    sea(t, "water", 459, 4, 3, 0.0, enamel("#2f9be8"), deep=13, x0=56, x1=426, step=beats(t, (0, 100, 4), rest=9) if t.enters else 9, m=10, parent=pond, swell_=heave)

    # ---- how it moves
    fly = come(t, (0, 1), (land - 7, 1, "in"), (land + 3, 0), (END, 0))                      # its wings are open
    size = come(t, (0, 0.0), (5, 0.0, "lin"), (9, 0.09, "lin"), (24, 0.62), (land, 1), (END, 1))
    from_ = come(t, (0, -120), (5, -120), (20, -96), (land, 0), (END, 0)), come(t, (0, -290), (5, -290), (22, -128, "io"), (land - 7, -64, "in"), (land, 0), (END, 0))
    beat = (lambda f: math.cos(TAU * (f - 5) / 9.0) * fly(f))
    breath = t.live(sway(1, 3))
    snaps = [a + air for a in ups]
    nod = (lambda f: sum(settle(f, a, 1, 15, 0.2) * smooth((f - a) / 2) for a in snaps) * (1 - smooth((f - 150) / 20))) if t.enters else (lambda f: 0.0)
    squat = come(t, (0, -6), (land - 1, -6, "out"), (land + 5, 25), (land + 16, 2), (land + 25, 8), (land + 36, 5), (snaps[-1], 9, "out"), (snaps[-1] + 5, 17), (snaps[-1] + 17, -2), (snaps[-1] + 30, 0), (END, 0))
    squash = add(come(t, (0, -0.05), (land - 1, -0.07, "out"), (land + 5, 0.11), (land + 15, -0.04), (land + 25, 0.01), (snaps[-1], 0.02), (snaps[-1] + 5, 0.08), (snaps[-1] + 16, -0.03), (snaps[-1] + 28, 0), (END, 0)), lambda f: -0.012 * breath(f))
    lean = add(come(t, (0, 0.10), (land - 10, 0.06), (land - 1, -0.13, "out"), (land + 9, 0.02), (land + 20, -0.06), (snaps[0], -0.05), (snaps[-1], -0.02), (snaps[-1] + 6, 0.05), (snaps[-1] + 24, 0), (END, 0)), t.live(sway(0.008, 1, 0.4)))
    turn = add(come(t, (0, 4), (land - 8, 2), (land - 1, -12, "out"), (land + 6, 10), (land + 18, -15), (snaps[0], -17), (snaps[-1], -12, "out"), (snaps[-1] + 5, 9), (snaps[-1] + 16, -4), (snaps[-1] + 30, 0), (END, 0)), lambda f: 4 * nod(f), t.live(sway(1.6, 1, 0.55)))
    head_x = add(come(t, (0, 14), (land - 4, 4), (land + 7, -6), (land + 20, -12), (snaps[0], -10), (snaps[-1], -4), (snaps[-1] + 6, 6), (snaps[-1] + 24, 0), (END, 0)), t.live(sway(1.6, 1, 0.2)))
    head_y = add(come(t, (0, 18), (land - 4, 6), (land + 7, 34), (land + 20, 26), (snaps[0], 25), (snaps[-1], 20, "out"), (snaps[-1] + 6, 32), (snaps[-1] + 18, -3), (snaps[-1] + 32, 0), (END, 0)), lambda f: 4 * nod(f) + 1.8 * breath(f - 5))
    open_ = come(t, (0, 0), (ups[0] + 3, 0), (ups[0] + 15, 27), (snaps[-1] - 3, 25, "in"), (snaps[-1] + 3, 0), (END, 0))
    load = add(come(t, (0, 5), (snaps[0], 5, "out"), (snaps[0] + 4, 40), (snaps[1], 32, "out"), (snaps[1] + 4, 58), (snaps[2], 50, "out"), (snaps[2] + 4, 76), (snaps[3], 66, "out"), (snaps[3] + 4, 92), (snaps[4], 82, "out"), (snaps[4] + 5, 116),
                    (snaps[4] + 12, 80), (snaps[4] + 20, 95), (snaps[4] + 30, 90), (END, 90)), lambda f: 1.6 * breath(f - 8))
    fuss = (lambda f: 0.2 + 0.7 * during(f, snaps[0], snaps[-1] + 26, 12)) if t.enters else (lambda f: 0.2)

    root = pose(t, "bird", None, (212, 420), d=(lambda f: (from_[0](f), from_[1](f) - 9 * beat(f) * fly(f))), lean=lean, squash=squash, k=size, step=beats(t, (0, land + 30, 2), (land + 30, snaps[-1] + 30, 4), rest=12))
    here = dict(ip=5) if t.enters else {}

    wing = spline((234, 262), (240, 302), (206, 342), (142, 354), (66, 334, 0), (102, 321), (60, 303, 0), (106, 293), (72, 271, 0), (142, 264))
    flap = (lambda f: (26 + 52 * beat(f)) * fly(f) + 30 * max(0.0, math.sin((f - land - 2) * 0.33)) * during(f, land + 2, land + 26, 6)) if t.enters else (lambda f: 0.0)
    if t.enters:
        # Its other wing: seen only while they are open.
        fw = t.layer("far wing", root, pivot=(222, 278), ip=5, op=land + 4, r=B(lambda f: flap(f) + 13 * fly(f), 2), d=B(lambda f: (12 * fly(f), squat(f) - 6 * fly(f)), 2), s=B(lambda f: (100 + 12 * fly(f), 100 - 6 * fly(f)), 3))
        fw.stroke(wing, white.dark, 15)
        fw.fill(wing, lin((80, 260), (230, 350), "#d3def2", "#a9bbdb", "#8a9ec6"))
    lg = t.layer("legs", root, **here)
    for x, z in ((172, -16), (246, 16)):
        out = (lambda f: (24 * fly(f), -10 * fly(f)))
        leg = Morph(lambda f, x=x, z=z: (lambda hip, foot: spline(hip, bend_leg(hip, foot, 27, 27, -1), foot, closed=False, k=0.2))((x - 2 + aside(f, z), 366 + squat(f)), (x + 2 + out(f)[0], 414 + out(f)[1])), beats(t, (0, land + 40, 3), (land + 40, snaps[-1] + 30, 6), rest=15))
        lg.stroke(leg, beak.dark, 25)
        lg.stroke(leg, beak.fill[1], 11)
        foot = lg.group(pivot=(x, 414), d=B(out, beats(t, (0, land + 6, 3), rest=60)), r=B(lambda f: 34 * fly(f), beats(t, (0, land + 6, 3), rest=60)))
        part(foot, spline((x - 26, 419, 0), (x + 2, 403), (x + 34, 413), (x + 40, 421, 0)), beak, w=5, edge=3)
    H0 = (258, 122)

    @once
    def head_at(f):
        return H0[0] + head_x(f), H0[1] + head_y(f) + 0.4 * squat(f)

    def on_head(f, x, y):
        a = math.radians(turn(f))
        h = head_at(f)
        x = 14 + (x - 14) * short(f) if x > 14 else x
        return h[0] + x * math.cos(a) - y * math.sin(a), h[1] + x * math.sin(a) + y * math.cos(a)
    face_yaw = (lambda f: 1.35 * yaw(f - 5 if not t.enters else max(f - 5, 0)))              # the head goes round after the body
    short = (lambda f: cos(17 + face_yaw(f) * 0.6) / cos(17))                                # the beak points a little towards us

    # ---- body, neck
    b = t.layer("body", root, d=B(lambda f: (0, squat(f)), beats(t, (0, 130, 3), rest=30)), **here)
    wag = b.group(pivot=(112, 326), r=B(lambda f: 4 * math.sin(TAU * 3 * f / END) + (12 * nod(f) if t.enters else 0), beats(t, (land, 126, 5), rest=10)), d=B(lambda f: (aside(f, -14), 0), soft))
    part(wag, spline((112, 300), (50, 290, 0), (66, 319), (44, 336, 0), (74, 350), (118, 354)), white, w=6, edge=5)
    bd = spline((92, 292), (150, 242), (214, 230), (268, 242), (298, 294), (278, 352), (208, 384), (130, 371), (86, 334))
    b.stroke(bd, white.dark, 15)
    b.fill(bd, lin((130, 240), (260, 390), *white.fill))
    b.stroke(bd.inset(8), lin((130, 240), (260, 390), (0, "#ffffff", 0.95), (0.6, "#ffffff", 0)), 6)
    b.stroke(bd, white.line[1], 6)

    def spine(f):
        h, q = on_head(f, -12, 14), squat(f)
        low, mid = (240, 312 + q), (292 - 0.2 * head_x(f), 254 + 0.8 * q)
        return low, mid, (lerp(mid[0], h[0], 0.55) - 14, lerp(mid[1], h[1], 0.55)), h

    def neck(f):
        return whole(tube(spine(f), lambda u: lerp(31, 22, u), 6, ends=(0.4, 0.4)))
    busy = beats(t, (6, land + 26, 3), (land + 26, snaps[-1] + 32, 4), rest=12)
    n = t.layer("neck", root, **here)
    nk = Morph(once(neck), busy)
    n.stroke(nk, white.dark, 15)
    n.fill(nk, lin((130, 240), (260, 390), *white.fill))
    n.stroke(nk, white.line[1], 6)
    # The neck runs into the breast without a line.
    n.group(d=B(lambda f: (0, squat(f)), busy)).fill(ell(247, 316, 41, 46), lin((130, 240), (260, 390), *white.fill))

    # ---- the pouch hangs from the jaw as its weight wants, whichever way the beak points
    us = (0.07, 0.24, 0.42, 0.60, 0.78, 0.92)
    hang = (0.42, 0.86, 1.0, 0.92, 0.62, 0.26)

    @once
    def sack(f):
        """(J, T, dir): the two ends of the jaw and the way the pouch hangs."""
        a = math.radians(turn(f))
        j, e = on_head(f, 14, 22), on_head(f, 184, 24)
        dx, dy = -math.sin(a) * 0.70, math.cos(a) * 0.70 + 0.30
        l = math.hypot(dx, dy)
        return j, e, (dx / l, dy / l), -math.sin(a)

    def under(f, u, v):
        j, e, d, up = sack(f)
        i = next((i for i in range(1, len(us)) if us[i] >= u), len(us) - 1)
        p = lerp(hang[i - 1], hang[i], clamp((u - us[i - 1]) / (us[i] - us[i - 1])))
        far = load(f) * p * (1 + 0.8 * up * (0.45 - u)) * v
        return lerp(j[0], e[0], u) + d[0] * far, lerp(j[1], e[1], u) + d[1] * far

    def pouch(f):
        j, e, d, _ = sack(f)
        out = [(*j, 0)]
        for i, u in enumerate(us):
            p = under(f, u, 1)
            kick = 14 * fuss(f) * max(0.0, math.sin(TAU * (6 + i % 3) * f / END + i * 2.3)) * clamp(load(f) / 70)
            out.append((p[0] + d[0] * kick, p[1] + d[1] * kick))
        return spline(*out, (*e, 0))
    sacked = beats(t, (6, land + 26, 3), (land + 26, snaps[-1] + 32, 3), rest=6)
    m = Morph(once(lambda f: whole(pouch(f)) if t.enters and f < snaps[-1] + 30 else pouch(f)), sacked)
    sk = t.layer("pouch", root, **here)
    sk.stroke(m, beak.dark, 16)
    sk.fill(m, lin((290, 140), (360, 270), "#ffd98a", "#ffb347", "#e8741f"))
    inside = t.layer("catch", root, **here).clip(m)
    colours = ("#ff4d63", "#2f8cff", "#9a6bff", "#34c77b", "#ffd23f")
    for i, (u, v, r, z) in enumerate(((0.27, 0.76, -16, 20), (0.55, 0.72, 14, 22), (0.20, 0.38, 24, 8), (0.62, 0.30, -10, 4), (0.80, 0.62, -30, 10))):
        def at(f, u=u, v=v, z=z, i=i):
            """It drops in where the beak is open, and slides to its place."""
            k = smooth((f - snaps[i] + 1) / 9) if t.enters else 1
            p, q = under(f, lerp(0.62, u, k), lerp(-0.1, v, k)), 14 * fuss(f)
            return p[0] + aside(f, z) + 0.4 * q * math.sin(TAU * (3 + i % 2) * f / END + i), p[1] + 0.3 * q * math.sin(TAU * (2 + i % 3) * f / END + 2 * i)
        g = inside.group(d=B(at, sacked), o=B(lambda f, i=i: 100 if f >= snaps[i] else 0, 1) if t.enters else 100,
                         r=B(lambda f, r=r, i=i: 0.8 * turn(f) + r + 30 * fuss(f) * math.sin(TAU * (4 + i % 3) * f / END + i * 1.9), beats(t, (land, 126, 4), rest=6)))
        fishy(g, colours[i], 1.12)
    over = t.layer("pouch skin", root, **here)
    over.fill(m, lin((290, 140), (360, 270), "#ffd27a", "#ff9d2e", "#e2671c"), o=22)
    over.stroke(m, beak.dark, 7)
    over.stroke(Morph(lambda f: spline(under(f, 0.13, 0.62), under(f, 0.26, 0.84), under(f, 0.42, 0.88), closed=False), sacked), "#fff6d8", 7, o=80)

    # ---- the fish on their way: up before the bird, and down behind its jaw
    def flying(f, i):
        q = clamp((f - ups[i]) / air)
        x0, x1 = 394 - 3 * (i % 2), 372 + 5 * (i % 3)
        y0, y1, top = 462, on_head(ups[i] + air, 120, 20)[1], 66 + 9 * (i % 3)
        a, b = math.sqrt(y0 - top), math.sqrt(y1 - top)
        k = lerp(-a, b, q)
        return lerp(x0, x1, q) + 46 * math.sin(math.pi * min(q * 1.25, 1)), top + k * k

    def fish(i, down):
        half = ups[i] + round(air * 0.6)
        a, b = (half, snaps[i] + 1) if down else (ups[i], half)
        g = t.layer("fish", pivot=(0, 0), ip=a, op=b, d=B(lambda f: flying(f, i), 1, a, b), r=B(lambda f: -84 - 210 * smooth((f - ups[i] - 4) / (air - 4)), 2, a, b), s=(100, 100) if down else B(lambda f: (100 * clamp(0.55 + (f - ups[i]) / 10, 0.55, 1),) * 2, 3, a, b))
        fishy(g, colours[i], 1.1)
    if t.enters:
        for i in range(5):
            fish(i, True)

    # ---- the head
    hd = t.null("head", root, pivot=(0, 0), d=B(head_at, busy), r=B(turn, busy))
    crest = t.layer("crest", hd, pivot=(-26, -24), r=B(lambda f: (1.1 * (turn(max(0, f - 4)) - turn(f)) if t.enters and f < 160 else 0) + 5 * math.sin(TAU * 2 * f / END), beats(t, (6, 126, 4), rest=12)), **here)
    for a, l_ in ((-96, 40), (-122, 58), (-150, 52)):
        part(crest, leaf(-22, -24, a, l_, 15), white, w=4, edge=3, skirt=12)
    reach = B(lambda f: (100 * short(f), 100), soft)
    over2 = t.layer("jaw", hd, **here).group(pivot=(14, 24), s=reach)
    over2.stroke(spline((12, 24), (100, 27), (184, 26), closed=False), beak.dark, 17)
    over2.stroke(spline((12, 24), (100, 27), (184, 26), closed=False), beak.fill[1], 7)
    h = t.layer("face", hd, **here)
    part(h, spline((-42, -4), (-24, -38), (14, -42), (42, -20), (40, 16), (6, 34), (-30, 26)), white, w=6, edge=6)
    up = h.group(pivot=(26, 14), r=B(lambda f: -open_(f), beats(t, (ups[0], snaps[-1] + 6, 3), rest=60))).group(pivot=(14, 14), s=reach)
    bk = spline((22, -16, 0), (84, -9), (168, 3), (206, 9), (215, 22), (202, 42), (190, 25), (110, 21), (20, 22, 0))
    part(up, bk, beak, w=6, edge=5, ang=80)
    up.stroke(spline((44, -4), (104, 2), (174, 13), closed=False), "#fff0b8", 5, o=75)
    up.fill(ell(62, 4, 7, 3), beak.dark)
    side = h.group(d=B(lambda f: (26 * sin(face_yaw(f)), 0), soft))
    side.fill(ell(10, -6, 27, 25), lin((-8, -28), (28, 18), "#ffe6a8", "#ffc24a"))
    side.fill(ell(-14, 18, 13, 8), "#ff9d9d", o=75)

    def look(f):
        if not t.enters:
            return 3.4 * during(f, 24, 74, 10) - 3 * during(f, 96, 140, 10), 2.6 * during(f, 24, 74, 10)
        i = min(max(int((f - ups[0]) // 8), 0), 4)
        w = during(f, ups[0] - 4, snaps[-1] + 2, 5)
        p, e = flying(max(f, ups[i]), i), on_head(f, 10, -8)
        a = math.radians(-turn(f))
        dx, dy = p[0] - e[0], p[1] - e[1]
        l = math.hypot(dx, dy) or 1
        dx, dy = (dx * math.cos(a) - dy * math.sin(a)) / l * 6, (dx * math.sin(a) + dy * math.cos(a)) / l * 6
        return lerp(2 * (1 - smooth((f - 130) / 20)), dx, w), lerp(3 * (1 - smooth((f - 130) / 20)), dy, w)
    if t.enters:
        wide = (lambda f: 1 + 0.24 * during(f, ups[0], snaps[-1], 6) - 0.96 * during(f, 141, 149, 4))
    else:
        wide = (lambda f: 1 - 0.96 * during(f, 80, 88, 4) - 0.96 * during(f, 150, 158, 4))
    gaze(side, 10, -7, 17, "#4a2a10", wide, B(look, beats(t, (ups[0] - 4, snaps[-1] + 6, 3), rest=6)), glad=(lambda f: snaps[-1] + 5 <= f < snaps[-1] + 30) if t.enters else None, squeeze=(lambda f: land - 1 <= f < land + 8) if t.enters else None, side=-1)

    # ---- the scarf, the wing
    tie = t.null("tie", root, pivot=(0, 0), d=B(lambda f: tuple(lerp(spine(f)[2][i], spine(f)[1][i], 0.62) for i in (0, 1)), busy))
    silk = enamel("#f33250")
    tails = t.layer("scarf", tie, pivot=(-22, 4), r=B(lambda f: 7 * math.sin(TAU * 3 * f / END) + ((9 * math.sin(f * 0.9) * fly(f) - 70 * (head_y(f) - head_y(max(0, f - 6))) / 40) * (1 - smooth((f - 140) / 20)) if t.enters else 0), beats(t, (5, 126, 3), rest=10)), **here)
    part(tails, Morph(lambda f: (lambda s: spline((-14, -6), (-66, -14 + 4 * s(0)), (-116, -26 + 9 * s(1), 0), (-94, 2 + 8 * s(1)), (-122, 20 + 10 * s(1), 0), (-68, 18 + 4 * s(0)), (-20, 10)))(lambda d: math.sin(TAU * 3 * f / END - 1.2 * d)), 10), silk, w=5)
    knot = t.layer("knot", tie, pivot=(0, 0), **here)
    part(knot, spline((-30, -8), (4, 2), (36, -8), (38, 12), (4, 22), (-30, 12)), silk, w=5)
    part(t.layer("bow", tie, d=B(lambda f: (aside(f, 34), 0), soft), **here), ell(-27, 4, 16), silk, w=4, edge=3)
    wg = t.layer("wing", root, pivot=(222, 278), d=B(lambda f: (aside(f, 52), squat(f) - 1.5 * breath(f)), beats(t, (5, 126, 3), rest=12)), s=B(lambda f: ((100 + 12 * fly(f)) * cos(yaw(f)), 100 - 6 * fly(f)), beats(t, (5, land + 6, 3), rest=15)),
                 r=B(lambda f: 1.6 * math.sin(TAU * 2 * f / END) + flap(f) + (9 * nod(f) if t.enters else 0), beats(t, (5, land + 28, 2), (land + 28, 126, 4), rest=12)), **here)
    part(wg, wing, white, w=6, edge=6)
    for y in (288, 312):
        wg.stroke(spline((130, y + 4), (168, y + 10), (202, y - 2), closed=False), "#7486b0", 5, o=70)
    if t.enters:
        for i in range(5):
            fish(i, False)
            burst(t, None, (392, 452), 6, ups[i], drops(9), power=78, up=0.9, spread_=100, dur=16, fall=1.35, seed=4 + i, stagger=0.3, turn=0)
        spark(t, 150, 262, land + 10, 36, parent=root, dur=26)
        spark(t, 424, 118, snaps[-1] + 6, 46, dur=28)
    else:
        spark(t, 150, 262, 20, 34, parent=root, dur=40)
        spark(t, 452, 128, 112, 32, parent=root, dur=40)


@trophy("patience", fit=(1.0, (256, 478)), acts=True)
def snail(t):
    """A pole grows up with its flag rolled; a snail comes crawling from very far away, touches it with its nose at last,
    and the flag of the finish rolls out. Then it stands there, sleepy and content."""
    skin, shell = enamel("#f2b25e"), enamel("#9a5bd8")
    paces = (7, 22, 38, 55, 72)                             # when each pull of the crawl begins; the last one is over
    touch = 84
    yaw = add(come(t, (0, -22), (paces[1], -22), (paces[2], 4), (paces[3], -12), (touch, 12), (touch + 22, -4), (touch + 42, 0), (END, 0)), t.live(sway(14)))
    turn_ = Glide([0, 8, 15, 22, 30, 38, 46, 55, 64, 73, 84, 95, 106, 116, 126, 141, 157, END], yaw, 126) if t.enters else beats(t)
    size = come(t, (0, 0.0), (4, 0.0, "lin"), (8, 0.085), (paces[1], 0.18), (paces[2], 0.38), (paces[3], 0.68), (paces[4], 1), (END, 1))
    ground(t, y=476, r=200, o=40) if not t.enters else None

    def foot_at(k):
        """Where on the way it is when it looks k as large as it will be: straight at us out of the distance."""
        return 178 - 104 * (1 - k) + 12 * math.sin(TAU * k), 474 - 214 * (1 - k)
    if t.enters:
        shade = ground(t, 256, 476, 200, 40)
        shade.tr["o"] = B(lambda f: 100 * smooth((size(f) - 0.4) / 0.6), 6)
    trail = t.layer("trail", o=K((0, 0), (paces[3], 0), (paces[4] + 6, 100), (END, 100)) if t.enters else 100)
    trail.stroke(spline((34, 468), (130, 472), (240, 469), closed=False), lin((34, 0), (240, 0), (0, "#bfe9ff", 0), (0.5, "#bfe9ff", 0.7), (1, "#ffffff", 0.9)), 9)

    # ---- the flag it has been going to for a month
    twang = come(t, (0, 0), (touch - 2, 0, "out"), (touch + 3, 3.2, "in"), (touch + 8, -3.4), (touch + 15, 2.4), (touch + 23, -1.6), (touch + 32, 0.8), (touch + 42, 0), (END, 0))
    grown = come(t, (0, 416, "out"), (12, -14), (19, 6), (26, 0), (END, 0))
    out = come(t, (0, 0.0), (touch + 1, 0.0, "in"), (touch + 9, 0.55, "lin"), (touch + 16, 1), (END, 1))
    flap = (lambda f: 1 + 1.5 * during(f, touch + 8, touch + 62, 22)) if t.enters else (lambda f: 1.0)
    fl = t.layer("flag", pivot=(456, 474), r=B(twang, beats(t, (touch - 2, touch + 42, 3), rest=60)))
    fl.clip(rrect(300, -30, 210, 508, 5))
    fl = fl.group(d=B(lambda f: (0, grown(f)), beats(t, (0, 26, 2), rest=60)))
    fl.stroke(poly((456, 74), (456, 510), closed=False), SILVER.dark, 21)
    fl.stroke(poly((456, 74), (456, 510), closed=False), lin((449, 0), (463, 0), *SILVER.fill[:6]), 9)
    part(fl, ell(456, 66, 12), GOLD, w=4, edge=0.1, hi=0, lo=0)
    waves = beats(t, (0, touch, 60), (touch, 150, 3), rest=7)
    length = (lambda f: 122 * cos(12 + 1.2 * yaw(f)) / cos(12))

    def cell(u0, u1, v0, v1):
        def at(f):
            def q(u, v):
                u = min(u, out(f))
                k = flap(f) * u
                return (449 - length(f) * u + 5 * k * v * math.sin(TAU * 3 * f / END + 1), 88 + 98 * v + 8 * k * math.sin(TAU * (3 * f / END + u * 0.9)))
            n = 8 if u1 - u0 == 1 else 2                    # the cloth has the points of its cells, so their edges meet
            us = [lerp(u0, u1, i / n) for i in range(n + 1)]
            return join(spline(*[q(u, v0) for u in us], closed=False), spline(*[q(u, v1) for u in reversed(us)], closed=False))
        return Morph(once(at), waves)
    cloth = cell(0, 1, 0, 1)
    fl.paint(cloth, ("#1d2236", 100, 15), "#ffffff")
    for i in range(4):
        for j in range(3):
            if (i + j) % 2 == 0:
                fl.fill(cell(i / 4, (i + 1) / 4, j / 3, (j + 1) / 3), "#262c45")
    fl.fill(cloth, lin((449, 90), (330, 190), (0, "#ffffff", 0.3), (0.5, "#1d2236", 0), (1, "#1d2236", 0.35)))
    if t.enters:
        # What is still rolled up.
        thick = (lambda f: 13 * math.sqrt(max(0.0, 1 - out(f))))
        roll_ = fl.group(pivot=(449, 137), d=B(lambda f: (-122 * out(f) - thick(f) * 0.7, 0), beats(t, (touch, touch + 18, 2), rest=60)), s=B(lambda f: (100 * thick(f) / 13, 100), beats(t, (touch, touch + 18, 2), rest=60)), o=B(lambda f: 100 if f < touch + 15 else 0, 1))
        r = rrect(436, 84, 26, 106, 9)
        roll_.stroke(r, "#1d2236", 11)
        roll_.fill(r, lin((436, 0), (462, 0), "#c9d3ea", "#ffffff", "#8b97bb"))
        for y in (102, 137, 172):
            roll_.fill(rrect(436, y - 9, 26, 17, 3), "#262c45")

    # ---- the body: 1 at rest, 2 stretched to the pole; at every pull it goes long and then short
    if t.enters:
        keys = [(0, 1.0)]
        for a, b in zip(paces, paces[1:]):
            keys += [(a, 0.86), (lerp(a, b, 0.5), 1.42)]
        far = keyed(*[(round(f), v) for f, v in keys], (paces[4], 0.88), (touch, 2.0, "out"), (touch + 5, 1.86), (touch + 20, 1.2), (touch + 34, 0.95), (touch + 46, 1), (END, 1))
    else:
        far = (lambda f: 1.0)
    ripple = (lambda f: math.sin(TAU * 2 * f / END))
    nap = ((lambda f: during(f, 88, 158, 26)) if not t.enters else (lambda f: 0.0))         # it nearly falls asleep

    def between(f, short, rest, long):
        e = far(f)
        a, b, k = (short, rest, clamp((e - 0.7) / 0.3)) if e < 1 else (rest, long, e - 1)
        return tuple(lerp(u, v, k) for u, v in zip(a, b))

    @once
    def head_at(f):
        x, y = between(f, (338, 350), (358, 340), (402, 330))
        return x + 3 * ripple(f), y + 5 * nap(f)

    def foot(f):
        tail, front, high = between(f, (66, 326, 46), (50, 338, 40), (74, 356, 34))
        l, low = front - tail, 467
        return spline((tail, low, 0), (tail + 0.2 * l, low - 0.55 * high), (tail + 0.45 * l, low - high), (tail + 0.7 * l, low - high), (tail + 0.93 * l, low - 0.72 * high),
                      (front, low - 0.25 * high), (front - 10, low, 0), (tail + 0.5 * l, low))

    def neck(f):
        h = head_at(f)
        a, b = between(f, (228, 440), (232, 440), (238, 444)), between(f, (296, 430), (306, 428), (322, 420))
        return tube((a, b, (lerp(b[0], h[0], 0.62) + 4, lerp(b[1], h[1], 0.5)), h), lambda u: lerp(20, 34, min(1, u * 2.2)), 5, ends=(0.3, 0.6))
    pace = beats(t, (7, touch + 46, 4), rest=15)
    root = t.null("snail", pivot=(178, 474), d=B(lambda f: (foot_at(size(f))[0] - 178, foot_at(size(f))[1] - 474), beats(t, (4, 74, 2), rest=60)), s=B(lambda f: (100 * size(f),) * 2, beats(t, (4, 74, 2), rest=60))) if t.enters else None
    here = dict(ip=4) if t.enters else {}
    b = t.layer("body", root, **here)
    head = Morph(lambda f: ell(*head_at(f), 47, 43), pace)
    shapes = [Morph(once(foot), pace), Morph(once(neck), pace), head]
    slot = t.layer("stalks", root, **here)

    # ---- the eyes on their stalks, each with a will of its own; one stands nearer to us than the other
    look_yaw = add(yaw, lambda f: 0.0)
    stare = (lambda f: 0.20 * during(f, touch - 1, touch + 24, 5)) if t.enters else (lambda f: 0.0)
    rest = ((-22, -112), (38, -116))
    ahead = ((-4, -100), (30, -112))

    def eye_at(i):
        def at(f):
            h, k = head_at(max(0.0, f - 3) if t.enters and f < 150 else f), clamp(far(f) - 1)
            on = tuple(h[j] + lerp(rest[i][j], ahead[i][j], k) for j in (0, 1))
            z = (20, -20)[i]
            return on[0] + 5 * math.sin(TAU * (2 * f / END + i * 0.35)) - 5 * math.sin(TAU * i * 0.35) + (z + 14) * sin(look_yaw(f)), on[1] + (4 + 5 * i) * nap(f) + 2.2 * math.sin(TAU * (f / END + 0.2 + 0.3 * i)) - 2.2 * math.sin(TAU * (0.2 + 0.3 * i))
        return once(at)
    quick = beats(t, (7, touch + 46, 3), rest=9)
    for i in (0, 1):
        spot = eye_at(i)

        def stalk(f, i=i, spot=spot):
            h, e = head_at(f), spot(f)
            foot_ = (h[0] + (-20, 18)[i] + (20, -20)[i] * 0.5 * sin(look_yaw(f)), h[1] - 24)
            return spline(foot_, (lerp(foot_[0], e[0], 0.5) + (-12, 9)[i], lerp(foot_[1], e[1], 0.55)), e, closed=False)
        q = Morph(once(stalk), quick)
        slot.paint(q, (skin.dark, 100, 29), (lin((310, 320), (380, 210), *skin.fill), 100, 14))
        g = slot.group(d=B(spot, quick))
        ball = g.group(s=B(lambda f: (100 * (1 + stare(f)),) * 2, beats(t, (touch - 2, touch + 25, 4), rest=60)))
        ball.stroke(ell(0, 0, 25), "#8a4f1a", 12)
        ball.fill(ell(0, 0, 25), rad((-7, -9), 38, "#ffffff", "#ffffff", "#ccd6ea"))

        def look(f, i=i):
            x, y = 6 + 9 * sin(look_yaw(f)), 2 + 3 * nap(f)
            k = during(f, 10, touch + 6, 8) if t.enters else 0
            up = during(f, touch + 6, touch + 50, 10) if t.enters else 0            # it looks up at what it has done
            return lerp(lerp(x, 10, k), 4, up), lerp(lerp(y, 0, k), -9, up)
        pup = ball.group(d=B(look, quick), s=B(lambda f: (100 * (1 - 0.8 * stare(f)),) * 2, beats(t, (touch - 2, touch + 25, 4), rest=60)))
        pup.fill(ell(0, 0, 13, 14.5), "#1d1426")
        pup.fill(ell(-4, -6, 5), "#ffffff")
        pup.fill(ell(4, 6, 2.2), "#ffffff", o=80)
        # Sleepy and patient, one lid after the other.
        if t.enters:
            drop_ = (lambda f, i=i: 0.24 * (1 - during(f, touch - 14, 152, 12)) + 0.70 * max(during(f, paces[3] - 2 + 3 * i, paces[3] + 9 + 3 * i, 4), during(f, 124 + 3 * i, 136 + 3 * i, 5)))
        else:
            drop_ = (lambda f, i=i: 0.24 + 0.70 * during(f, 34 + 4 * i, 47 + 4 * i, 5) + 0.42 * nap(f) + 0.28 * during(f, 112 + 5 * i, 132 + 5 * i, 8) - 0.14 * during(f, 156, 176, 8))
        lid(ball, 0, 0, 26, drop_, skin.fill[1], "#8a4f1a", tilt=(-9, 9)[i], step=beats(t, (paces[3] - 2, paces[3] + 13, 2), (touch - 14, touch, 3), (122, 154, 2), rest=30) if t.enters else 3)
    for p in shapes:
        b.stroke(p, skin.dark, 17)
    for p in shapes:
        b.fill(p, lin((120, 290), (340, 470), *skin.fill))
    b.stroke(Morph(lambda f: arc(*head_at(f), 37, 33, 190, 280, 3), pace), skin.hi, 6, o=80)
    # Its face slides over the round of its head.
    face = t.layer("face", root, pivot=(0, 0), d=B(lambda f: (head_at(f)[0] + 34 * sin(look_yaw(f)), head_at(f)[1]), quick), **here)
    if t.enters:
        ooh = (lambda f: touch - 3 <= f < touch + 12)
        face.stroke(spline((2, 12), (17, 23), (33, 10), closed=False), skin.dark, 7, o=B(lambda f: 0 if ooh(f) else 100, 1))
        oh = face.group(o=B(lambda f: 100 if ooh(f) else 0, 1))
        oh.stroke(ell(20, 16, 7, 9), skin.dark, 6)
        oh.fill(ell(20, 16, 7, 9), "#6a2a1a")
    else:
        face.stroke(spline((2, 12), (17, 23), (33, 10), closed=False), skin.dark, 7)
    face.fill(ell(-14, 10, 13, 8), "#ff8f6a", o=75)

    # ---- the shell: a thick wheel, whose coil winds up towards us
    c = (178, 300)
    pull = (lambda f: 24 * (far(f) - far(max(f - 4, 0)))) if t.enters else (lambda f: 0.0)
    rocks = t.live(sway(1.9))
    sh = pose(t, "shell", root, (178, 432), d=lambda f: (7 * clamp(far(f) - 1), -2.4 * abs(far(f) - 1)), r=lambda f: rocks(f) - pull(f) + 1.0 * math.sin(TAU * 2 * f / END), step=beats(t, (4, touch + 46, 3), rest=9))
    sl = t.layer("shell", sh, **here)
    disc = spline((178, 168), (268, 194), (310, 286), (286, 384), (204, 430), (110, 412), (54, 334), (62, 238), (112, 184))
    sl.stroke(disc, shell.dark, 17)
    sl.fill(disc, lin((80, 180), (270, 420), shell.fill[1], shell.fill[2], shell.dark))
    # Its near side: more of the edge is seen on the left when it turns to the right, and the other way round.
    plate = sl.group(pivot=c, d=B(lambda f: (54 * sin(yaw(f)), 0), turn_), s=B(lambda f: (100 * cos(yaw(f)), 100), turn_))
    near = disc.scale(0.925, None, c)
    plate.stroke(near, shell.dark, 7, o=60)
    plate.fill(near, lin((80, 180), (270, 420), *shell.fill))
    plate.stroke(near.inset(4), lin((80, 180), (270, 420), (0, shell.hi, 0.9), (0.45, shell.hi, 0)), 5)
    for i in range(9):
        a, r = 0.2 + i * 0.72, 109 - i * 1.5
        plate.fill(ell(c[0] + r * math.cos(a), c[1] + r * math.sin(a) * 0.98, 6.4), "#e6c9ff", o=75)

    def rises(r):
        """How far off the wheel the coil stands, by its distance from the middle."""
        return 54 + 46 * (1 - r / 100)

    def coil(r0, r1, turns, a0):
        n = 24

        def at(f):
            out_ = []
            for i in range(n + 1):
                r, a = lerp(r0, r1, i / n), a0 + TAU * turns * i / n
                out_.append((c[0] + r * math.cos(a) * 1.02 * cos(yaw(f)) + rises(r) * sin(yaw(f)), c[1] + r * math.sin(a)))
            return spline(*out_, closed=False)
        return Morph(once(at), turn_)
    track = coil(98, 14, 2.1, 0.75)
    sl.paint(track, (lin((68, 214), (226, 383), "#95ebff", "#ca77ff", "#5729bf"), 100, 37), (shell.dark, 100, 17), (lin((70, 190), (290, 410), "#ffd66b", "#ffb52e", "#e07a1c"), 100, 8))
    a, b_ = ((touch + 14, 0), (touch + 58, 100)) if t.enters else ((12, 0), (84, 100))
    sl.stroke(track, "#fffbd9", 7, trim=(K((a[0] + 9, 0), (b_[0] + 10, 100)), K(a, b_)))
    gem_ = sl.group(d=B(lambda f: (rises(0) * sin(yaw(f)), 0), turn_))
    jewel(gem_, *c, 16, "#6bddfa")
    sl.fill(ell(130, 222, 46, 24, -34), rad((130, 222), 46, (0, "#ffffff", 0.75), (1, "#ffffff", 0)))
    sl.stroke(disc, shell.dark, 7)

    if t.enters:
        burst(t, None, (430, 322), 6, touch, stars(14), power=112, up=0.35, spread_=230, dur=24, fall=0.9, seed=11, stagger=0.5, lead=-120)
        spark(t, 60, 262, 1, 40, dur=20)
        spark(t, 456, 66, 14, 36, dur=22)
        spark(t, 456, 66, touch + 20, 46, dur=32)
    else:
        spark(t, 110, 226, 20, 40, dur=40)
        spark(t, 456, 66, 104, 40, dur=40)


@trophy("faithful", fit=(0.97, (256, 490)), acts=True)
def dog(t):
    """A rug spreads out, and a dog that saw you from far away comes in three leaps, sits down on it with a bump and is
    so glad that all of it wags; a heart goes up. Then it sits and looks at you."""
    fur = enamel("#e58a35")
    cream = Mat(["#8a4a1c", "#b3702f", "#8a4a1c"], ["#fffaf0", "#ffeccd", "#eec795"], "#ffffff", "#c98f52")
    hops = (5, 19, 34, 52)                                  # it is on the ground; the last is the rug
    land = hops[-1]
    yaw = add(come(t, (0, 14), (hops[1], 14), (hops[2], -13), (land, 3), (land + 20, -5), (land + 46, 6), (land + 78, 0), (END, 0)), t.live(sway(13)))
    head_yaw = add(come(t, (0, 16), (hops[1], 18), (hops[2], -18), (land, 0), (land + 26, -13), (land + 52, 13), (land + 82, 0), (END, 0)), t.live(sway(19, 1, 0.0)))
    aside = (lambda f, z: z * sin(0.75 * yaw(f)))
    soft = Glide([0, 5, 12, 19, 26, 34, 43, 52, 60, 70, 82, 94, 106, 118, 132, 146, 160, END], yaw, 132) if t.enters else beats(t)
    go = beats(t, (4, land + 30, 2), (land + 30, 140, 4), rest=9)
    here = dict(ip=4) if t.enters else {}

    # ---- the way here: from hop to hop, and over the ground between them
    spots = ((330, 0.05), (190, 0.19), (336, 0.42), (256, 1.0))
    tall = (26, 60, 42)

    def leap(f):
        """x and how large it is on the ground, and how high over it: (x, k, up, 0 to 1 in this leap)."""
        if not t.enters or f >= land:
            return 256, 1.0, 0.0, 1.0
        i = next((i for i in range(3) if f < hops[i + 1]), 2)
        q = clamp((f - hops[i]) / (hops[i + 1] - hops[i]))
        (x0, k0), (x1, k1) = spots[i], spots[i + 1]
        return lerp(x0, x1, q), k0 * (k1 / k0) ** q, tall[i] * 4 * q * (1 - q), q
    size = (lambda f: leap(f)[1] * smooth((f - 3) / 4)) if t.enters else (lambda f: 1.0)
    floor = (lambda f: 462 - 236 * (1 - leap(f)[1]))
    air = (lambda f: smooth(min(leap(f)[3], 1 - leap(f)[3]) * 5) if f < land else 0.0) if t.enters else (lambda f: 0.0)
    fall = (lambda f: (leap(f)[3] * 2 - 1) * air(f)) if t.enters else (lambda f: 0.0)                             # -1 up, 1 down
    breath = t.live(sway(1, 3))
    hits = (lambda f: sum(settle(f, h, a, 13, 0.16) * smooth((f - h) / 2) * (f < n) for h, n, a in ((hops[1], hops[2], 0.12), (hops[2], land, 0.14))) + 0.27 * settle(f, land + 1, 1, 16, 0.12) * smooth((f - land) / 3) * (1 - smooth((f - 120) / 20))) if t.enters else (lambda f: 0.0)
    squash = (lambda f: hits(f) - 0.07 * air(f) - 0.011 * breath(f))
    plop = come(t, (0, 0), (land - 1, 0, "out"), (land + 4, 1), (112, 1), (134, 0), (END, 0))

    # ---- the wag: the tail, then all that hangs on it
    mad = (lambda f: during(f, land + 8, 138, 16)) if t.enters else (lambda f: 0.0)
    tame = t.live(sway(1, 4))
    beat = (lambda f, ph=0.0: 0.42 * tame(f + ph * END / 4 if not t.enters else max(f + ph * END / 4, 0)) + 1.05 * math.sin(TAU * (15 * f / END + ph)) * mad(f))
    much = (lambda f: 0.10 + 0.90 * mad(f))
    lean = (lambda f: 0.075 * beat(f, -0.08) * much(f))
    pant = (lambda f: math.sin(TAU * 6 * f / END))

    rug = enamel("#3b6fd8")
    ground(t, y=488, r=170) if not t.enters else None
    if t.enters:
        ground(t, 256, 488, 170, 40).tr["o"] = K((0, 0), (4, 0), (16, 100), (END, 100))
        run = t.layer("its shadow", pivot=(0, 0), ip=4, op=land, d=B(lambda f: (leap(f)[0], floor(f) - 2), 2, 4, land), s=B(lambda f: (100 * size(f) * (1 - 0.35 * air(f)),) * 2, 2, 4, land))
        run.fill(ell(0, 0, 130, 20), rad((0, 0), 130, (0, "#000000", 0.42), (0.6, "#000000", 0.3), (1, "#000000", 0)))
    laid = come(t, (0, 0.0, "out"), (11, 1.06), (18, 0.98), (25, 1), (END, 1))
    r_ = t.layer("rug", pivot=(256, 470), s=B(lambda f: (100 * laid(f) + (4 * settle(f, land + 1, 1, 14, 0.13) * (f < 120) if t.enters else 0), 100 * laid(f) - (12 * settle(f, land + 1, 1, 14, 0.13) * (f < 120) if t.enters else 0)), beats(t, (0, 26, 2), (land, land + 30, 3), rest=60)))
    for s in (-1, 1):
        for j in range(5):
            y = 448 + j * 8
            x = 256 + s * (182 - 1.0 * abs(j - 2) ** 2 * 3)
            r_.stroke(poly((x - s * 10, y), (x + s * 9, y + 1), closed=False), "#bcd4ff", 6)
    part(r_, ell(256, 462, 180, 26), rug, w=6, edge=0.1, hi=0, lo=0)
    r_.stroke(ell(256, 460, 152, 18), "#bcd4ff", 5, o=80)

    root = pose(t, "dog", None, (256, 462), d=lambda f: (leap(f)[0] - 256 + 5 * beat(f, 0.17) * much(f), floor(f) - 462 - leap(f)[2]), lean=lean, squash=squash, k=size, step=go)
    tl = t.layer("tail", root, pivot=(338, 408), r=B(lambda f: 26 * beat(f) * (0.7 + 0.5 * much(f)) - 34 * air(f) + 5, go), d=B(lambda f: (aside(f, -80), 0), soft), **here)

    def tail_at(f):
        w = 26 * beat(f, -0.12) * (0.6 + 0.5 * much(f))
        return spline((318, 414), (372, 396), (404 + 0.4 * w, 350), (396 + w, 296), (360 + w, 282), (342 + 0.8 * w, 312), (358 + 0.4 * w, 336), (350, 366), (318, 388))
    tl.paint(Morph(once(tail_at), beats(t, (4, 140, 3), rest=5)), (fur.dark, 100, 15), lin((350, 280), (390, 410), "#fff0d2", "#ffd9a0", fur.fill[1], fur.fill[2]), (fur.dark, 100, 6))

    b = t.layer("body", root, **here)
    for s in (-1, 1):
        # The hind paws: under it at rest, hanging in the air, out to the sides when it plumps down.
        g = b.group(d=B(lambda f, s=s: (256 + s * (96 + 22 * plop(f) - 26 * air(f)) + aside(f, 46), 450 + 34 * air(f) - 2 * plop(f)), go), r=B(lambda f, s=s: s * (-16 * plop(f) + 24 * air(f)), go))
        part(g, spline((-30, 8), (-24, -14), (0, -20), (24, -14), (30, 8), (0, 13)), cream, w=5, edge=4)
        for dx in (-9, 9):
            g.stroke(poly((dx, -4), (dx, 7), closed=False), cream.dark, 4.5)
    bd = spline((256, 226), (318, 254), (344, 330), (356, 410), (330, 452), (182, 452), (156, 410), (168, 330), (194, 254))
    part(b, bd, fur, w=7, edge=8)
    for s in (-1, 1):
        g = b.group(pivot=(256 + s * 70, 390), r=B(lambda f, s=s: s * (-13 * plop(f) + 14 * air(f)), go), d=B(lambda f: (aside(f, 36), 0), soft))
        part(g, spline((256 + s * 62, 362), (256 + s * 104, 382), (256 + s * 108, 432), (256 + s * 84, 452), (256 + s * 44, 448), (256 + s * 44, 398)), fur, w=6, edge=6)
    trunk = Ball(256, 340, 104, 150, lambda f: 0.75 * yaw(f), deep=78, step=soft)
    b.fill(trunk.wrap(spline((256, 240), (304, 270), (306, 336), (284, 396), (256, 412), (228, 396), (206, 336), (208, 270))), lin((256, 240), (256, 410), *cream.fill))
    for y in (326, 352):
        b.stroke(trunk.wrap(spline((234, y), (244, y + 14), (256, y + 4), (268, y + 14), (278, y), closed=False)), "#d9a366", 5, o=70)
    for s in (-1, 1):
        # The front legs reach out in the leap and prop it when it sits down.
        def foot(f, s=s):
            rest_, tuck = (256 + s * (35 + 26 * plop(f)) + aside(f, 92), 442), (256 + s * 50 + aside(f, 92), lerp(376, 420, clamp(fall(f))))
            return tuple(lerp(u, v, air(f)) for u, v in zip(rest_, tuck))

        def limb(f, s=s, foot=foot):
            p = foot(f)
            return spline((256 + s * 35 + aside(f, 66), 344), (256 + s * (35 + 20 * air(f) + 12 * plop(f)) + aside(f, 80), lerp(392, 388, air(f))), (p[0], p[1] - 17 * (1 - 0.6 * air(f))), closed=False)
        b.paint(Morph(once(limb), go), (fur.dark, 100, 62), (lin((220, 330), (300, 450), *fur.fill), 100, 46))
        g = b.group(d=B(foot, go), r=B(lambda f, s=s: s * (-18 * plop(f) + 30 * air(f)), go))
        part(g, spline((-31, 10), (-28, -12), (0, -22), (28, -12), (31, 10), (0, 17)), cream, w=6, edge=4)
        for dx in (-9, 9):
            g.stroke(poly((dx, -2), (dx, 11), closed=False), cream.dark, 5)
    col = t.layer("collar", root, **here)
    band = join(arc(256, 250, 84, 24, 162, 18, 6), arc(256, 270, 84, 24, 18, 162, 6))
    part(col, band, enamel("#e0222f"), w=5, edge=3, ang=20)
    # Studs go round with it.
    for az in (-66, -33, 33, 66):
        def stud(f, az=az):
            a = az + 0.75 * yaw(f)
            return 84 * sin(a), 24 * cos(a)
        g = col.group(d=B(lambda f, stud=stud: (256 + stud(f)[0], 260 + stud(f)[1]), soft))
        g.fill(ell(0, 0, 6.4), GOLD.dark)
        g.fill(ell(0, 0, 4), "#ffe26b")
    tag = t.layer("tag", root, pivot=(256, 288), r=B(lambda f: 20 * beat(max(0, f - 3) if t.enters else f, -0.2) * (0.4 + much(f)) + (40 * settle(f, land + 2, 1, 13, 0.1) * (f < 130) + 20 * air(f) * fall(f) if t.enters else 0), go),
                  d=B(lambda f: (aside(f, 92), -14 * air(f) * max(0.0, fall(f))), go), s=B(lambda f: (100 * cos(0.75 * yaw(f)), 100), soft), **here)
    heart = Path([(256, 350, 240, 336, 272, 336), (290, 306, 290, 322, 290, 290), (256, 304, 262, 288, 250, 288), (222, 306, 222, 290, 222, 322)])
    part(tag, heart, GOLD, w=5, edge=4)
    tag.fill(heart.scale(0.65, c=(256, 319)), lin((242, 306), (254, 332), "#ff799a", "#e41636"))
    tag.fill(ell(245, 308, 6, 4, -26), "#ffffff", o=82)
    tag.stroke(ell(256, 290, 7), GOLD.dark, 8)
    tag.stroke(ell(256, 290, 7), GOLD.fill[1], 3)

    # ---- the head: all that is on it slides over it as it turns
    tilt = come(t, (0, 0), (land + 12, 0), (land + 26, -9), (land + 40, -8), (land + 54, 10), (land + 68, 9), (land + 88, 0), (END, 0)) if t.enters else (lambda f: 7.5 * during(f, 30, 92, 18))
    nod = (lambda f: 3 * breath(f - 6) - 10 * fall(f) + (9 * settle(f, land + 2, 1, 16, 0.11) * (1 - smooth((f - 120) / 20)) * (f >= land) if t.enters else 0)) if t.enters else (lambda f: 3 * breath(f - 6))
    ball = Ball(256, 164, 122, 108, head_yaw, nod, deep=74, step=go if t.enters else soft)
    hd = t.null("head", root, pivot=(256, 250), r=B(lambda f: tilt(f) - 9 * beat(f, -0.16) * much(f), go),
                d=B(lambda f: (0.35 * aside(f, 60), -1.2 * pant(f) - 1.6 * breath(f - 5) - 8 * air(f) + (15 * settle(f, land + 3, 1, 15, 0.12) * (1 - smooth((f - 120) / 20)) * (f >= land) if t.enters else 0)), beats(t, (4, 140, 3), rest=5)))
    ears = t.layer("ears", hd, **here)
    fold = add(come(t, (0, 40), (hops[0] + 5, 56), (hops[1] - 3, -12), (hops[1] + 6, 62), (hops[2] - 3, -14), (hops[2] + 7, 64), (land - 5, -16), (land + 1, -18, "in"), (land + 7, 70), (land + 15, 30), (land + 23, 50), (land + 34, 26), (land + 60, 14), (land + 84, 0), (END, 0)),
               (lambda f: 0.0) if t.enters else (lambda f: -7 * during(f, 30, 92, 14) + 16 * during(f, 118, 126, 4)))
    for s in (-1, 1):
        def ear(f, s=s, k=1.0, grow=1.0):
            a = math.radians(-65 + fold(max(0.0, f - (1.5 if s < 0 else 0)) if t.enters else f) + 12 * s * beat(f, -0.2) * much(f) - (5 * during(f, 60, 72, 5) * (s > 0) if not t.enters else 0))
            # The one that comes forward is a little wider.
            w = 1 - 0.55 * s * sin(head_yaw(f))
            bx, by, l = 256 + s * 66 * cos(head_yaw(f)) - 12 * sin(head_yaw(f)), 112, 82 * grow
            if k < 1:
                bx += 10 * sin(head_yaw(f))
            tx, ty = bx + s * math.cos(a) * l, by + math.sin(a) * l
            px, py = -math.sin(a) * s * 15 * k * w, math.cos(a) * 15 * k
            mx, my = bx + s * math.cos(a) * l * 0.62, by + math.sin(a) * l * 0.62
            return Path([(bx + s * 38 * k * w, by + 28 * k) * 3, (tx, ty, mx + px * 1.9, my + py * 1.9, tx - px * 0.5, ty - py * 0.5), (bx - s * 38 * k * w, by - 22 * k) * 3])
        at = beats(t, (4, 140, 3), rest=9)
        ears.paint(Morph(once(ear), at), (fur.dark, 100, 15), lin((256 + s * 40, 60), (256 + s * 110, 140), *fur.fill), (fur.dark, 100, 6))
        ears.fill(Morph(lambda f, ear=ear: ear(f, k=0.52, grow=0.74), at), "#ffd9c0")
    h = t.layer("head", hd, **here)
    face = spline((256, 70), (324, 84), (366, 138), (364, 198), (320, 246), (256, 262), (192, 246), (148, 198), (146, 138), (188, 84))
    gape = come(t, (0, 30), (land - 2, 30), (land + 2, 0), (land + 14, 0), (land + 24, 34), (land + 66, 30), (land + 96, 8), (END, 8))
    mo = beats(t, (land - 2, land + 26, 3), rest=15) if t.enters else END

    def chin(f):
        g = gape(f)
        return spline((222, 210, 0), (290, 210, 0), (298, 226 + 0.45 * g), (256, 236 + 1.05 * g), (214, 226 + 0.45 * g))
    ajar = B(lambda f: 100 if gape(f) > 6 else 0, 1) if t.enters else 100
    jaw = ball.spot(h, 256, 214, 14).group(o=ajar)
    jaw.paint(Morph(once(chin), mo) if t.enters else chin(0), (cream.dark, 100, 24), (cream.fill[1], 100, 10))
    part(h, face, fur, w=7, edge=8)
    mask = t.layer("mask", hd, **here)
    mask.clip(face.inset(4))
    mask.fill(ball.wrap(spline((256, 168), (296, 154), (340, 176), (376, 190), (360, 250), (256, 276), (152, 250), (136, 190), (172, 176), (216, 154))), lin((256, 150), (256, 260), *cream.fill))
    for s in (-1, 1):
        ball.spot(mask, 256 + s * 44, 110).fill(ell(256 + s * 44, 110, 17, 11, s * -14), cream.fill[0])
    # The muzzle stands out of the face.
    snout = ball.spot(mask, 256, 206, 12)
    snout.fill(ell(256, 208, 62, 42), rad((250, 196), 62, (0, "#ffffff", 0.95), (0.6, "#ffffff", 0.45), (1, "#ffffff", 0)))
    f2 = t.layer("face", hd, **here)

    if t.enters:
        wide = (lambda f: 1 + 0.16 * during(f, 0, land, 5) - 0.95 * during(f, 141, 149, 4))
    else:
        wide = (lambda f: 1 + 0.06 * during(f, 30, 92, 12) - 0.95 * during(f, 16, 24, 4) - 0.95 * during(f, 118, 126, 4))
    for s in (-1, 1):
        x = 256 + s * 48
        gaze(ball.spot(f2, x, 152), x, 152, 21, "#4a2208", wide, B(lambda f: (-5 * sin(head_yaw(f)) * 1.6, 0.5 - 0.1 * nod(f)), soft), glad=(lambda f: land + 9 <= f < 130) if t.enters else None, squeeze=(lambda f: land <= f < land + 9) if t.enters else None, side=-s)
        ball.spot(f2, 256 + s * 88, 200).fill(ell(256 + s * 88, 200, 18, 11), "#ff9d78", o=70)
        # The brows lift when it listens.
        lifted = (lambda f: -6 * during(f, 0, land, 5)) if t.enters else (lambda f: -6 * during(f, 30, 92, 12))
        ball.spot(f2, 256 + s * 46, 118).group(d=B(lambda f: (0, lifted(f)), beats(t, rest=6))).stroke(arc(256 + s * 46, 122, 16, 9, 205 + s * 12, 335 + s * 12, 3), fur.dark, 6)
    # The mouth under the nose, the tongue out of it.
    mouth = ball.spot(f2, 256, 214, 16)
    if t.enters:
        cheeks = mouth.group(pivot=(256, 214), s=B(lambda f: (100 * (0.7 + 0.3 * during(f, land, land + 22, 4)),) * 2, beats(t, (land, land + 22, 3), rest=60)), o=B(lambda f: 100 if land + 1 <= f < land + 18 else 0, 1))
        for s in (-1, 1):
            q = ell(256 + s * 44, 218, 38, 30)
            cheeks.stroke(q, "#d39a5e", 6)
            cheeks.fill(q, rad((256 + s * 38, 208), 44, *cream.fill))
        cheeks.fill(ell(256, 216, 44, 24), cream.fill[1])
    inside = mouth.group(o=ajar)
    open_ = (lambda f: spline((224, 211, 0), (256, 219), (288, 211, 0), (286, 222 + 0.5 * gape(f)), (256, 228 + 0.95 * gape(f)), (226, 222 + 0.5 * gape(f))))
    inside.fill(Morph(once(open_), mo) if t.enters else open_(0), lin((256, 210), (256, 270), "#5a1626", "#9c2f47"))
    lick = come(t, (0, 0.9), (land - 3, 1.1, "out"), (land + 2, 0), (land + 17, 0, "out"), (land + 27, 1.30), (land + 66, 1.2), (land + 96, 1), (END, 1))
    tongue = mouth.group(pivot=(256, 218), s=B(lambda f: (100 * min(1, 0.4 + lick(f)), 100 * lick(f) * (0.95 + 0.09 * pant(f))), beats(t, (4, 140, 3), rest=5)),
                         r=B(lambda f: -16 * beat(max(0, f - 3) if t.enters else f, -0.25) * much(f) + 22 * fall(f), go), o=B(lambda f: 100 if lick(f) > 0.08 else 0, 1) if t.enters else 100)
    tg = spline((236, 216, 0), (276, 216, 0), (279, 248), (256, 268), (233, 248))
    part(tongue, tg, enamel("#ff6f8f"), w=5, edge=4, skirt=13)
    tongue.stroke(poly((256, 224), (256, 248), closed=False), "#b0345a", 4, o=75)
    mouth.stroke(Path([(212, 206, 212, 206, 216, 222), (256, 210, 244, 226, 268, 226), (300, 206, 296, 222, 300, 206)], False), cream.dark, 8)
    nose = ball.spot(f2, 256, 188, 30)
    nose.fill(spline((256, 170), (286, 177), (280, 196), (256, 207), (232, 196), (226, 177)), "#2a1512")
    nose.fill(ell(246, 181, 10, 5), "#ffffff", o=75)

    if t.enters:
        # One heart goes up, a large one.
        up0, up1 = land + 26, land + 84
        gift = t.layer("gift", pivot=(0, 0), ip=up0, op=up1, d=B(lambda f: (446 + 9 * math.sin((f - up0) * 0.16), lerp(268, 84, smooth((f - up0) / (up1 - up0)) ** 0.8)), 3, up0, up1), r=B(lambda f: 13 * math.cos((f - up0) * 0.16), 3, up0, up1),
                       s=B(lambda f: (84 * (smooth((f - up0) / 9) + 0.16 * settle(f, up0 + 8, 1, 14, 0.14) * (f >= up0 + 8)) * (1 - smooth((f - up1 + 14) / 14)),) * 2, 2, up0, up1))
        glow(gift, (0, 0), 70, "#ff6f8f", 0.55)
        big = Path([(0, 32, -14, 18, 14, 18), (36, -10, 36, 8, 36, -30), (0, -14, 6, -34, -6, -34), (-36, -10, -36, -30, -36, 8)])
        part(gift, big, enamel("#ff3d63"), w=5, edge=5, skirt=14)
        gift.fill(ell(-16, -14, 9, 6, -34), "#ffffff", o=90)
        spark(t, 330, 226, 1, 30, dur=16)
    else:
        mote(t, [(424, 236), (436, 194), (420, 152), (430, 108)], 36, 96, shape=lambda g: hearts(17)(g, 1))
        spark(t, 290, 322, 134, 34, parent=root, dur=40)


@trophy("full_moon", fit=(0.96, (256, 440)), acts=True)
def wolf(t):
    """The moon comes up behind the crag, the wolf leaps onto it and howls once; then it sits there and breathes."""
    leap, land, call, hush = 30, 52, 70, 106
    yaw = add(come(t, (0, 58, "out"), (34, -16), (66, 4), (100, -5), (END, -5)), t.live(sway(13)))
    keys = Glide([*range(0, 72, 7), 66, 82, 100, 120, 140, 160], yaw, 36) if t.enters else swing()
    pitch, foot = 13, 446

    def view(f):
        return View(yaw(f), pitch, c=(256, foot))

    def deep(z):
        """How far something z in front of the middle moves aside as all of it turns."""
        return B(lambda f: (z * sin(yaw(f)), z * sin(pitch) * 0.5), keys)
    howl = come(t, (0, 0), (call, 0, "go"), (call + 8, 1), (hush, 1), (hush + 16, 0), (END, 0))
    inhale = add(come(t, (0, 0), (land + 6, 0), (call - 3, 1), (call + 1, 1), (call + 9, 0), (END, 0)), t.live(sway(0.34, 1, 0.0)))

    # ---- the moon: a ball far behind, that turns by itself
    M, R = (256, 208), 178
    rise = come(t, (0, 214), (8, 214, "io"), (40, -8), (54, 3), (66, 0), (END, 0))
    big = come(t, (0, 0.0), (6, 0.0, "out"), (18, 0.5, "io"), (44, 1.02), (56, 1), (END, 1))
    flare = come(t, (0, 0), (call + 2, 0), (call + 12, 1), (hush, 0.8), (hush + 28, 0), (END, 0))
    far_ = (lambda f: -96 * sin(yaw(f)))
    where = B(lambda f: (far_(f), rise(f)), keys if not t.enters else 3)
    halo_ = t.layer("halo", pivot=M, d=where, s=B(lambda f: (100 * big(f) * (1 + 0.05 * flare(f)),) * 2, 4), o=B(add(lambda f: 62 + 34 * flare(f), t.live(sway(8))), 8))
    glow(halo_, M, 246, "#ffe9a8", 0.9)
    mo = t.layer("moon", pivot=M, d=where, s=B(lambda f: (100 * big(f),) * 2, 3) if t.enters else (100, 100))
    moon = ell(*M, R)
    stone = Mat(["#8a7430", "#b39a4c", "#8a7430"], ["#fffbe4", "#ffefb0", "#e8c76a"], "#ffffff", "#b08a34")
    mo.stroke(moon, stone.dark, 16)
    mo.fill(moon, rad((198, 142), 296, (0, "#fffef2"), (0.45, "#ffefb4"), (0.8, "#eccb72"), (1, "#c7993c")))
    roll = add(come(t, (0, 76), (60, 4), (END, 0)), t.live(sway(11)))
    ball = Egg(lambda f: View(roll(f), 6, c=M), (R - 4,) * 3, step=keys)
    pits = mo.group()
    for lon, lat, r in ((-46, -22, 12), (30, -34, 8.5), (-58, 14, 8), (48, -6, 11), (-10, -46, 6.5), (56, 30, 7), (-38, 44, 9), (-20, 8, 5)):
        pits.fill(ball.lay(ell(lon, lat, r, r * 0.95), fine=False), "#d3b057", o=62)
        pits.stroke(ball.lay(arc(lon, lat, r, r * 0.95, 20, 170, 3), fine=False), "#fffbe0", 4, o=80)
    if t.enters:
        mo.fill(moon, "#fffef4", o=B(lambda f: 40 * flare(f), 4))
    mo.stroke(moon, lin((120, 70), (400, 370), *stone.line), 7)
    mo.stroke(arc(*M, R - 12, R - 12, 186, 268, 5), "#ffffff", 8, o=85)

    # ---- clouds, one behind another
    def cloud(x, y, k, z, t0, drift, ph):
        size = come(t, (0, 0.0), (t0, 0.0, "out"), (t0 + 14, 1.08), (t0 + 26, 1), (END, 1))
        slide = add(come(t, (0, 0), (t0, 60 if x > 256 else -60, "out"), (t0 + 50, 0), (END, 0)), t.live(sway(drift, 1, ph)))
        g = t.layer("cloud", pivot=(0, 0), d=B(lambda f: (x + z * sin(yaw(f)) + slide(f), y), keys if not t.enters else 4), s=B(lambda f: (100 * k * size(f),) * 2, 4) if t.enters else (100 * k, 100 * k))
        puffs = [ell(-34, 4, 26, 20), ell(-4, -10, 32, 28), ell(32, 2, 27, 21), rrect(-60, 2, 119, 23, 11)]
        g.stroke(puffs, "#6474b8", 13)
        for p in puffs:
            g.fill(p, lin((0, -38), (0, 26), "#ffffff", "#dfe4ff", "#a5b2ea"))
        g.stroke(arc(-6, -10, 22, 19, 200, 280, 3), "#ffffff", 5)
    cloud(140, 100, 0.72, -66, 40, -7, 0.0)
    cloud(394, 158, 1.0, -34, 46, 9, 0.0)
    cloud(104, 306, 1.12, 24, 36, 10, 0.0)

    # ---- the crag: a stone with faces, and the pines at its foot
    rock = Mat(["#141a30", "#2c365a", "#141a30"], ["#6674a6", "#3d4a76", "#1f2745"], "#8c9bd0", "#10152a")
    grow = come(t, (0, 0.0), (1, 0.0, "out"), (13, 1.07), (21, 0.97), (28, 1), (END, 1))
    thump = come(t, (0, 0), (land, 0, "out"), (land + 4, 0.05), (land + 11, -0.02), (land + 18, 0), (END, 0))
    ground(t, 256, 480, 178, o=42).tr["s"] = B(lambda f: (100 * grow(f), 14 * grow(f)), 4) if t.enters else (100, 14)
    stand = pose(t, "crag", None, (256, 492), k=grow, squash=thump, step=3)
    pine = Mat(["#0f1a2c", "#1f3350", "#0f1a2c"], ["#6d9fb6", "#33597a", "#1a2f4e"], "#bfe6f4", "#0d1424")

    def tree(x, y, k, z, t0, side):
        up = come(t, (0, 0.0), (t0, 0.0, "out"), (t0 + 10, 1.16), (t0 + 18, 0.94), (t0 + 26, 1), (END, 1))
        bend = add(come(t, (0, 0), (call, 0), (call + 8, 9 * side), (hush, 7 * side), (hush + 24, 0), (END, 0)), t.live(sway(1.5 * side)))
        n = t.null("spot", stand, pivot=(x, y), d=deep(z))
        g = t.layer("pine", n, pivot=(x, y), r=B(bend, 5 if t.enters else swing()), s=B(lambda f: (100 * k * up(f),) * 2, 3) if t.enters else (100 * k, 100 * k))
        tiers = [join(poly((x - w, y - b_), (x, y - a), (x + w, y - b_), closed=False), arc(x, y - b_, w, w * 0.27, 0, 180, 4)) for a, b_, w in ((66, 8, 38), (92, 38, 30), (116, 66, 21))]
        g.stroke(poly((x, y - 6), (x, y + 8), closed=False), pine.dark, 18)
        g.stroke(tiers, pine.dark, 14)
        for p in tiers:
            g.fill(p, lin((x - 34, 0), (x + 34, 0), "#8fc0d2", "#3f6c8c", "#1a2f4e"))
        for a, b_, w in ((66, 8, 38), (92, 38, 30), (116, 66, 21)):
            g.stroke(arc(x, y - b_ - 3, w * 0.8, w * 0.2, 105, 165, 3), "#d6f1fa", 4, o=75)
    tree(420, 470, 0.86, -70, 20, 1)
    lumps = [(1.0, 0.0), (0.93, 9), (1.06, -6), (0.97, 5), (1.05, -8), (0.94, 6), (1.03, 0), (0.98, -7)]

    def ring_(rx, rz, y):
        return [(rx * k * cos(45 * i + 17 + a), y + (4 * (i % 2) if y > -30 else 0), rz * k * sin(45 * i + 17 + a)) for i, (k, a) in enumerate(lumps)]
    rings = [ring_(112, 78, -48), ring_(170, 112, -8), ring_(192, 122, 22)]
    faces = [rings[0]] + [[a[i], a[(i + 1) % 8], b_[(i + 1) % 8], b_[i]] for a, b_ in zip(rings, rings[1:]) for i in range(8)]
    cl = t.layer("stone", stand)
    solid3(cl, outward(faces, (0, -8, 0)), view, rock, w=16, edge=3.2, step=keys, gain=1.1, level=0.40)

    # ---- the wolf: its far side, its middle and its near side move past each other as it turns
    fur = Mat(["#121728", "#2a3350", "#121728"], ["#8b9ac8", "#55628e", "#323c62"], "#dbe5ff", "#151b32")
    pale = ("#e2ecff", "#b9c9f4", "#8496cc")
    P = (262, 226)
    way = come(t, (0, -128), (leap, -128, "lin"), (land, 0), (END, 0))
    high = come(t, (0, 34), (leap, 34, "out"), (leap + 12, -58, "in"), (land, 0), (END, 0))
    size = come(t, (0, 0.0), (leap, 0.0, "out"), (leap + 12, 0.86), (land, 1), (END, 1))
    squash = add(come(t, (0, 0), (leap, -0.10), (land - 2, -0.08), (land + 4, 0.17), (land + 11, -0.03), (call - 5, 0.05), (call + 1, 0.12, "out"), (call + 7, -0.15), (call + 14, -0.10), (hush, -0.11), (hush + 14, 0.05), (hush + 26, -0.015), (hush + 38, 0), (END, 0)),
                 t.live(lambda f: -0.35 * sway(0.034)(f)))
    lean = come(t, (0, 0.16), (leap, 0.16), (land, -0.08), (land + 9, 0.03), (call - 4, -0.05), (call + 1, 0.05), (call + 9, -0.05), (hush, -0.03), (hush + 14, 0.04), (hush + 30, 0), (END, 0))
    root = pose(t, "wolf", stand, (246, 400), d=lambda f: (way(f), high(f) + 4), k=size, lean=lean, squash=squash, step=3)
    turned = t.null("turned", root, pivot=(246, 400), s=B(lambda f: (100 * (0.80 + 0.22 * cos(yaw(f) + 12)), 100), keys))
    neck_at = add(come(t, (0, 0), (land, 0), (land + 5, 14), (call - 3, 12), (call + 1, 26), (call + 5, 12), (call + 13, 4), (hush, 4), (hush + 14, 14), (hush + 30, 0), (END, 0)), t.live(sway(-3.0)))
    turn = add(come(t, (0, -12), (leap, -14), (land, 4), (land + 6, 16), (call - 3, 12), (call + 1, 26, "go"), (call + 7, -62), (call + 15, -51), (call + 27, -56), (hush, -53), (hush + 16, 13), (hush + 30, -3), (hush + 44, 0), (END, 0)),
               t.live(keyed((0, 0), (22, 0), (44, -7), (78, -7), (104, 4), (140, 4), (166, 0), (END, 0))))
    pace = (Pace((0, 60), (leap, 5), (call - 6, 3), (call + 16, 8), (hush, 3), (hush + 34, 12)) if t.enters else swing())
    wag = add(come(t, (0, 0), (land, 0), (land + 8, 12), (land + 20, -8), (land + 34, 0), (END, 0)), t.live(sway(8)))

    def bush(f):
        """The tail lies on the stone, its tip never quite still; the howl lifts it."""
        up, late_ = howl(f), howl(max(0.0, f - 5))
        s = wag(f)
        return whole(spline((214, 356), (168 - 6 * up, 344 - 10 * up), (118 - 20 * late_ + 0.5 * s, 352 - 56 * late_ - 0.4 * s), (78 + 20 * late_ + 1.2 * s, 388 - 158 * late_ - 1.7 * s, 0), (128 + 26 * late_ + 0.8 * s, 406 - 92 * late_ - 0.4 * s), (198, 398)))
    tl = t.layer("tail", turned, d=deep(-22))
    m = Morph(once(bush), pace)
    tl.paint(m, (fur.dark, 100, 16), lin((90, 330), (200, 410), "#c9d6fb", *fur.fill))

    def torso(f):
        k = inhale(f) + 0.45 * howl(f)
        return whole(spline((226 - 8 * k, 234 - 6 * k), (280 + 6 * k, 226), (318 + 24 * k, 268 - 4 * k), (314 + 16 * k, 332), (304, 396, 0), (178, 396, 0), (162, 352), (178 - 5 * k, 296), (200 - 12 * k, 256 - 4 * k)))

    def neck(f):
        y = neck_at(f)
        return whole(tube(((238, 300), (246, 262 + 0.4 * y), (P[0] - 4, P[1] - 8 + y)), lambda u: lerp(46, 40, u), 5, ends=(0.4, 0.6)))
    fl = t.layer("far leg", turned, d=deep(-40))
    leg2 = spline((284, 300), (320, 300), (330, 350), (348, 388), (344, 398, 0), (300, 398, 0), (296, 350))
    fl.paint(leg2, (fur.dark, 100, 16), lin((280, 300), (330, 396), "#55628e", "#323c62", "#262e4e"))
    b = t.layer("body", turned)
    shapes = [Morph(once(torso), pace), Morph(once(neck), pace)]
    for p in shapes:
        b.stroke(p, fur.dark, 16)
    for p in shapes:
        b.fill(p, lin((180, 220), (320, 400), *fur.fill))
    b.stroke(Morph(lambda f: spline((170, 344), (184 - 5 * inhale(f), 296), (206 - 11 * inhale(f), 256), closed=False), pace), fur.hi, 6, o=90)

    def ruff(f):
        """The pale fur of the breast."""
        k, y = inhale(f) + 0.45 * howl(f), neck_at(f)
        w = 0.35 * wag(f)
        return whole(spline((262, 236 + 0.7 * y), (292, 236 + 0.7 * y), (312 + 22 * k, 268), (310 + 18 * k, 312), (303 + 10 * k + w, 346, 0), (292 + 10 * k, 318), (282 + 6 * k + w, 338, 0), (274 + 6 * k, 306), (260 + 3 * k + w, 320, 0), (258, 286), (243 + w, 292, 0), (250, 258)))
    br = t.layer("breast", turned, d=deep(16))
    br.fill(Morph(once(ruff), pace), lin((250, 236), (300, 340), *pale))
    fr_ = t.layer("near leg", turned, d=deep(26))
    part(fr_, spline((268, 300), (304, 296), (306, 350), (324, 386), (320, 398, 0), (264, 398, 0), (272, 350)), fur, w=6, edge=5)
    nl = t.layer("haunch", turned, d=deep(44))
    part(nl, spline((204, 312), (242, 326), (250, 370), (262, 397, 0), (176, 397, 0), (164, 352)), fur, w=6, edge=6)
    for g, xs in ((fr_, (286, 302)), (nl, (222, 238))):
        for x in xs:
            g.stroke(poly((x, 388), (x + 1, 396), closed=False), fur.dark, 4.5)

    # ---- its head
    tick = 5 if t.enters else 4
    hd = t.null("head", turned, pivot=P, s=(109, 109), d=B(lambda f: (-6 * inhale(f), neck_at(f)), 3 if t.enters else swing()), r=B(turn, 2 if t.enters else 8))
    flick = t.live(lambda f: 15 * max(ring(f, 58, 1, 9, 0.2), 0) * (58 < f < 90))
    back = (lambda f: 24 * max(0, inhale(f)) * (1 if t.enters else 0.2) + 34 * howl(f))
    h0 = t.layer("far ear", hd, d=deep(-24))
    g = h0.group(pivot=(282, 142), r=B(lambda f: -back(f), tick))
    part(g, spline((262, 150, 0), (274, 90, 0), (304, 140, 0), k=0.2), Mat(fur.line, ["#55628e", "#3d486f", "#2a3254"], fur.hi, fur.lo), w=5, edge=4)
    h = t.layer("skull", hd)
    gape = come(t, (0, 0), (call + 2, 0, "out"), (call + 8, 1), (hush - 2, 0.9), (hush + 10, 0), (END, 0))
    open_ = B(lambda f: 100 if gape(f) > 0.15 else 0, 1)
    if t.enters:
        jaw = h.group(pivot=(308, 200), r=B(lambda f: 27 * gape(f), 2))
        jaw.fill(spline((300, 196), (344, 190), (384, 192), (374, 204), (330, 212)), "#7a1f3a")
    else:
        jaw = h
    part(jaw, spline((288, 204), (336, 203), (380, 200, 0), (378, 212), (334, 226), (292, 230)), fur, w=5, edge=0.1, hi=0, lo=0)
    if t.enters:
        jaw.fill(spline((306, 208), (346, 205), (366, 204), (344, 212), (312, 216)), "#ff7d9b", o=open_)
        jaw.fill(poly((360, 203), (366, 192), (371, 202)), "#ffffff", o=open_)
    skull = spline((222, 194), (236, 152), (280, 132), (318, 144), (346, 166), (392, 172), (402, 187), (384, 201), (328, 207), (304, 226), (296, 254, 0), (276, 242), (262, 264, 0), (246, 246), (226, 256, 0), (222, 226))
    part(h, skull, fur, w=7, edge=7)
    h.fill(ell(396, 176, 12, 10), "#0d1120")
    h.fill(ell(392, 172, 4), "#ffffff", o=85)
    if t.enters:
        h.fill(poly((352, 200), (357, 211), (363, 199)), "#ffffff", o=open_)
    # What lies on the near side of the head slides over it.
    near = t.layer("cheek", hd, d=deep(20))
    near.fill(spline((334, 184), (384, 185), (376, 197), (326, 203), (300, 220), (293, 240, 0), (276, 228), (265, 246, 0), (260, 226), (286, 206)), lin((330, 180), (270, 250), *pale))
    near.stroke(spline((300, 152), (318, 150), (334, 160), closed=False), pale[1], 6, o=85)
    shut = (lambda f: max(during(f, call - 8, hush + 12, 5), during(f, 146, 153, 3))) if t.enters else (lambda f: max(during(f, 34, 41, 3), during(f, 112, 119, 3), during(f, 124, 131, 3)))
    gaze(near, 316, 172, 13, "#0d1120", lambda f: 1 - 0.96 * shut(f), (1.5, 0), iris="#ffd23f", ring_="#0d1120", slit=0.72)
    e = t.layer("near ear", hd, d=deep(30))
    g = e.group(pivot=(248, 152), r=B(lambda f: -back(f) - flick(f), tick if t.enters else 3))
    part(g, spline((228, 164, 0), (222, 86, 0), (272, 138, 0), k=0.2), fur, w=6, edge=5)
    g.fill(poly((237, 148), (232, 108), (259, 137), r=3), "#c98ab0", o=80)

    tree(88, 482, 0.94, 60, 14, -1)
    tree(446, 486, 0.70, 74, 25, 1)
    if t.enters:
        for s in (-1, 1):
            dust(t, stand, 246 + 70 * s, 404, land, 0.9, side=s, dur=26)
        # The howl goes up in rings, and stars come out where it has been.
        for i in range(3):
            t0 = call + 9 + 9 * i
            l = t.layer("call", ip=t0, op=t0 + 30, pivot=(0, 0), d=B(lambda f, t0=t0: (330 + 2.2 * (f - t0), 96 - 1.9 * (f - t0)), 3, t0, t0 + 30), s=B(lambda f, t0=t0: (100 * lerp(0.35, 1.25, (f - t0) / 30),) * 2, 3, t0, t0 + 30), r=48,
                        o=B(lambda f, t0=t0: 90 * during(f, t0 + 2, t0 + 24, 6), 3, t0, t0 + 30))
            for w, col in ((13, "#8a7430"), (6, "#fffef2")):
                l.stroke(arc(0, 26, 44, 40, 222, 318, 4), col, w)
    for x, y, t0, s in ((62, 70, call + 14, 34), (452, 66, call + 22, 40), (470, 300, call + 32, 28)) if t.enters else ((62, 70, 20, 32), (452, 66, 78, 38), (470, 300, 128, 28)):
        spark(t, x, y, t0, s, dur=40)
