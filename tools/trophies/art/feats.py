"""Feats for the secret awards: a winged shoe, a cuckoo clock, three sevens, a pair of scales, a cake.

Each of them plays the thing it is given for, once a loop: the shoe runs, the clock strikes, the reels stop.
"""
from space import *  # noqa: F403
from art import trophy
from art.beasts import blinks, eye, on_plane, part, upright
from art.intake import cube


@trophy("sprint", fit=(0.94, (420, 440)), acts=True)
def winged_shoe(t):
    """Here and gone within a minute: it dashes in, skids to a stop on its heel, slaps down, opens its wings and hovers."""
    stop, slap, lift = 20, 44, 60
    yaw = add(come(t, (0, -4), (stop, -8), (slap, -40), (slap + 26, -16), (slap + 48, -27), (END, -26)), t.live(sway(12)))
    pitch = come(t, (0, 6), (slap, 8), (lift + 24, 15), (END, 13))
    keys = Glide([3, *range(8, 86, 7), 94, 106, 122, 142, 162], yaw, 56) if t.enters else swing()
    size = come(t, (0, 0.0), (3, 0.0, "out"), (stop - 4, 0.9), (slap, 1), (END, 1))
    way = come(t, (0, -190), (3, -190, "out"), (stop, 34), (slap, 6), (slap + 16, 0), (END, 0))
    lean = come(t, (0, 9), (8, 9, "io"), (stop, -23), (stop + 14, -20, "in"), (slap, 2), (slap + 7, -3), (slap + 16, 0), (lift + 6, 0, "io"), (lift + 22, -7), (lift + 42, -3), (END, -4))
    rock = t.live(sway(2.0, 1, 0.22))
    hover = add(come(t, (0, 0), (lift, 0, "out"), (lift + 8, 5, "io"), (lift + 26, -46), (lift + 46, -26), (lift + 66, -32), (END, -31)), t.live(sway(8, 1, 0.0)))
    press = come(t, (0, 0), (slap - 2, -0.02, "out"), (slap + 4, 0.10), (slap + 13, -0.04), (lift, 0.0), (lift + 8, 0.07), (lift + 18, -0.05), (lift + 34, 0), (END, 0))
    O = (278, 372)
    g = ground(t, 266, 474, 176, o=42)
    g.tr["s"] = B(lambda f: (100 * size(f) * (1 + hover(f) / 190), 14 * (1 + hover(f) / 190)), 6)
    g.tr["d"] = B(lambda f: (0.9 * way(f), 0), 3) if t.enters else (0, 0)
    if t.enters:
        # What is left of its speed: three streaks and the dust under the heel.
        for i, (y, a, b, w) in enumerate(((268, 34, 250, 12), (338, 10, 210, 16), (404, 44, 230, 10))):
            l = t.layer("streak", ip=2 + i, op=stop + 16, o=B(lambda f, i=i: 70 * during(f, 2 + i, stop + 14, 6), 2))
            l.stroke(poly((a, y), (b, y), closed=False), lin((a, y), (b, y), (0, "#ffffff", 0), (1, "#ffe9c4", 1)), w, trim=(B(lambda f: 100 * smooth((f - stop + 6) / 18), 2), B(lambda f, i=i: 100 * smooth((f - 2 - i) / 9), 2)))
        for i, (f, x) in enumerate(((stop - 2, 150), (stop + 5, 142), (stop + 12, 132))):
            dust(t, None, x, 466, f, 1.6 - 0.2 * i, side=-1, dur=30)
        dust(t, None, 404, 466, slap, 0.95, side=1, dur=26)
        for s_ in (-1, 1):
            dust(t, None, 266 + 90 * s_, 468, lift + 12, 0.9, side=s_, dur=28)
    root = pose(t, "shoe", None, (252, 452), d=lambda f: (way(f), hover(f)), r=add(lean, rock), squash=press, k=size, step=3)

    def view(f):
        return View(yaw(f), pitch(f), c=(262, 372))

    def at(f, x, y, z):
        return view(f).at(x - O[0], y - O[1], z)

    # The upper is as thick as a foot: slices of its side, the outer ones smaller all round but for the sole.
    def slice_(path, z, d):
        kx, ky = 1 - d / 190, 1 - d / 165
        return Morph(lambda f: path.map(lambda x, y, v=view(f): v.at(292 + (x - 292) * kx - O[0], 412 + (y - 412) * ky - O[1], z)), keys)
    W, thick = 45, ((-45, 20), (-27, 6), (0, 0), (27, 6), (45, 20))
    red = enamel("#ea3440")
    white = Mat(["#39445c", "#66748f", "#39445c"], ["#ffffff", "#eef3f9", "#c3cedd"], "#ffffff", "#7a88a3")
    side_ = (lambda p: slice_(p, W, 20))

    # ---- the wings: a fan of feathers in a plane that swings out from the shoe
    opening = come(t, (0, 0.0), (lift - 6, 0.0, "io"), (lift + 12, 1.12), (lift + 26, 0.96), (lift + 40, 1), (END, 1))
    beat = add(come(t, (0, 0), (lift + 6, 0, "io"), (lift + 16, 30), (lift + 27, -22), (lift + 39, 17), (lift + 52, -9), (lift + 68, 3), (lift + 86, 0), (END, 0)), t.live(sway(12, 2, 0.0)))
    wk = late(Glide([*range(lift - 6, lift + 54, 6), lift + 58, lift + 72, 148, 164], lambda f: beat(f) + 70 * (opening(f) - 1), lift + 30), lift - 6) if t.enters else swing(2)

    def wing(name, near, shade):
        l = t.layer(name, root)
        z0, out = (W - 2, 1) if near else (-W + 2, -1)
        rows = ((6, 206, 50, -98, -14), (5, 146, 43, -92, -10), (3, 92, 40, -82, -8))
        for r, (n, long, wide, a0, a1) in enumerate(rows if near else rows[:1]):
            for j in range(n):
                k = j / (n - 1)
                ln = long * (0.52 + 0.48 * k ** 0.8)
                p = Path([(0, 0, -wide * 0.2, -ln * 0.1, wide * 0.2, -ln * 0.1), (wide * 0.48, -ln * 0.6, wide * 0.5, -ln * 0.3, wide * 0.48, -ln * 0.84), (0, -ln, wide * 0.24, -ln, -wide * 0.24, -ln),
                          (-wide * 0.46, -ln * 0.56, -wide * 0.46, -ln * 0.8, -wide * 0.46, -ln * 0.3)])

                def now(f, p=p, k=k, r=r, a0=a0, a1=a1):
                    o = opening(f)
                    a = lerp(lerp(a0 - 12, a1 - 58, k), lerp(a0, a1, k), o) - 0.10 * beat(f) * (1 - k)
                    # The outer feathers follow late.
                    q = 24 * o + beat(f) * (0.75 + 0.35 * k) - 0.35 * r
                    grow, v = 0.62 + 0.38 * o, view(f)
                    c, s, cq, sq = cos(a) * grow, sin(a) * grow, cos(q), sin(q)

                    def to(x, y):
                        x, y = x * c - y * s, x * s + y * c
                        return v.at(174 + x - O[0], 306 + y * cq - O[1], z0 + out * (6 * (2 - r) * 0 + 4 * r - y * sq))
                    return p.map(to)
                m = Morph(now, wk)
                e = m.at(END).pts[2][:2] if hasattr(m, "at") else (100, 120)
                b0 = m.at(END).pts[0][:2]
                cols = [mix(c, GOLD.dark, shade) for c in (("#e8a22e", "#ffd45e", "#fff3a8"), ("#f3b63c", "#ffe68c", "#fffbd0"), ("#ffd45e", "#fff3b0", "#ffffff"))[r]]
                l.paint(m, (GOLD.dark, 100, 12), lin(b0, e, *cols), ("#ffffff", 40 * (1 - shade), 2.4))
        return l
    wing("far wing", False, 0.24)

    # ---- the sole: a real footprint with height; its near edge runs from one end of what is seen to the other
    print_ = []
    for i in range(180):
        a = 2 * i
        c, s = cos(a), sin(a)
        x = 289 + 187 * math.copysign(abs(c) ** 0.8, c)
        print_.append((x, (50 + 9 * smooth((x - 250) / 130) - 4 * smooth((x - 430) / 50)) * math.copysign(abs(s) ** 0.8, s)))

    def edge(f, y, near=True, grow=0.0, n=8):
        """Points of the print's edge at height y, from the left end of what is seen to its right end."""
        pts = [at(f, x + grow * (1 if x > 291 else -1), y - 15 * smooth((x - 392) / 96), z) for x, z in print_]
        lo, hi = min(range(180), key=lambda i: pts[i][0]), max(range(180), key=lambda i: pts[i][0])
        way_ = (hi - lo) % 180
        if near != (pts[(lo + way_ // 2) % 180][1] > (pts[lo][1] + pts[hi][1]) / 2):
            way_ -= 180
        return [pts[round(lo + way_ * i / n) % 180] for i in range(n + 1)]

    def block(y0, y1):
        def now(f):
            top, low = edge(f, y0, False), edge(f, y1, True)[::-1]
            a, b = spline(*top, closed=False), spline(*low, closed=False)
            return join(a, b)
        return Morph(now, keys)
    sole = t.layer("sole", root)
    whole = block(400, 450)
    sole.stroke(whole, white.dark, 15)
    sole.fill(whole, lin((262, 392), (262, 462), "#ffffff", "#eef3f9", "#a9b7cc"))

    # ---- the upper
    up = spline((116, 262, 0), (150, 250), (196, 250), (236, 244), (262, 236, 0), (290, 260), (332, 298), (392, 320), (446, 342), (470, 380), (468, 412, 0), (116, 412, 0), (106, 340), k=0.5)
    cap = spline((404, 412, 0), (392, 372), (408, 326, 0), (446, 342), (470, 380), (468, 412, 0), k=0.5)
    heel = spline((116, 262, 0), (146, 250, 0), (164, 330), (150, 412, 0), (116, 412, 0), (106, 340), k=0.5)
    l = t.layer("upper", root)
    slices = [slice_(up, z, d) for z, d in thick]
    l.stroke(slices, red.dark, 15)
    for i, p in enumerate(slices):
        cols = ("#b81526", "#8d0718", "#6e0412") if i < 2 else ("#ff7a78", "#d92238", "#a31226") if i == 2 else ("#ff9490", "#ea3440", "#b3142a") if i == 3 else ("#ff6f6e", "#f03c48", "#c4162c")
        l.fill(p, lin((180, 240), (330, 430), *cols))
    # The cap over the toes bulges out: its outline is that of all its slices together.
    dots = [(x, y, z, d) for z, d in ((-45, 22), (-34, 10), (-18, 3), (0, 0), (18, 3), (34, 10), (45, 22)) for x, y in cap.flat(4)]

    def bulge(f):
        v = view(f)
        pts = [v.at(292 + (x - 292) * (1 - d / 190) - O[0], 412 + (y - 412) * (1 - d / 165) - O[1], z) for x, y, z, d in dots]
        return spline(*[max(pts, key=lambda p: p[0] * cos(24 * i + 5) + p[1] * sin(24 * i + 5)) for i in range(15)], k=0.42)
    toe = Morph(bulge, keys)
    l.paint(toe, (red.dark, 100, 13), rad((392, 340), 104, "#ffffff", "#f6f9fd", "#cfd9e8", "#8f9db6"))
    l.fill([slice_(heel, z, d) for z, d in thick[3:]], lin((100, 260), (164, 410), "#d92238", "#a31226", "#7d0616"))
    l.stroke(side_(spline((146, 252), (164, 330), (150, 410), closed=False)), red.dark, 6)
    l.stroke(side_(spline((174, 262), (220, 262), (262, 252), closed=False)), "#ffb5b0", 5, o=80)
    for i in range(2):
        l.stroke(side_(spline((282 + i * 36, 398), (326 + i * 30, 384), (366 + i * 24, 350), closed=False)), "#ffd4a1" if i else "#fff4db", 7)
    bolt = side_(poly((248, 300), (196, 362), (234, 362), (214, 406), (292, 338), (250, 338), (274, 300), r=3))
    l.paint(bolt, (GOLD.dark, 100, 13), lin((200, 300), (290, 404), *GOLD.fill[1:6]))
    # The sole's near edge comes up over the leather all the way round.
    band = Morph(lambda f: join(spline(*edge(f, 402), closed=False), spline(*edge(f, 450)[::-1], closed=False)), keys)
    l.stroke(Morph(lambda f: spline(*edge(f, 402), closed=False), keys), white.dark, 11)
    l.fill(band, lin((262, 392), (262, 462), "#ffffff", "#f3f6fb", "#a9b7cc"))
    l.stroke(Morph(lambda f: spline(*edge(f, 427), closed=False), keys), red.fill[1], 9)
    l.stroke(Morph(lambda f: spline(*edge(f, 444), closed=False), keys), "#7a88a3", 4, o=70)
    # The opening, the tongue that stands in it, the laces across the instep.
    mouth = Morph(lambda f: ell(0, 0, 1, 1).map(lambda x, y: at(f, 190 + 56 * x, 250 - 5 * x, 27 * y)), keys)
    l.paint(mouth, (red.dark, 100, 13), lin((136, 244), (254, 262), "#5a0812", "#8d0718", "#b81526"))
    tongue = spline((226, 254, 0), (242, 206), (276, 196), (294, 236), (288, 266, 0))
    for z in (-20, 0, 20):
        l.stroke(slice_(tongue, z, 0), red.dark, 13)
    for z, col in ((-20, "#b81526"), (0, "#d92238"), (20, "#f4515a")):
        l.fill(slice_(tongue, z, 0), lin((232, 196), (290, 262), mix(col, "#ffffff", 0.25), col, mix(col, "#5a0812", 0.3)))
    for i in range(4):
        x, y = 284 + i * 29, 256 + i * 20 - 2 * (i == 3)
        lace = Morph(lambda f, x=x, y=y: spline(at(f, x - 17, y + 30, 38), at(f, x - 5, y + 8, 27), at(f, x + 6, y - 1, 0), at(f, x + 12, y + 6, -24), closed=False), keys)
        l.paint(lace, (white.dark, 100, 18), (lin((262 + 26 * i, 0), (310 + 26 * i, 0), "#dfe7f1", "#ffffff"), 100, 9))

    # The bow: loops and ends that are always a little late.
    drag = add(come(t, (0, 40), (8, 52), (stop + 4, -46), (slap, 24), (slap + 12, -18), (lift + 14, 30), (lift + 30, -14), (lift + 50, 6), (lift + 70, 0), (END, 0)), t.live(sway(6, 1, 0.45)))
    knot = (264, 238)
    bow = t.layer("bow", root, pivot=knot, d=B(lambda f: tuple(a - b for a, b in zip(at(f, 268, 238, 14), knot)), keys))
    for i, (a, ln) in enumerate(((-134, 52), (124, 48))):
        end_ = bow.group(pivot=knot, r=B(lambda f, i=i: drag(f) * (1 + 0.2 * i), 4))
        q = spline(knot, (knot[0] + ln * 0.5 * sin(a) + 5, knot[1] - ln * 0.5 * cos(a) - 6), (knot[0] + ln * sin(a), knot[1] - ln * cos(a)), closed=False)
        end_.stroke(q, white.dark, 17)
        end_.stroke(q, "#ffffff", 8)
    for i, a in enumerate((-64, 58)):
        loop = bow.group(pivot=knot, r=B(lambda f, i=i: (0.55 + 0.1 * i) * drag(f), 4))
        q = leaf(knot[0], knot[1], a, 52, 29)
        loop.stroke(q, white.dark, 19)
        loop.stroke(q, lin((knot[0] - 40, knot[1] - 30), (knot[0] + 40, knot[1]), "#ffffff", "#dfe7f1"), 9.5)
    bow.fill(ell(*knot, 13, 12), white.dark)
    bow.fill(ell(*knot, 8.5, 7.5), "#ffffff")
    wing("near wing", True, 0.0)
    if t.enters:
        spark(t, 430, 336, lift + 40, 42, parent=root, dur=40)
    else:
        spark(t, 430, 336, 20, 38, parent=root, dur=40)
        spark(t, 92, 176, 104, 34, parent=root, dur=40)


def extrude(pts, z0, z1):
    """The faces of a flat convex shape made thick: its front first."""
    a, b = [(x, y, z1) for x, y in pts], [(x, y, z0) for x, y in pts]
    n = len(pts)
    c = (sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n, (z0 + z1) / 2)
    return outward([a, b, *[[a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]] for i in range(n)]], c)


@trophy("midnight", fit=(0.985, (256, 262)), acts=True)
def cuckoo(t):
    """The clock swings in on its nail, the hands run up to twelve, the doors open and the bird comes out on its perch."""
    wood, roof, leafy, blue = enamel("#a8632e"), Mat(["#4a1f0b"] * 2, ["#5a2a10", "#7c3f1b", "#a45a29"], "#d08a50", "#4a1f0b"), enamel("#4cae44"), enamel("#3f8cf0")
    noon, out, call = 58, 70, (86, 104)
    yaw = add(come(t, (0, 74, "out"), (26, -34), (46, -6), (64, -19), (84, -14), (END, -14)), t.live(sway(11)))
    pitch = come(t, (0, 2), (30, 13), (56, 9), (END, 9))
    keys = Glide([*range(0, 42, 6), 41, 46, 52, 58, 64, 72, 84, 98, 116, 138, 160], yaw, 40) if t.enters else swing()
    size = come(t, (0, 0.0, "out"), (18, 0.96), (30, 1.0), (END, 1))
    rock = add(come(t, (0, 11), (14, 9, "io"), (32, -7), (52, 4), (72, -2), (92, 0.8), (112, 0), (END, 0)), t.live(sway(1.1, 2, 0.1)))
    jolt = come(t, (0, 0), (out, 0, "out"), (out + 6, -0.022), (out + 14, 0.018), (out + 24, -0.006), (out + 34, 0), (END, 0))
    O = (256, 206)

    def view(f):
        return View(yaw(f), pitch(f), c=(256, 212))

    def at(f, x, y, z):
        return view(f).at(x - O[0], y - O[1], z)

    def flat(path, z, shown=None):
        """A drawing in an upright plane of the clock, z in front of its middle."""
        now = (lambda f: path.map(lambda x, y, v=view(f): v.at(x - O[0], y - O[1], z)))
        return Morph(frozen(now, shown) if shown else now, keys)

    def solid_(g, faces, mat, **kw):
        moved = [[(x - O[0], y - O[1], z) for x, y, z in f] for f in faces]
        return solid3(g, moved, view, mat, step=keys, **kw)
    root = pose(t, "house", None, (256, 26), r=rock, squash=jolt, k=size)
    D = 50                                             # half as deep as the house is

    # ---- what hangs below: two cones on chains, the pendulum
    beat = add(come(t, (0, -26), (20, 24, "io"), (42, -20, "io"), (64, 17, "io"), (92, -10, "io"), (122, 5, "io"), (150, 0), (END, 0)), t.live(sway(15, 2, 0.0)))
    for s in (-1, 1):
        x = 256 + s * 92
        fall = add(come(t, (0, -40), (30, -40, "out"), (52, 7 + 5 * s), (70, -3), (90, 0), (END, 0)), t.live(sway(5, 1, 0.25 * (1 - s))))
        g = t.layer("weight", root, pivot=(0, 0), d=B(lambda f, x=x, fall=fall: tuple(a + b for a, b in zip(at(f, x, 318, 6), (0, fall(f)))), keys if not t.enters else 4),
                    r=B(lambda f, s=s: -1.6 * rock(max(f - 4, 0)) if t.enters else 0.0, 4) if t.enters else B(sway(2.4, 1, 0.3 + 0.2 * s), swing()))
        for y in range(-24, 50, 13):
            g.stroke(ell(0, y, 4, 7), GOLD.dark, 7)
            g.stroke(ell(0, y, 4, 7), GOLD.fill[1], 2.6)
        part(g, spline((0, 46, 0), (22, 60), (20, 96), (0, 124, 0), (-20, 96), (-22, 60)), wood, w=5, edge=4)
        for r in range(3):
            g.stroke(Path([(-18 + r * 3, 65 + r * 16) * 3, (0, 79 + r * 16, -8, 79 + r * 16, 8, 79 + r * 16), (18 - r * 3, 65 + r * 16) * 3], False), wood.dark, 5, o=80)
    p_ = t.layer("pendulum", root, pivot=(0, 0), d=B(lambda f: at(f, 256, 300, 14), keys), r=B(beat, 3 if t.enters else swing(2)))
    rod = poly((0, 0), (0, 104), closed=False)
    p_.stroke(rod, GOLD.dark, 18)
    p_.stroke(rod, lin((-6, 0), (6, 0), *GOLD.fill[:6]), 7)
    part(p_, leaf(0, 146, 0, 62, 44), GOLD, w=6, edge=5)
    for q in (3, 0):
        p_.stroke(ell(q, 116, 27), GOLD.dark, 15)
    p_.fill(ell(3, 116, 27), GOLD.lo)
    body(p_, ell(0, 116, 27), GOLD, w=6, edge=4)

    # ---- the house: its sides, its front with the gable
    h = t.layer("walls", root)
    front = [(115, 334), (124, 158), (256, 46), (388, 158), (397, 334)]
    out_line = Morph(lambda f: hull([[(x - O[0], y - O[1], z) for x, y in front] for z in (-D, D)], view(f), 18), keys)
    h.stroke(out_line, wood.dark, 15)
    for s in (-1, 1):
        show = (lambda f, s=s: s * yaw(f) < 0)
        if not any(show(f) for f in range(END + 1)):
            continue
        a, b = (front[3], front[4]) if s > 0 else (front[1], front[0])
        q = Morph(frozen(lambda f, a=a, b=b: poly(at(f, *a, D), at(f, *a, -D), at(f, *b, -D), at(f, *b, D)), show), keys)
        w = h.group(o=B(lambda f, show=show: 100 if show(f) else 0, 1) if t.enters else 100)
        w.paint(q, lin((256 + s * 120, 160), (256 + s * 150, 320), *(("#7b431c", "#5b2f12", "#40200b") if s > 0 else ("#b87539", "#8f5425", "#6b3a16"))))
        for y in (210, 262):
            w.stroke(Morph(frozen(lambda f, a=a, y=y, s=s: poly(at(f, 256 + s * (132 + 8 * (y - 158) / 164), y, D), at(f, 256 + s * (132 + 8 * (y - 158) / 164), y, -D), closed=False), show), keys), "#2f1606", 4, o=60)
    face = flat(poly(*front, r=3), D)
    h.paint(face, lin((140, 70), (380, 320), "#dc9a58", "#b8713a", "#8f5023"), ("#f3bd80", 85, 3.4))
    for x in (160, 196, 316, 352):
        h.stroke(flat(poly((x, 166), (x + (x - 256) * 0.05, 312), closed=False), D), wood.dark, 4.5, o=50)
    for s in (-1, 1):
        x = 256 + s * 103
        h.stroke(flat(spline((x, 288), (x - s * 9, 256), (x, 220), closed=False), D), "#65402a", 6)
        for j in range(3):
            h.fill(flat(leaf(x - s * 4, 280 - 18 * j, 44 * (-1) ** j, 24, 12), D + 2), "#a7c753")
        h.stroke(flat(star(x, 210, 21, 11, 6, round_out=4), D + 3), wood.dark, 7, o=60)
        h.fill(flat(star(x, 210, 21, 11, 6, round_out=4), D + 6), "#fff4cd")
        h.fill(flat(ell(x, 210, 9), D + 8), "#ff493c")
    # The doorway: a dark room behind the front.
    arch = join(arc(256, 126, 38, 38, 180, 360, 5), poly((294, 170), (218, 170), closed=False))
    gate = flat(arch, D)
    h.paint(gate, (roof.dark, 100, 13), "#160903")
    room = t.layer("room", root).clip(gate)
    room.fill(flat(arch.move(0, 4), -D + 20), lin((220, 90), (290, 170), "#2a1208", "#4a2812", "#7a4420"))

    # ---- the dial: a thick gold plate, the hours, the hands above it
    dial = t.layer("dial", root)
    c = (256, 249)
    for z in (D + 2, D + 9, D + 16):
        dial.stroke(flat(ell(*c, 66), z), GOLD.dark, 15)
    dial.fill([flat(ell(*c, 66), z) for z in (D + 2, D + 9)], lin((186, 200), (326, 300), GOLD.lo, "#8f4706"))
    rim = flat(ell(*c, 66), D + 16)
    dial.paint(rim, lin((190, 190), (322, 306), *GOLD.fill), (GOLD.hi, 90, 3.5))
    dial.paint(flat(ell(*c, 52), D + 14), lin((210, 200), (300, 300), "#fffdf4", "#fbeccb", "#e6c893"), (GOLD.dark, 100, 5))
    marks = [[], []]
    for i in range(12):
        big = i % 3 == 0
        marks[big].append(flat(poly((c[0] + (35 if big else 41) * sin(30 * i), c[1] - (35 if big else 41) * cos(30 * i)), (c[0] + 45 * sin(30 * i), c[1] - 45 * cos(30 * i)), closed=False), D + 14))
    dial.stroke(marks[0], "#5a2c10", 4)
    dial.stroke(marks[1], "#5a2c10", 7)
    minute = come(t, (0, -330), (14, -330, "io"), (noon - 8, 4), (noon, 0), (END, 0))
    hour = come(t, (0, -27.5), (14, -27.5, "io"), (noon - 8, 0.4), (noon, 0), (END, 0))
    hk = Glide([*keys, *range(14, noon, 4)], yaw, 40) if t.enters else keys
    for turn_, long, w, z in ((hour, 28, 9, D + 18), (minute, 44, 6.5, D + 23)):
        hand = [poly((c[0] - 1.6, c[1] + 9), (c[0] + 1.6, c[1] + 9), (c[0] + 2.4, c[1] - long + 6), (c[0] + w, c[1] - long + 7), (c[0], c[1] - long - 10), (c[0] - w, c[1] - long + 7), (c[0] - 2.4, c[1] - long + 6))]

        def now(f, p=hand[0], turn_=turn_, z=z):
            return p.rot(turn_(f), c).map(lambda x, y, v=view(f): v.at(x - O[0], y - O[1], z))
        m = Morph(now, hk)
        dial.paint(m, ("#2a1208", 100, 4), "#4a2210")
    dial.fill(flat(ell(*c, 8), D + 24), "#2a1208")
    dial.fill(flat(ell(c[0] - 2, c[1] - 2, 3), D + 25), GOLD.hi)

    # ---- the sill and the two slopes of the roof, thick boards that stand out
    s_ = t.layer("sill", root)
    solid_(s_, box(92, 326, -D - 10, 420, 350, D + 14), roof, edge=3.5, gain=1.2, level=0.52)
    rf = t.layer("roof", root)
    for s in (-1, 1):
        def side(x):
            return 256 + s * (x - 256)
        slab = [(side(256), 20), (side(434), 166), (side(411), 194), (side(256), 67)]
        solid_(rf, extrude(slab, -D - 14, D + 30), roof, edge=3.5, gain=1.2, level=0.52)
        for k in (0.24, 0.46, 0.68, 0.88):
            x, y = 256 + s * 166 * k, 42 + 137 * k
            rf.stroke(flat(poly((x + s * 9, y - 18), (x - s * 9, y + 14), closed=False), D + 30), roof.dark, 4.5, o=65)
        top = (lambda f, s=s: view(f).turn(s * 146, -178, 0)[2] > 0)
        for k in (0.33, 0.66):
            x, y = 256 + s * 178 * k, 20 + 146 * k
            rf.stroke(Morph(frozen(lambda f, x=x, y=y: poly(at(f, x, y, D + 30), at(f, x, y, -D - 14), closed=False), top), keys), roof.dark, 4, o=B(lambda f, top=top: 55 if top(f) else 0, 1))
    # Holly on the ridge.
    shake = come(t, (0, 0), (8, 12), (30, -14), (48, 9), (out + 6, -8), (out + 16, 7), (out + 28, -3), (out + 42, 0), (END, 0))
    top_ = (lambda f: at(f, 256, 46, D + 38))
    gr = t.layer("holly", root, d=B(lambda f: tuple(a - b for a, b in zip(top_(f), (256, 46))), keys))
    for s in (-1, 1):
        for j, (a, x, y) in enumerate(((s * 64, 256 + s * 22, 48), (s * 108, 256 + s * 20, 62))):
            lf = gr.group(pivot=(x, y), r=B(add(lambda f, j=j, s=s: shake(f) * (0.8 + 0.4 * j), t.live(sway(2.6, 1, 0.2 * j + 0.1 * s))), 4))
            q = leaf(x, y, a, 62, 37)
            part(lf, q, leafy, w=5, edge=4, skirt=13)
            m0, m1 = q.pts[0][:2], q.pts[1][:2]
            lf.stroke(poly((lerp(m0[0], m1[0], 0.15), lerp(m0[1], m1[1], 0.15)), (lerp(m0[0], m1[0], 0.8), lerp(m0[1], m1[1], 0.8)), closed=False), leafy.dark, 4, o=70)
    for x, y in ((245, 40), (268, 42), (256, 58)):
        part(gr, ell(x, y, 12), enamel("#e8313d"), w=4, edge=0.1, hi=0, lo=0, skirt=11)
        gr.fill(ell(x - 4, y - 4, 3.4), "#ffffff", o=85)

    # ---- the doors, on hinges
    swing_ = come(t, (0, 0), (out - 6, 0, "out"), (out + 6, 138), (out + 16, 106), (out + 26, 122), (out + 38, 116), (END, 116))
    dk = Glide([*keys, *range(out - 6, out + 28, 4)], yaw, 40) if t.enters else keys
    for s in (-1, 1):
        d_ = t.layer("door", root)
        half = join(arc(256, 126, 38, 38, 270, 360, 3), poly((294, 170), (256, 170), closed=False))
        half = half if s > 0 else half.mirror(256)

        def now(f, half=half, s=s):
            q = swing_(f)
            return half.map(lambda x, y, v=view(f): v.at(s * (38 - (38 - s * (x - 256)) * cos(q)), y - O[1], D + 2 + (38 - s * (x - 256)) * sin(q)))
        m = Morph(now, dk)
        d_.paint(m, (roof.dark, 100, 12), "#8f4d26", ("#d99a66", 80, 3))

    # ---- the bird on its perch
    ahead = come(t, (0, 0.0), (out + 2, 0.0, "out"), (out + 14, 1.16), (out + 24, 0.93), (out + 34, 1), (END, 1))
    ready = B(lambda f: 100 if f >= out else 0, 1) if t.enters else 100
    Z = (lambda f: -20 + (D + 58) * ahead(f))
    pk = late(Glide([*keys, *range(out, out + 36, 5)], yaw, 40), out) if t.enters else keys
    perch = t.layer("perch", root, o=ready)
    plank = Morph(lambda f: poly(at(f, 240, 172, D), at(f, 272, 172, D), at(f, 272, 172, max(Z(f) + 24, D + 1)), at(f, 240, 172, max(Z(f) + 24, D + 1))), pk)
    edge = Morph(lambda f: poly(at(f, 240, 172, max(Z(f) + 24, D + 1)), at(f, 272, 172, max(Z(f) + 24, D + 1)), at(f, 272, 181, max(Z(f) + 24, D + 1)), at(f, 240, 181, max(Z(f) + 24, D + 1))), pk)
    perch.stroke([plank, edge], roof.dark, 11)
    perch.fill(plank, "#c98a4e")
    perch.fill(edge, "#8f4d26")
    cry = (lambda f: max((during(f, a, a + 12, 4) for a in call))) if t.enters else (lambda f: during(f, 112, 124, 4))
    glance = add(come(t, (0, 0), (120, 0), (128, 20), (140, 20), (150, 0), (END, 0)), t.live(keyed((0, 0), (28, 0), (38, -30), (62, -30), (74, 26), (98, 26), (108, 0), (END, 0))))
    bob = add(come(t, (0, 0), (END, 0)), t.live(sway(0.03, 3)))
    hop = (lambda f: -5 * cry(f))
    bird = pose(t, "cuckoo", root, (256, 180), d=lambda f: (at(f, 256, 172, Z(f))[0] - 256, at(f, 256, 172, Z(f))[1] - 176 + hop(f)), squash=lambda f: bob(f) - 0.05 * cry(f) + (0.10 * settle(f, out + 14, 1, 14, 0.12) * smooth((f - out - 10) / 4) if t.enters else 0),
                r=lambda f: 0.12 * glance(f) - 0.7 * rock(f), k=lambda f: 0.80 + 0.13 * ahead(f), step=3)
    b = t.layer("bird", bird, o=ready)
    b.tr["pivot"] = (0, 0)
    head = (lambda f: glance(f) + 0.7 * yaw(f))
    turn_k = 3 if t.enters else Glide([*swing(), 28, 38, 62, 74, 98, 108], yaw)
    for a in (-30, 30, 0):
        part(b, leaf(256, 102, a, 27, 12), blue, w=3, edge=0.1, hi=0, lo=0, skirt=11)
    flap = (lambda f: 34 * cry(f) * (0.8 + 0.4 * math.sin(f * 0.9)) + (26 * during(f, out + 2, out + 22, 6) if t.enters else 0))
    for s in (-1, 1):
        w_ = b.group(pivot=(256 + s * 36, 134), r=B(lambda f, s=s: s * (-6 - flap(f)), 3))
        part(w_, spline((256 + s * 32, 122), (256 + s * 62, 136), (256 + s * 68, 162, 0), (256 + s * 40, 162)), blue, w=5, edge=4, skirt=12)
    bd = spline((256, 92), (292, 106), (300, 140), (284, 170), (256, 180), (228, 170), (212, 140), (220, 106))
    part(b, bd, blue, w=6, edge=6)
    turned = (lambda k: B(lambda f: (k * sin(head(f)), 0), turn_k))
    b.group(d=turned(20)).fill(spline((256, 136), (280, 144), (275, 167), (256, 173), (237, 167), (232, 144)), "#fff3d6")
    eyes = b.group(d=turned(30))
    for s in (-1, 1):
        eye(eyes, 256 + s * 18, 121, 9.5, blinks(*((out + 44, 158) if t.enters else (18, 86, 150))))
    amber = enamel("#ffa21f")
    mouth = b.group(d=turned(40))
    jaw = mouth.group(pivot=(256, 136), d=B(lambda f: (0, 13 * cry(f)), 2), s=B(lambda f: (100, 100 + 20 * cry(f)), 2))
    part(jaw, poly((247, 138), (265, 138), (256, 150), r=2), amber, w=4, edge=0.1, hi=0, lo=0, skirt=10)
    throat = mouth.group(pivot=(256, 137), s=B(lambda f: (100 * min(1, 3 * cry(f)), 100 * cry(f)), 2))
    throat.stroke(ell(256, 145, 9, 11), "#7a1020", 7)
    throat.fill(ell(256, 145, 9, 11), "#ff5a6a")
    beak = mouth.group(pivot=(256, 130), d=B(lambda f: (0, -2.5 * cry(f)), 2))
    part(beak, poly((243, 131), (269, 131), (256, 149), r=2.5), amber, w=4, edge=0.1, hi=0, lo=0, skirt=11)

    def note(g):
        p = [ell(-7, 14, 11, 8, -20), poly((2, 13), (2, -19), (17, -14), (17, -6), (6, -10), (6, 13), r=1)]
        g.stroke(p, "#5a2c08", 12)
        g.fill(p, "#ffe08a")
    for pts, t0 in ((((176, 150), (128, 124), (92, 96), (66, 58)), call[0] + 4), (((336, 148), (386, 122), (420, 92), (450, 56)), call[1] + 4)) if t.enters else ((((336, 148), (386, 122), (420, 92), (450, 56)), 116),):
        mote(t, list(pts), t0, t0 + 50, parent=root, shape=note)
    if t.enters:
        spark(t, 212, 208, noon - 4, 42, parent=root, dur=36)
    else:
        spark(t, 212, 208, 46, 36, parent=root, dur=40)


def raised(g, path, mat, z0, z1, yaw, c, step, n=4, w=14):
    """A flat shape with thickness that stands out of an upright plane, from z0 to z1. Returns the group of its face."""
    zs = [lerp(z0, z1, q / (n - 1)) for q in range(n)]
    for z in zs:
        on_plane(g, yaw, c, z, step).stroke(path, mat.dark, w)
    for q, z in enumerate(zs[:-1]):
        on_plane(g, yaw, c, z, step).fill(path, mat.side[min(q, 1)])
    return on_plane(g, yaw, c, z1, step)


@trophy("jackpot", fit=(1.0, (256, 492)), acts=True)
def slot_machine(t):
    """The one-armed bandit lands so hard that its arm drops by itself: the reels run, stop on 7-7-7, and it pays."""
    red, c, D, foot = enamel("#d8263a"), (246, 270), 66, 452
    land, start, stops, pay = 25, 28, (56, 67, 80), 84
    yaw = add(come(t, (0, -82, "go"), (land + 6, -8), (land + 22, -19), (land + 44, -16), (END, -16)), t.live(sway(9)))
    up = come(t, (0, -10, "out"), (13, -44, "in"), (land, 0), (END, 0))
    size = come(t, (0, 0.0, "out"), (14, 0.86), (land, 1), (END, 1))

    def hit(f, a, amp, period=15):
        return amp * settle(f, a, 1, period, 0.13) * smooth((f - a) / 3) if t.enters else 0.0
    win = come(t, (0, 0), (stops[2], 0), (stops[2] + 8, 1), (128, 0.6), (160, 0), (END, 0))
    step = grid(t, yaw, 48) if t.enters else swing()
    s = Turned(yaw, cx=c[0], step=step)
    shadow_of(t, 468, 206, cx=c[0], height=lambda f: 1.5 * up(f) - 150 * (1 - size(f)))
    root = pose(t, "machine", pivot=(c[0], foot + 16), d=lambda f: (0, up(f)), k=size,
                squash=lambda f: hit(f, land, 0.075) + sum(hit(f, q, 0.018, 12) for q in stops) + 0.012 * math.sin(f * 0.5) * win(f)) if t.enters else t.null("machine", pivot=(c[0], foot + 16))
    a, b_ = upright(yaw, c, D, step)
    face = t.null("front", t.null("front slope", root, **a), **b_)

    def X(v):
        return c[0] + v

    # ---- the foot and the body of it: an arch drawn out in depth
    l = t.layer("body", root)
    k = cos(PITCH)
    lowest = [((foot - 34 - c[1]) / k, (foot - c[1]) / k)][0]
    solid3(l, box(-172, lowest[0], -D - 14, 172, lowest[1], D + 14), s.view(c[1]), GOLD, w=16, edge=2.4, step=step, gain=1.5, level=0.3, gloss_=0.45)
    arch = spline((-150, 204), (-144, 140), (-104, 96), (0, 82), (104, 96), (144, 140), (150, 204), closed=False)
    line = [(-150, foot - 34), *arch.flat(3), (150, foot - 34)]
    sides = [[(x0, (y0 - c[1]) / k, D), (x1, (y1 - c[1]) / k, D), (x1, (y1 - c[1]) / k, -D), (x0, (y0 - c[1]) / k, -D)] for (x0, y0), (x1, y1) in zip(line, line[1:])]
    sides = outward(sides)
    around = Morph(lambda f: hull(sides, s.view(c[1])(f), 36), step)
    l.paint(around, (red.dark, 100, 16), red.fill[2])
    l.paint(around, lin((X(60), 84), (X(206), 236), "#ff8a80", "#f04a56", "#d8263a", "#b4152c"),
           lin((0, 230), (0, foot - 20), (0, red.lo, 0), (1, red.lo, 0.45)))
    # A panel in the side, with its rivets.
    wall = l.group(o=B(lambda f: 100 if yaw(f) < -1 else 0, 1))
    wall = on_plane(wall, lambda f: yaw(f) + 90, c, 150, step)
    q = rrect(X(-42), 214, 84, 178, 16)
    wall.paint(q, (red.dark, 90, 7), lin((X(-42), 214), (X(42), 392), "#8d1024", "#b51a30", "#8d1024"))
    wall.stroke(q.inset(9), red.fill[0], 4, o=60)
    for x in (-28, 28):
        for y in (230, 376):
            wall.fill(ell(X(x), y, 6, 5), GOLD.fill[4])

    # ---- the front, drawn flat on its plane
    b = t.layer("case", face)
    case = join(Path([(X(-150), foot - 34) * 3], False), arch.move(c[0]), Path([(X(150), foot - 34) * 3], False))
    body(b, case, red, w=7, edge=7)
    trim = join(Path([(X(-130), 306) * 3], False), spline((X(-130), 212), (X(-125), 154), (X(-91), 116), (X(0), 104), (X(91), 116), (X(125), 154), (X(130), 212), closed=False), Path([(X(130), 306) * 3], False), closed=False)
    b.stroke(trim, GOLD.dark, 24)
    b.stroke(trim, lin((X(-130), 100), (X(130), 300), *GOLD.fill), 13)
    pts = trim.flat(9)
    spots = [pts[round((n + 0.5) * (len(pts) - 1) / 13)] for n in range(13)]
    b.fill([ell(*q, 10.5) for q in spots], GOLD.dark)
    for n, q in enumerate(spots):
        def bright(f, n=n):
            # Two lights go round and round, slowly; while the reels run they chase each other.
            calm_ = 0.34 + 0.66 * clamp(math.cos(TAU * (2 * n / 13 - 2 * f / END))) ** 1.5
            chase = clamp(math.cos(TAU * (3 * n / 13 - f / 18))) ** 1.2
            return lerp(calm_, chase, during(f, start, 150, 14) if t.enters else 0.0)
        b.fill(ell(*q, 7.2), B(lambda f, bright=bright: mix("#b06a10", "#fffde0", bright(f)), 3 if t.enters else 6))
    for n in range(3):
        x, on = X(58 * (n - 1)), stops[n]
        p = star(x, 142, 21, 11.5, round_out=3)
        b.stroke(p, "#8d1024", 10)
        b.fill(p, "#6e0f1f")
        g = b.group(pivot=(x, 142), s=B(lambda f, on=on: (100 * come(t, (0, 0.0), (on, 0.0, "out"), (on + 6, 1.35), (on + 14, 0.93), (on + 22, 1), (END, 1))(f),) * 2, 2))
        g.paint(p, ("#9e203e", 100, 8), lin((x, 121), (x, 160), "#ffffd6", "#ffbf05", "#ff8728"))

    glass = rrect(X(-126), 176, 252, 128, 18)
    b.stroke(glass, GOLD.dark, 28)
    b.stroke(glass, lin((X(-126), 176), (X(126), 304), *GOLD.fill), 16)
    b.stroke(rrect(X(-133), 169, 266, 142, 24), GOLD.hi, 2.6, o=75)
    b.fill(glass, "#1d1426")
    STEP = 118.0

    def seven(g, x, y):
        p = text("7", FONT, 106, x + 37, y, 0)
        g.stroke([q.move(3, 4) for q in p], "#3a0610", 13, o=60)
        g.paint(p, ("#7a0f1c", 100, 13), lin((x, y - 40), (x + 70, y + 40), "#ff8a86", "#f0303c", "#b0142a"))

    def cherry(g, x, y):
        g.stroke(spline((x + 23, y + 14), (x + 33, y - 18), (x + 53, y - 34), closed=False), "#2f7d2a", 6)
        g.stroke(spline((x + 51, y + 18), (x + 53, y - 10), (x + 53, y - 34), closed=False), "#2f7d2a", 6)
        for dx, dy in ((23, 22), (52, 26)):
            part(g, ell(x + dx, y + dy, 15), red, w=4, edge=0.1, hi=0, lo=0, skirt=10)
            g.fill(ell(x + dx - 5, y + dy - 6, 4), "#ffffff", o=85)

    def coin(g, x, y):
        part(g, ell(x + 37, y, 30), GOLD, w=5, edge=0.1, hi=0, lo=0, skirt=11)
        g.fill(star(x + 37, y, 18, 8, 5, round_out=2), GOLD.dark)

    def block(g, x, y):
        cube(g, x + 37, y + 3, 28, enamel("#2f8cff"), w=7)
    for n, stop in enumerate(stops):
        x, y = X(-118 + 81 * n), 240
        cell = rrect(x, 180, 74, 120, 8)
        r_ = t.layer("reel", face)
        r_.clip(cell)
        r_.fill(cell, lin((0, 180), (0, 300), "#9aa7bd", "#ffffff", "#ffffff", "#9aa7bd"))
        if t.enters:
            r_.fill(cell, "#ffdc4a", o=B(lambda f, stop=stop: 90 * clamp(settle(f, stop, 1, 60, 0.10)) * smooth((f - stop) / 2) * (f >= stop), 2))
            # The strip is seen as it starts and as it stops; in between there is a blur, and there it moves on.
            b0 = start + 2 * n
            go = keyed((0, 0), (b0, 0), (b0 + 3, -0.10, "in"), (b0 + 11, 1.0, "hold"), (stop - 12, 2.0, "out"), (stop, 4.09), (stop + 5, 3.96), (stop + 10, 4), (END, 4))
            strip = r_.group(d=B(lambda f, go=go: (0, go(f) * STEP), 1))
            for m, draw in enumerate(((coin, cherry, block)[n], (cherry, block, coin)[n], (block, coin, cherry)[n], (cherry, coin, block)[n], seven)):
                draw(strip, x, y - STEP * m)
            smear = r_.group(o=B(lambda f, b0=b0, stop=stop: 100 * smooth((f - b0 - 6) / 5) * (1 - smooth((f - stop + 12) / 6)), 1))
            smear.fill(cell, lin((x, 0), (x + 74, 0), "#f1f4fa", "#ffd9d4", "#f58a86", "#f0545c", "#ffb45e", "#ffe7b0", "#f1f4fa"))
            bands = smear.group(d=B(lambda f, b0=b0: (0, 17 * max(f - b0, 0)), 1))
            span = 17 * (stop - b0) + 124
            bands.fill([rrect(x + 3, 296 - 62 * q - 30, 68, 30, 12) for q in range(int(span / 62) + 1)], "#ffffff", o=34)
            bands.fill([rrect(x + 15, 266 - 124 * q - 30, 44, 26, 12) for q in range(int(span / 124) + 1)], "#d81f36", o=30)
        else:
            seven(r_, x, y)
        r_.fill(cell, lin((0, 180), (0, 300), (0, "#1d1426", 0.62), (0.26, "#1d1426", 0), (0.74, "#1d1426", 0), (1, "#1d1426", 0.62)))
    over = t.layer("over", face)
    for n in range(3):
        over.stroke(rrect(X(-118 + 81 * n), 180, 74, 120, 8), "#1d1426", 7)
    over.fill(poly((X(-116), 180), (X(-52), 180), (X(-94), 300), (X(-116), 300)), "#ffffff", o=16)
    if not t.enters:
        shine(over, glass, glass.bbox(), 108, 146, 0.55)
    part(over, rrect(X(-88), 322, 66, 17, 8), SILVER, w=5, edge=3, ang=80)
    part(over, ell(X(58), 330, 14, 10), enamel("#ffb52e"), w=5, edge=3)

    # ---- what stands out of the front: the tray and the sign
    l = t.layer("tray", root)
    g = raised(l, rrect(X(-106), 354, 212, 58, 18), GOLD, D, D + 22, yaw, c, step)
    part(g, rrect(X(-106), 354, 212, 58, 18), GOLD, w=6, edge=5, skirt=1)
    g.paint(rrect(X(-88), 366, 176, 34, 12), (GOLD.line[1], 100, 5), lin((0, 366), (0, 400), "#1d0a0e", "#4a1420"))
    for xs, y in (((-32, 32), 385), ((-60, 0, 60), 393)):
        qs = [ell(X(x), y, 23, 8) for x in xs]
        g.paint(qs, (GOLD.dark, 100, 9), lin((X(-80), 378), (X(80), 398), *GOLD.fill))
    g.stroke(poly((X(-86), 402), (X(86), 402), closed=False), GOLD.hi, 3, o=80)
    beat = B(lambda f: (100 * (1 + 0.07 * win(f) * (0.5 + 0.5 * math.sin(f * 0.42 - 1)) + hit(f, land, 0.05)),) * 2, 3) if t.enters else (100, 100)
    l = t.layer("sign", root, pivot=(c[0], 96), s=beat)
    q = rrect(X(-98), 40, 196, 62, 24)
    g = raised(l, q, GOLD, D - 20, D + 18, yaw, c, step)
    part(g, q, GOLD, w=7, edge=6, skirt=1)
    g.fill(text("JACKPOT", FONT, 33, X(-1), 71, -1, 0.92), "#7a1020")

    # ---- the arm, on its axle in the side; it comes down towards us
    l = t.layer("arm", root)
    angle = come(t, (0, 0), (land - 3, 0, "in"), (land + 8, 118, "out"), (land + 12, 112, "in"), (land + 22, -12), (land + 30, 6), (land + 38, 0), (END, 0))
    axle = (184, 268)

    def tip(f, r=1.0):
        a = angle(f) + 3 * math.sin(TAU * f / END) * (0 if t.enters else 0)
        return s.xyz(f, axle[0], axle[1] - 116 * r * cos(a), 116 * r * sin(a))
    fine = Glide([*range(0, 72, 2), *step], yaw, 60) if t.enters else step
    p = Morph(lambda f: Path([s.xyz(f, 152, 268, 0) * 3, s.xyz(f, axle[0], 268, 0) * 3], False), step)
    l.paint(p, (SILVER.dark, 100, 46), (lin((0, 250), (0, 288), *SILVER.fill), 100, 30))
    rod = Morph(lambda f: Path([s.xyz(f, *axle, 0) * 3, tip(f) * 3], False), fine)
    l.paint(rod, (SILVER.dark, 100, 27), (lin((X(168), 0), (X(188), 0), *SILVER.fill[:6]), 100, 13))
    g = l.group(d=B(lambda f: s.xyz(f, *axle, 0), step))
    g.paint(ell(0, 0, 20), (SILVER.dark, 100, 13), lin((-14, -16), (14, 16), *SILVER.fill[:6]))
    g.fill(ell(0, 0, 7), SILVER.line[1])
    knob = l.group(d=B(tip, fine), s=B(lambda f: (100 * (1 + 0.14 * max(sin(angle(f)), 0)),) * 2, fine))
    part(knob, ell(0, 0, 29), red, w=6, edge=5)
    knob.fill(ell(-9, -11, 9, 6, -30), "#ffffff", o=90)

    # ---- the winnings: each coin flies out of the tray and stays where it falls, on the same floor as the machine
    floor = foot + 1
    lying = [(-138, 112, 0), (-84, 96, 0), (-26, 100, 0), (34, 96, 0), (92, 100, 0), (142, 108, 0), (-112, 122, 0), (-52, 126, 0), (6, 128, 0), (66, 126, 0), (118, 126, 0),
             (-62, 112, 1), (0, 114, 1), (58, 112, 1), (-28, 116, 2), (30, 116, 2)]
    lying.sort(key=lambda q: (q[2], q[1]))
    heap = t.layer("coins")
    flying = []
    for n, (x, z, level) in enumerate(lying):
        down = pay + 18 + 2.1 * n
        rest = (lambda f, x=x, z=z, y=floor - 9 * level + 1.5 * math.cos(5 * n): s.xyz(f, x, y, z))
        x0, y0 = rest(END)
        g = heap.group(d=B(lambda f, rest=rest, x0=x0, y0=y0: (rest(f)[0] - x0, rest(f)[1] - y0), 9 if t.enters else step),
                       o=B(lambda f, down=down: 100 if f >= math.ceil(down) else 0, 1) if t.enters else 100)
        g = g.group(pivot=(x0, y0), r=(-5, 3, 6, -3, 0)[n % 5],
                    s=B(lambda f, down=down: (100 * (1 + hit(f, down, 0.12, 10)), 100 * (1 - hit(f, down, 0.3, 10))), 2) if t.enters else (100, 100))
        q = ell(x0, y0, 25, 8.5)
        g.stroke([q, q.move(0, 6)], GOLD.dark, 9)
        g.fill([q.move(0, 6), q.move(0, 3)], lin((x0 - 25, 0), (x0 + 25, 0), *GOLD.side))
        g.paint(q, lin((x0 - 22, y0 - 8), (x0 + 22, y0 + 8), *GOLD.fill[:6]))
        g.stroke(ell(x0, y0, 15.5, 4.8), GOLD.line[1], 2.6)
        flying.append((n, x, x0, y0, down))
    if t.enters:
        for n, x, x0, y0, down in flying:
            a, z = math.floor(down - 18), math.ceil(down)

            def fall(f, a=a, z=z, x=x, x0=x0, y0=y0, n=n):
                k = clamp((f - a) / (z - a))
                p = s.xyz(a, x * 0.5, 384, D + 24)
                return lerp(p[0], x0, k), lerp(p[1], y0, k) - (52 + 15 * (n % 4)) * 4 * k * (1 - k)
            coins(20)(t.layer("pay", pivot=(0, 0), ip=a, op=z, d=B(fall, 2, a, z),
                              s=B(lambda f, a=a: (lambda k: (100 * k, 100 * k * max(abs(math.cos((f - a) * 0.40 + 0.5)), 0.3)))(lerp(0.5, 1.1, smooth((f - a) / 10))), 2, a, z)), n)
        for n, x in enumerate((-81, 0, 81)):
            spark(t, X(x) + 14, 206, stops[2] + 3 + 4 * n, 42, 34, parent=face)
        spark(t, X(84), 56, 132, 34, parent=face, dur=36)
    else:
        spark(t, X(-84), 54, 26, 34, parent=face, dur=40)
        spark(t, X(66), 440, 78, 34, parent=face, dur=40)
        spark(t, X(-134), 300, 150, 28, parent=face, dur=28)


def weighed(blows, period=46, damp=0.17, still=(134, 172)):
    """The beam of a pair of scales: blows are (frame, by how much its point of rest moves, push). It swings
    about the point of rest, less and less, and has come to it by the end."""
    w, v, a, rest, out = TAU / period, 0.0, 0.0, 0.0, []
    for f in range(END + 1):
        out.append(a)
        for at, more, push in blows:
            if at == f:
                rest, v = rest + more, v + push
        for _ in range(8):
            v += (-w * w * (a - rest) - 2 * damp * w * v) / 8
            a += v / 8

    def at_(f):
        i = min(int(f), END - 1)
        return lerp(out[i], out[i + 1], f - i) * (1 - smooth((f - still[0]) / (still[1] - still[0])))
    return at_


@trophy("balance", fit=(0.93, (256, 492)), acts=True)
def scales(t):
    """The scales unfold; three blue blocks taken weigh one pan down, three green ones given bring it back to level."""
    L, HANG = 158, 200
    base, green, blue = enamel("#3a2c4a"), enamel("#34c77b"), enamel("#2f8cff")
    lands = (50, 58, 66, 78, 86, 94)
    yaw = add(come(t, (0, -74), (8, -74, "go"), (50, 7), (76, 0), (END, 0)), t.live(sway(13)))
    thrown = weighed([(f, more, push) for f, more, push in zip(lands, (7, 5, 4, -6, -5, -5), (0.5, 0.35, 0.3, -0.5, -0.45, -0.4))]) if t.enters else (lambda f: 0.0)
    tip = add(thrown, t.live(sway(-2.4)))
    step = late(grid(t, yaw), 8, 60, 4) if t.enters else swing()
    beat = [*range(0, 132, 3), *range(132, END, 8), END] if t.enters else swing()
    s = Turned(yaw, step=step)
    grow = come(t, (0, 0.0), (8, 0.02, "out"), (22, 1.05), (31, 0.985), (39, 1), (END, 1))        # the column
    reach = come(t, (0, 0.1), (13, 0.12, "out"), (31, 1.05), (42, 0.985), (52, 1), (END, 1))       # the arms
    drop_ = come(t, (0, 0.12), (20, 0.12, "in"), (33, 1.0, "out"), (38, 1.09), (45, 0.965), (53, 1.015), (61, 1), (END, 1))       # the chains
    foot_ = come(t, (0, 0.0, "out"), (10, 1.06), (18, 1), (END, 1))
    hub_y = (lambda f: 118 + 306 * (1 - grow(f)))
    shadow_of(t, 476, 130)
    root = pose(t, "scales", pivot=(256, 476), squash=lambda f: 0.02 * settle(f, 33, 1, 14, 0.1) * smooth((f - 33) / 3)) if t.enters else t.null("scales", pivot=(256, 476))

    def beam_at(f, u, v, z=0.0):
        """A point of the beam, u along it and v down from its middle."""
        a = tip(f)
        u *= reach(f)
        x, y = u * cos(a) - v * sin(a), u * sin(a) + v * cos(a)
        w = yaw(f)
        return 256 + x * cos(w) + z * sin(w), hub_y(f) + y + (z * cos(w) - x * sin(w)) * sin(PITCH)

    def hang(side, f):
        """The pans hang plumb; they trail behind the beam and fly out a little while it all swings round."""
        v = thrown(min(f + 3, END)) - thrown(max(f - 3, 0))
        out = 0.16 * (yaw(min(f + 2, END)) - yaw(max(f - 2, 0))) * (1 - smooth((f - 56) / 20)) * (f < 90) if t.enters else 0.0
        return -side * (0.42 * v + out)
    calm_hang = {-1: t.live(sway(1.1, 1, 0.05)), 1: t.live(sway(1.1, 1, 0.12))}

    def swung(side, f):
        return hang(side, f) + calm_hang[side](f)

    # ---- one pan: what hangs behind the load, and what lies before it
    def pan(side):
        null = t.null("pan", root, pivot=(0, 0), d=B(lambda f: beam_at(f, side * L, 14), beat), r=B(lambda f: swung(side, f), beat))
        behind, before = t.layer("pan back", null, ip=13 if t.enters else 0), None
        size = come(t, (0, 0.0), (13, 0.0, "out"), (32, 1), (END, 1))

        def chain(g, az):
            def at(f):
                a = az + yaw(f)
                return Path([(0, 4) * 3, (84 * size(f) * sin(a), HANG * drop_(f) + 84 * size(f) * cos(a) * sin(PITCH)) * 3], False)
            m = Morph(at, [*range(13, 63, 3), *[q for q in step if q > 62]] if t.enters else step)
            g.stroke(m, GOLD.dark, 11)
            g.stroke(m, lin((0, 0), (10, 200), "#fff3a0", "#e3a03a", "#f9d672"), 4.5)
        chain(behind, 180 - 24 * side)

        def dish(l):
            return l.group(pivot=(0, HANG), d=B(lambda f: (0, HANG * (drop_(f) - 1)), 2), s=B(lambda f: (100 * size(f),) * 2, 2)) if t.enters else l
        g = dish(behind)
        rim = ell(0, HANG, 86, 86 * sin(PITCH))
        g.paint(rim, (GOLD.dark, 100, 15), lin((-86, 190), (86, 212), "#7a3a04", "#b86a12", "#dc9630"))
        load(side)
        before = t.layer("pan front", null, ip=13 if t.enters else 0)
        g = dish(before)
        bowl = join(arc(0, HANG, 86, 86 * sin(PITCH), 0, 180, 6), spline((-86, 200, 0), (-60, 234), (0, 248), (60, 234), (86, 200, 0), closed=False))
        g.paint(bowl, (GOLD.dark, 100, 15), lin((-86, 200), (86, 214), *round_bands(GOLD)), lin((0, 208), (0, 248), (0, GOLD.lo, 0), (1, GOLD.lo, 0.5)))
        g.stroke(arc(0, HANG, 80, 14.5, 12, 168, 6), GOLD.hi, 4, o=95)
        g.stroke(arc(0, HANG + 15, 72, 15, 26, 154, 6), GOLD.line[0], 3.4, o=60)
        # Beads round the bowl go by as it turns.
        for i in range(14):
            az = 360 * i / 14
            shows = B(lambda f, az=az: 100 if cos(az + yaw(f)) > 0.1 else 0, 1)
            if any(shows.fn(f) for f in range(40, END + 1)):
                g.group(d=B(lambda f, az=az: (77 * sin(az + yaw(f)), HANG + 8 + 77 * cos(az + yaw(f)) * sin(PITCH)), step), o=shows).fill(ell(0, 0, 4.6), GOLD.hi)
        for a in (-76, 76):
            chain(before, a)
        before.fill(ell(0, 0, 13), GOLD.dark)
        before.fill(ell(0, 0, 7.5), rad((-2, -3), 11, "#fffbd1", "#ffc93a", "#c86408"))
        return before

    # ---- the blocks. Each knows its place in the pan, and in the entrance the moment it comes down there
    E = 24
    faces = box(-E, -E, -E, E, E, E)

    def load(side):
        m, turn_ = (green, blue)[side > 0], -15 * side
        spots = ((-35, 180, 0), (35, 180, 0), (0, 180 - 2 * E * cos(20) - 1, 0))
        order = sorted(range(2), key=lambda i: -spots[i][0] * sin(turn_)) + [2]          # the farther one first
        for n, i in enumerate(order):
            land = lands[(3 if side < 0 else 0) + n]
            go = land - 21

            def lies(f, i=i):
                a, w = swung(side, f), yaw(f) + turn_
                x, y, z = spots[i]
                x, y = x * cos(w) + z * sin(w), y + (z * cos(w) - x * sin(w)) * sin(PITCH)
                p = beam_at(f, side * L, 14)
                return p[0] + x * cos(a) - y * sin(a), p[1] + x * sin(a) + y * cos(a)

            def at(f, i=i, go=go, land=land, lies=lies):
                if not t.enters or f >= land:
                    return lies(f)
                k = clamp((f - go) / (land - go))
                a, b_ = (256 + side * 34, 446), lies(land)
                return lerp(a[0], b_[0], k), lerp(a[1], b_[1], k) - 4 * 128 * k * (1 - k)

            def press(f, land=land):
                return 0.10 * settle(f, land, 1, 11, 0.17) * smooth((f - land) / 2) if t.enters else 0.0
            size = come(t, (0, 0.0), (go, 0.0, "out"), (go + 13, 1), (END, 1))
            whirl = come(t, (0, -200 * side), (go, -200 * side, "go"), (land, 0), (END, 0))
            l = t.layer("block", root, pivot=(0, E), d=B(lambda f, at=at: at(f), sorted({*beat, land}) if t.enters else beat), ip=go if t.enters else 0,
                        r=B(lambda f, w=whirl: swung(side, f) + 0.35 * w(f), beat),
                        s=B(lambda f, size=size, press=press: (100 * size(f) * (1 + press(f)), 100 * size(f) * (1 - press(f))), 2))

            def sign(face, h, lay, i=i):
                if i == 2 and face < 4:
                    a = poly((-6.5, 14), (-6.5, 1), (-15, 1), (0, -16), (15, 1), (6.5, 1), (6.5, 14))
                    h.paint(lay(a if side < 0 else a.map(lambda x, y: (x, -y)).reverse()), (m.dark, 100, 8.5), "#ffffff")
            solid3(l.group(d=(0, 0)), faces, lambda f, w=whirl: View(45 + turn_ + yaw(f) + w(f), 20, c=(0, 0)), m, w=14, edge=2.6,
                   step=late(grid(t, yaw), go, land + 1, 4) if t.enters else swing(), on=sign, gain=1.9, level=0.42, edge_o=85, gloss_=0.2)
    # ---- the stand
    st = t.layer("stand", root, pivot=(256, 470), s=B(lambda f: (100 * foot_(f),) * 2, 2))
    for y, h, r, more, m in ((448, 22, 100, 8, base), (430, 18, 78, 6, GOLD)):
        s.metal(st, [(r, y, 0), (r + more, y + h, 0)], m, up=0, down=0.3, strips=m is GOLD)
        st.paint(ell(256, y, r, r * sin(PITCH)), lin((256 - r, y - 14), (256 + r, y + 14), *m.fill[::-1]), (m.dark, 80, 4))
        st.stroke(arc(256, y, r - 5, r * sin(PITCH) - 3, 20, 160, 4), m.hi, 3, o=85)
        if m is base:
            for i in range(12):
                Y = y + 12 + r * sin(PITCH)
                q = s.spot(st, r + 4, Y, 30 * i + 15)
                q.fill(ell(256, Y, 9, 7.5), GOLD.dark)
                q.fill(ell(256, Y, 5.6, 4.6), GOLD.fill[1])
    col = t.layer("column", root, pivot=(256, 430), s=B(lambda f: (100, 100 * grow(f)), 2), ip=8 if t.enters else 0)
    s.metal(col, [(20, 380, 0), (29, 404), (47, 428, 0)], GOLD, up=0.1, down=0.5)
    stem = s.shape([(20, 128, 0), (18, 190), (24, 250), (18, 306), (23, 384, 0)])
    col.paint(stem, (GOLD.dark, 100, 15), lin((234, 0), (278, 0), "#b04c06", "#f59a10", "#ffe564", "#fffbd1", "#ffd23f", "#ffab00", "#e87a08", "#ffc93a", "#a04404"),
              lin((256, 128), (256, 384), (0, GOLD.lo, 0.35), (0.25, GOLD.lo, 0), (0.7, GOLD.lo, 0), (1, GOLD.lo, 0.5)))
    # Two tendrils grow from the stem and curl back towards the chains; they lie in the plane of the beam.
    for side in (-1, 1):
        curl = svg("M251 227 C200 205 171 239 186 267 C204 292 228 253 205 253")[0]
        curl = curl if side < 0 else curl.mirror()
        open_ = come(t, (0, 0.05), (24, 0.05, "out"), (38, 1.06), (48, 1), (END, 1))
        g = on_plane(col, yaw, (256, 248), 0, step).group(pivot=(256, 248), s=B(lambda f: (100 * open_(f),) * 2, 2))
        g.paint(curl, (GOLD.dark, 100, 21), (lin((0, 210), (0, 279), *GOLD.fill), 100, 11))
        g.stroke(curl.move(-1.5, -2), GOLD.hi, 2.6, o=70)
    for y, r in ((236, 29), (266, 29), (388, 32)):
        q = rrect(256 - r, y - 7, 2 * r, 14, 7)
        col.paint(q, (GOLD.dark, 100, 11), lin((256 - r, 0), (256 + r, 0), *round_bands(GOLD)))
    for az in range(0, 360, 60):
        jewel(s.spot(col, 27, 251, az), 256, 251, 6.4, "#ff3550", GOLD, 1.1)

    pan(-1)
    right = pan(1)

    # ---- the beam, thick enough to be seen from its end
    beam = t.layer("beam", root, ip=11 if t.enters else 0)
    for z in (-8, 0, 8):
        g = on_plane(beam, yaw, (256, 118), z, step).group(pivot=(256, 118), r=B(tip, beat), d=B(lambda f: (0, hub_y(f) - 118), 2), s=B(lambda f: (100 * reach(f), 100), 2))
        for side in (-1, 1):
            p = spline((0, -20, 0), (side * 70, -26), (side * 126, -6), (side * 158, 6, 0), (side * 150, 20, 0), (side * 112, 16), (side * 66, 4), (0, 18, 0)).move(256, 118)
            if z < 8:
                g.paint(p, (GOLD.dark, 100, 15), GOLD.side[1])
            else:
                body(g.stroke(p, GOLD.dark, 14), p, GOLD, ang=80, w=6, edge=4)
    for side in (-1, 1):
        g = beam.group(d=B(lambda f, side=side: beam_at(f, side * L, 10), beat))
        g.fill(ell(0, 0, 18), GOLD.dark)
        g.fill(ell(0, 0, 12.5), rad((-4, -5), 19, "#fffbd1", "#ffd23f", "#e08a10", "#a85204"))
    hub = t.layer("hub", root, pivot=(256, 118), d=B(lambda f: (0, hub_y(f) - 118), 2), ip=11 if t.enters else 0, s=B(lambda f: (100 * clamp(0.3 + 0.7 * reach(f)),) * 2, 3))
    crest = spline((256, 24, 0), (273, 54), (268, 84, 0), (244, 84, 0), (239, 54))
    hub.paint(crest, (GOLD.dark, 100, 15), lin((239, 0), (273, 0), *round_bands(GOLD)), (lin((239, 30), (273, 80), (0, GOLD.hi, 0.9), (0.6, GOLD.hi, 0)), 100, 3))
    needle = hub.group(o=s.facing(0))
    q = Morph(lambda f: Path([(256 + (z_ * sin(yaw(f)) - v * sin(tip(f)) * cos(yaw(f))), 118 + v + z_ * cos(yaw(f)) * sin(PITCH)) * 3 for v, z_ in ((30, 24), (84, 24))], False), beat)
    needle.paint(q, ("#7a0f1c", 100, 16), ("#ff5a5f", 100, 7))
    face = slab(hub, (256, 117), ell(256, 117, 33), 26, yaw, GOLD, w=15, n=4, step=step)
    face.paint(ell(256, 117, 33), lin((230, 92), (282, 142), *GOLD.fill), (GOLD.hi, 80, 3))
    face.fill(ell(256, 117, 20), GOLD.dark)
    red = enamel("#e0222f")
    face.paint(ell(256, 117, 15.5), rad((258, 126), 26, "#ff9a8c", "#ef2f3c", "#a10d24"), ("#ff8a86", 70, 2))
    face.fill(ell(250, 110, 6, 4.4, -26), "#ffffff", o=95)

    if t.enters:
        spark(t, 256, 44, 134, 40, parent=root, dur=36)
    else:
        spark(t, 256, 44, 22, 38, parent=root, dur=40)
        spark(t, -58, 214, 86, 34, parent=right, dur=40)
        spark(t, 196, 446, 134, 30, parent=root, dur=40)


def iced(s, y, r, n, deep, lo, hi):
    """The icing on a round cake: its far edge, and the near one that runs down the side in `n` drops all the
    way round, which go with the cake as it turns. deep(i): how far down the i-th place is (odd: a drop);
    lo, hi: between which angles it turns."""
    gap = 180 / n
    places = range(math.floor((-90 - hi) / gap), math.ceil((90 - lo) / gap) + 1)

    def low(az):
        i = math.floor(az / gap)
        return lerp(deep(i), deep(i + 1), smooth(az / gap - i))

    def now(f):
        yaw = s.yaw(f)
        near = []
        for i in reversed(places):
            a = clamp(i * gap + yaw, -90, 90)
            near.append((s.cx + r * sin(a), y + r * cos(a) * sin(PITCH) + low(a - yaw)))
        return join(arc(s.cx, y, r, r * sin(PITCH), 180, 360, 6), spline(*near, closed=False, k=0.62))
    return s.morph(now)


@trophy("anniversary", fit=(1.0, (256, 494)), acts=True)
def cake(t):
    """A year old: the tiers drop one on another, the cherries after them, and the candles are lit, the star the last."""
    pink = enamel("#ff7fae")
    cream_ = Mat(["#a8744a", "#c99867", "#a8744a"], ["#fffdf6", "#ffeed2", "#f0cfa0"], "#ffffff", "#d9a96a")
    choco = Mat(["#5a2614", "#8a4a2c", "#5a2614"], ["#b8683c", "#96502c", "#6e341c"], "#e8a470", "#4a1c0e")
    # Each tier: top, foot, radius, sponge, icing, how many drops run down all round, how long the longest is.
    tiers = [(350, 436, 176, cream_, pink, 17, 30), (270, 350, 127, choco, cream_, 13, 28), (198, 270, 84, cream_, pink, 10, 24)]
    born, down, lit = (2, 17, 32), (21, 36, 51), (76, 84, 96)
    calm_ = t.live(sway(13))
    yaws = [add(come(t, (0, w), (b, w, "go"), (d + 14, 0), (END, 0)), calm_) for w, b, d in zip((-70, 70, -80), born, down)]
    up = [come(t, (0, h), (b, h), (b + 7, h * 1.06, "in"), (d, 0), (END, 0)) for h, b, d in zip((104, 104, 92), born, down)]
    grown = [come(t, (0, 0.0), (b, 0.0, "out"), (b + 12, 1), (END, 1)) for b in born]

    def press(j, f):
        """How flat a tier is: as it lands, and as the next one comes down on it."""
        if not t.enters:
            return 0.0
        v = 0.0
        for k in range(j, 3):
            v += (0.075, 0.04, 0.025)[k - j] * settle(f, down[k], 1, 17, 0.12) * smooth((f - down[k]) / 3)
        return v + 0.02 * settle(f, lit[2], 1, 17, 0.12) * smooth((f - lit[2]) / 3)

    def foot(j, f):
        """How far the foot of a tier is above its place."""
        return 0.0 if j < 0 else up[j](f) + (rise(j - 1, f) if f >= down[j] else 0.0)

    def rise(j, f):
        return 0.0 if j < 0 else foot(j, f) + (tiers[j][1] - tiers[j][0]) * (1 / (1 + press(j, f)) - 1)
    shadow_of(t, 474, 226)
    root = t.null("party", pivot=(256, 490))
    size = come(t, (0, 0.0, "out"), (13, 1.05), (20, 1), (END, 1))
    plate = t.layer("plate", root, pivot=(256, 452), s=B(lambda f: (100 * size(f), 100 * size(f) * (1 - 0.5 * press(0, f))), 2))
    plinth(plate, 256, 444, 420, 9, SILVER, k=sin(PITCH), r=-22)
    plate.stroke(ell(256, 444, 191, 38), SILVER.fill[0], 4, o=70)
    if t.enters:
        burst(t, root, (256, 170), 7, lit[2] + 1, confetti(w=22, h=14), power=205, up=0.75, spread_=200, dur=52, seed=7, stagger=0.4, flip=True)

    solids, layers, nulls = [], [], []

    def tier(j):
        y0, y1, r, mat, ice_m, drops_, long_ = tiers[j]
        null = pose(t, "tier", root, pivot=(256, y1), d=lambda f: (0, -foot(j, f)), k=grown[j], squash=lambda f: press(j, f),
                    r=(lambda f: (1.6, -1.8, 2.2)[j] * settle(f, down[j], 1, 26, 0.09) * smooth((f - down[j]) / 4)) if t.enters else None)
        s = Turned(yaws[j], step=late(grid(t, yaws[j]), born[j], down[j] + 14, 4) if t.enters else swing())
        solids.append(s)
        nulls.append(null)
        l = t.layer("cake", null, ip=born[j] if t.enters else 0)
        layers.append(l)
        ry, other = r * sin(PITCH), choco if mat is cream_ else cream_
        if j:
            # What it stands on is in its shade.
            l.fill(ell(256, y1 + 3, r + 13, ry + 7), tiers[j - 1][4].dark, o=B(lambda f: 40 * clamp(1 - foot(j, f) / 12), 2))
        if not j:
            pearls(l, s, False)
        side = lathe(256, [(r, y0, 0), (r, y1, 0)], sin(PITCH))
        l.paint(side, (mat.dark, 100, 16), lin((256 - r, 0), (256 + r, 0), mix(mat.fill[0], mat.lo, 0.45), mat.fill[0], mat.hi, mat.fill[0], mat.fill[1], mat.fill[2], mix(mat.fill[2], mat.lo, 0.55)))
        band = arc(256, (y0 + y1) / 2 + 13, r, ry, 2, 178, 8)
        l.paint(band, (other.dark, 85, 16), (lin((256 - r, 0), (256 + r, 0), other.fill[1], other.hi, other.fill[0], other.fill[1], other.fill[2]), 100, 8.5))
        turns = [yaws[j](f) for f in range(END + 1)]
        ice = iced(s, y0, r * 1.01, drops_, lambda i: long_ * (1 + 0.36 * math.sin(i * 2.1 + j)) if i % 2 else 9, min(turns), max(turns))
        l.paint(ice, (ice_m.dark, 100, 14), lin((256 - r, y0 - ry), (256 + r, y0 + 40), *ice_m.fill))
        l.fill(ell(256, y0, r * 0.93, ry * 0.86), lin((256 - r, y0 - ry), (256 + r, y0 + ry), ice_m.hi, ice_m.fill[0], ice_m.fill[1]), o=75)
        l.stroke(arc(256, y0, r * 0.94, ry * 0.9, 150, 250, 4), "#ffffff", 5, o=85)
        # Hundreds and thousands on the ledge.
        for i in range((17, 13, 0)[j]):
            az, R = 360 * i / (17, 13)[j] + 7 * math.sin(i * 3.7), (tiers[j + 1][2] + r) / 2 + 5 + 9 * math.sin(i * 2.3)

            def at(f, az=az, R=R):
                x, y, _ = s.at(f, R, y0, az)
                return x, y
            if all(cos(az + v) < -0.15 for v in (turns[-1] - 13, turns[-1] + 13)):
                continue        # behind the next tier
            l.group(d=B(at, s.step)).stroke(poly((-5, -2), (5, 2), closed=False).rot(i * 50, (0, 0)), ("#2f8cff", "#ffb000", "#34c77b", "#ff4d63", "#ffffff")[i % 5], 6.5)
        return l

    def pearls(l, s, near):
        for az in sorted((360 * (i + 0.5) / 22 for i in range(22)), key=cos):
            shows = B(lambda f, az=az: 100 if (cos(az + s.yaw(f)) > 0) == near else 0, 1)
            if not any(shows.fn(f) for f in range(END + 1)) or (not near and all(cos(az + s.yaw(f)) < -0.35 for f in range(60, END + 1))):
                continue
            g = l.group(d=B(lambda f, az=az: s.at(f, 176 + 12, 436 - 9, az)[:2], s.step), o=shows)
            q = ell(0, 0, 14, 13)
            g.stroke(q, pink.dark, 11)
            g.fill(q, rad((-4, -4), 19, (0, "#ffffff"), (0.4, "#ffc1da"), (1, "#f2689c")))
    bottom = tier(0)
    pearls(bottom, solids[0], True)
    tier(1)
    tier(2)

    # The candles stand on the top tier and go wherever it goes.
    s = solids[2]

    def alight(i):
        a = lit[i]
        return come(t, (0, 0.0), (a, 0.0, "out"), (a + 7, 1.42 if i < 2 else 1.6), (a + 16, 0.88), (a + 25, 1.05), (a + 34, 1), (END, 1))
    for i, (x, z, h) in enumerate(((-49, -8, 50), (49, -8, 50), (0, 24, 0))):
        y1 = 198 + z * sin(PITCH)
        off = (lambda f, x=x, y1=y1, z=z: (s.xyz(f, x, 198, z)[0] - 256 - x, s.xyz(f, x, 198, z)[1] - y1))
        l = t.layer("candle", nulls[2], d=B(off, s.step), ip=born[2] if t.enters else 0)
        X = 256 + x
        l.fill(ell(X + 3, y1 + 2, 17, 5), pink.dark, o=45)
        if i < 2:
            c0, c1 = (("#49b4ff", "#1f6fd8"), ("#7ddb5a", "#2f9e3f"))[i]
            wick = y1 - h
            l.stroke(poly((X, wick), (X, wick - 9), closed=False), "#3a1d10", 6)
            p = lathe(X, [(11, wick, 0), (11, y1, 0)], 0.22)
            l.paint(p, (tone(c1, -0.2), 100, 14), lin((X - 11, 0), (X + 11, 0), c0, "#ffffff", c0, c1))
            for q in (15, 33):
                l.stroke(spline((X - 10, wick + q + 6), (X, wick + q + 3), (X + 10, wick + q - 5), closed=False), "#ffffff", 5, o=90)
            l.fill(ell(X, wick, 9, 2.2), "#ffffff", o=70)
            wide, tall = 30, 52
        else:
            # A star, not the number one: the day comes round every year.
            stick = lathe(X, [(7, y1 - 34, 0), (7, y1, 0)], 0.22)
            wick = y1 - 82
            l.paint(stick, ("#a8560a", 100, 14), lin((X - 7, 0), (X + 7, 0), "#ffe27a", "#ffffff", "#ffb52e"))
            l.stroke(poly((X, wick + 6), (X, wick - 9), closed=False), "#3a1d10", 7)
            mat = Mat(["#a8560a", "#d9851a", "#a8560a"], ["#fff7c2", "#ffd23f", "#ffa91f", "#f08a1c"], "#ffffff", "#b8620c", ["#f0a020", "#c86a10"])
            view = (lambda f: View(s.yaw(f), PITCH, c=(X, y1 - 49)))
            one = star(0, 0, 36, 19, 5, round_out=7, round_in=3)
            lay = slab3(l, one, 13, view, mat, w=15, step=s.step)
            l.paint(lay(one)[0], lin((X - 24, y1 - 80), (X + 24, y1 - 20), *mat.fill), ("#fff3b0", 80, 2.4))
            l.stroke(lay(poly((-20, -5), (-7, -8), (-2, -20), closed=False)), "#ffffff", 5, o=90)
            wide, tall = 36, 62
        up_ = alight(i)
        fl = t.layer("flame", nulls[2], pivot=(X, wick - 3), d=B(off, s.step), ip=lit[i] if t.enters else 0,
                     s=B(lambda f, a=up_: (100 * max(a(f), 0) ** 0.6, 100 * max(a(f), 0)), 2))
        flame(fl, X, wick - 2, wide, tall, seed=0.2 + i * 0.31, line=6, cycles=2, step=[lit[i], *range(lit[i] + 5, END, 7)] if t.enters else 7)
        if t.enters:
            spark(t, X, wick - 18, lit[i] - 2, 44 if i > 1 else 36, 24, parent=nulls[2])

    # A cherry on either side of the lowest ledge, always before the tier behind it.
    s = solids[0]
    for side, land in ((-1, 60), (1, 67)):
        az = 66 * side
        fall = come(t, (0, -150), (land - 16, -150, "in"), (land, 0, "out"), (land + 7, -17, "in"), (land + 14, 0), (END, 0))
        big = come(t, (0, 0.0), (land - 16, 0.0, "out"), (land - 5, 1), (END, 1))
        flat = (lambda f, land=land: 0.12 * settle(f, land, 1, 12, 0.16) * smooth((f - land) / 2) if t.enters else 0.0)
        berry = t.layer("cherry", nulls[0], pivot=(0, 18), d=B(lambda f, az=az, fall=fall: (s.at(f, 151, 331, az)[0], s.at(f, 151, 331, az)[1] + fall(f)), s.step if not t.enters else 2),
                        s=B(lambda f, big=big, flat=flat: (100 * big(f) * (1 + flat(f)), 100 * big(f) / (1 + flat(f))), 2), ip=land - 16 if t.enters else 0)
        berry.fill(ell(3, 22, 25, 8), pink.dark, o=B(lambda f, fall=fall: 45 * clamp(1 + fall(f) / 12), 2))
        nod = (lambda f, land=land, side=side: 14 * settle(f, land, 1, 26, 0.07) * smooth((f - land) / 4) if t.enters else 0.0)
        stem = berry.group(pivot=(0, -16), r=B(add(nod, t.live(sway(2.5, 2, 0.1 * side))), 3))
        stalk = spline((0, -12), (4 * side, -36), (15 * side, -52), closed=False)
        stem.stroke(stalk, "#2f5a1c", 11)
        stem.stroke(stalk, "#6cab35", 5)
        lf = stem.group(pivot=(4 * side, -36), s=B(lambda f, az=az: (100 * sin(az + s.yaw(f)) / sin(az), 100), s.step))
        blade = leaf(6, -38, 62, 42, 19)
        part(lf, blade if side > 0 else blade.mirror(0), enamel("#6dbf32"), w=4, edge=2, skirt=11)
        part(berry, ell(0, 0, 24, 23), enamel("#ec1949"), w=5, edge=4, skirt=12)
        berry.fill(ell(-8, -9, 7, 4, -26), "#fff0cf")
    if t.enters:
        spark(t, 150, 366, 118, 34, parent=nulls[0], dur=36)
    else:
        spark(t, 112, 320, 26, 34, parent=nulls[0], dur=40)
        spark(t, 270, 140, 82, 32, parent=nulls[2], dur=40)
        spark(t, 398, 446, 132, 34, parent=root, dur=40)
