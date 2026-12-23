"""Night: one night shift (a mug that keeps you up), thirty nights (an owl).

The sleepy moon falls into the coffee and comes up wide awake; the owl flies in, sits down on its branch and turns its
head right round, and after that it only looks about and winks."""
from functools import cache

from space import *  # noqa: F403
from art import trophy


def crescent(cx, cy, R, bite=0.62, rot=0.0):
    """A moon's crescent, open to the right."""
    a = 52
    x, y = cx + R * math.cos(math.radians(a)), R * math.sin(math.radians(a))
    r2 = R * 0.80
    d = math.sqrt(max(r2 * r2 - y * y, 0))
    c2 = x + d * 0.35
    b = math.degrees(math.atan2(y, x - c2))
    r2 = math.hypot(x - c2, y)
    p = join(arc(cx, cy, R, R, a, 360 - a, 8), arc(c2, cy, r2, r2, 360 - b, b, 6))
    return p.rot(rot, (cx, cy)) if rot else p


LEAFY = enamel("#4cae44")


COFFEE = "#4a210b"


@trophy("night_shift", fit=(0.98, (256, 494)), acts=True)
def night_shift(t):
    """The cup lands, the moon comes down on its rim, gives a yawn and nods off over the coffee; and so it sleeps on."""
    down, sit, yawn, doze = 28, 62, 74, 108
    yaw = add(come(t, (0, -96, "out"), (down, -20), (down + 20, 11), (down + 40, -5), (down + 58, 0), (END, 0)), t.live(sway(11)))
    keys = Glide([*range(0, 60, 6), 60, 70, 82, 98, 118, 140, 162], yaw, 34) if t.enters else swing()
    tilt = 14.5
    s = Turned(yaw, lambda f: tilt, CX, 446, keys)
    flat = sin(tilt)
    k = come(t, (0, 0.0, "out"), (16, 0.92), (down, 1), (END, 1))
    up = come(t, (0, 10, "out"), (16, -34, "in"), (down, 0), (END, 0))
    give = add(come(t, (0, 0), (down - 4, -0.04), (down, -0.03, "out"), (down + 5, 0.09), (down + 15, -0.03), (down + 26, 0.01), (sit, 0, "out"), (sit + 5, 0.03), (sit + 14, -0.012), (sit + 26, 0), (END, 0)))
    rock = come(t, (0, 0), (sit, 0, "out"), (sit + 7, -2.4), (sit + 20, 1.2), (sit + 32, -0.4), (sit + 46, 0), (END, 0))
    ground(t, y=488, r=170)

    # ---- the stars behind it, thick ones that turn a little
    for i, (x, y, r) in enumerate(((402, 78, 27), (460, 166, 19), (322, 42, 16))):
        born = 40 + 9 * i
        size = come(t, (0, 0.0), (born, 0.0, "out"), (born + 10, 1.25), (born + 20, 0.94), (born + 30, 1), (END, 1))
        about = add(come(t, (0, -170), (born, -170, "out"), (born + 40, 0), (END, 0)), t.live(sway(26, 1, 0.3 * i)))
        g = t.layer("star", pivot=(x, y), s=B(lambda f, z=size: (100 * z(f),) * 2, 3), d=B(t.live(sway(3, 1, 0.2 + 0.3 * i)), 10).map(lambda v: (0, v)) if not t.enters else (0, 0), r=9 * (i - 1))
        body_ = star(0, 0, r, r * 0.5, 5, round_out=r * 0.18, round_in=1)
        gk = late(Glide([*range(40, 110, 6), 110, 130, 150], about, 90), born, 0) if t.enters else swing()
        for z in (-5, 5):
            g.stroke(Morph(lambda f, z=z, a=about, x=x, y=y, b=body_: b.map(lambda p, q, v=View(a(f), 0, c=(x, y)): v.at(p, q, z)), gk), "#9a6410", 12)
        g.fill(Morph(lambda f, a=about, x=x, y=y, b=body_: b.map(lambda p, q, v=View(a(f), 0, c=(x, y)): v.at(p, q, -4)), gk), "#c98a22")
        g.fill(Morph(lambda f, a=about, x=x, y=y, b=body_: b.map(lambda p, q, v=View(a(f), 0, c=(x, y)): v.at(p, q, 5)), gk), lin((x - r, y - r), (x + r, y + r), "#fffbe0", "#ffdf74", "#f3b63c"))

    root = pose(t, "cup", None, (CX, 470), d=lambda f: (0, up(f)), r=rock, squash=give, k=k)

    # ---- the saucer
    l = t.layer("saucer", root)
    R = 162
    plate, low = ell(CX, 448, R, R * flat), ell(CX, 459, R - 6, (R - 6) * flat)
    l.stroke([low, plate], BRONZE.dark, 16)
    l.fill(low, lin((CX - R, 0), (CX + R, 0), BRONZE.lo, BRONZE.dark, BRONZE.lo))
    l.fill(plate, lin((90, 420), (420, 480), *BRONZE.fill))
    l.stroke(ell(CX, 448, R - 13, (R - 13) * flat), BRONZE.line[1], 3, o=55)
    l.stroke(arc(CX, 447, R - 5, (R - 5) * flat, 14, 166, 6), BRONZE.hi, 4, o=90)
    l.fill(ell(CX, 448, 98, 98 * flat), BRONZE.dark, o=62)
    for i in range(10):
        # Dots round its edge: they show that it turns.
        a = 36 * i + 18
        g = l.group(d=B(lambda f, a=a: (CX + 124 * sin(a + yaw(f)), 448 + 124 * flat * cos(a + yaw(f))), keys))
        g.fill(ell(0, 0, 6.4, 3.2), "#fff0a8", o=85)

    # ---- the cup: its far side, the coffee
    prof = [(126, 276, 0), (122, 332), (99, 394), (62, 434), (46, 444, 0)]
    light = t.layer("moonlight", root, pivot=(170, 170))
    lamp = add(come(t, (0, 0.0), (sit - 20, 0.0), (sit + 6, 1.1), (sit + 24, 1), (END, 1)), t.live(sway(0.1, 2)))
    glow(light, (170, 170), 172, "#ffd66b", 0.40, opacity=B(lambda f: 88 * lamp(f), 6))
    back = t.layer("cup back", root)
    rim = ell(CX, 276, 126, 126 * flat)
    back.stroke(rim, BRONZE.dark, 15)
    back.fill(rim, lin((130, 260), (382, 296), *BRONZE.fill[::-1]))
    cof = ell(CX, 281, 110, 110 * flat - 3)
    back.fill(cof, lin((150, 256), (360, 306), "#2a1006", "#642f12", "#9a5526"))
    back.stroke(cof, BRONZE.dark, 4)
    pool = t.layer("coffee", root).clip(cof)
    pool.fill(ell(196, 280, 52, 11), rad((196, 280), 50, (0, "#ffd98a", 0.55), (1, "#ffd98a", 0)), o=B(lambda f: 100 * lamp(f), 6))
    pool.stroke(arc(CX, 283, 90, 90 * flat - 2, 200, 300, 4), "#c98350", 5, o=75)
    for a in ((down, down + 9, sit) if t.enters else ()):
        pool.stroke(Morph(lambda f, a=a: ell(CX, 283, 20 + 100 * clamp((f - a) / 28) ** 0.7, 4 + 22 * clamp((f - a) / 28) ** 0.7), 4, a, a + 28), "#e2a56c", 5, o=B(lambda f, a=a: 90 * during(f, a - 1, a + 28, 7) if a <= f else 0, 3))
    if t.enters:
        brown = drops(9, "#e8b27a", "#7a3c16")
        burst(t, root, (CX, 268), 6, down + 1, brown, power=125, up=0.7, spread_=80, dur=30, seed=21, stagger=0.7, fall=0.9, turn=0)

    # ---- steam
    seen = come(t, (0, 0.0), (down + 10, 0.0), (down + 44, 1), (END, 1))
    for x, h, ph, w in ((292, 188, 0.0, 16), (342, 146, 0.45, 12)):
        def wisp(f, x=x, h=h, ph=ph, w=w):
            mid = [(x + (5 + 24 * q) * math.sin(TAU * (0.95 * q - 2 * f / END + ph)), 278 - h * q, w * math.sin(math.pi * q ** 0.8) ** 0.8 + 0.5) for q in (0, 0.18, 0.38, 0.58, 0.8, 1)]
            return spline(*[(a - c, b) for a, b, c in mid], *[(a + c, b) for a, b, c in mid[::-1]])
        g = t.layer("steam", root, o=B(lambda f: 100 * seen(f), 6) if t.enters else 100)
        g.fill(Morph(frozen(wisp, lambda f: seen(f) > 0), 6), lin((x, 278), (x, 278 - h), (0, "#dfe8ff", 0.05), (0.22, "#f3f6ff", 0.72), (0.6, "#f3f6ff", 0.46), (1, "#eef3ff", 0)))

    # ---- the moon: thick as a cheese, it sits on the rim
    C, M = (172, 152), 102
    fall = come(t, (0, -40), (sit - 26, -40, "in"), (sit, 0, "out"), (sit + 9, -9, "in"), (sit + 17, 0), (END, 0))
    drift = come(t, (0, 40), (sit - 26, 40, "io"), (sit, 0), (END, 0))
    grown = come(t, (0, 0.0), (sit - 28, 0.0, "out"), (sit - 12, 1.03), (sit, 1), (END, 1))
    nod = add(come(t, (0, 26), (sit - 26, 26, "io"), (sit, -9), (sit + 14, 5), (yawn + 8, -9), (yawn + 26, -5), (doze, 1), (doze + 12, 4.5), (doze + 24, -1.5), (doze + 38, 0), (END, 0)), t.live(sway(2.6, 1, 0.0)))
    breath = add(come(t, (0, 0), (sit, 0, "out"), (sit + 5, 0.12), (sit + 14, -0.05), (sit + 24, 0.0), (yawn + 12, -0.07), (yawn + 28, 0.02), (yawn + 42, 0), (END, 0)), t.live(sway(0.022, 2, 0.0)))
    turn_ = add(come(t, (0, -150), (sit - 28, -78, "out"), (sit + 6, 22), (sit + 30, -6), (sit + 50, 0), (END, 0)), t.live(sway(15, 1, 0.14)))
    mk = late(Glide([*range(30, 96, 6), 96, 110, 128, 146, 163], turn_, 70), sit - 28) if t.enters else swing()
    moon = pose(t, "moon", root, (C[0], C[1] + M), d=lambda f: (drift(f), fall(f)), r=nod, squash=breath, k=grown, step=3)
    m = t.layer("moon", moon)
    gold = Mat(["#9a6410", "#c98f28", "#9a6410"], ["#fff4b8", "#ffdf74", "#f3b63c"], "#fffce6", "#c4811a", side=["#d99a2c", "#c4811a", "#a86a14"])
    look_ = (lambda f: View(turn_(f), 3, -12, c=C))
    shape = crescent(22, 0, M)
    lay = slab3(m, shape, 34, look_, gold, step=mk, n=4)
    face_ = lay(shape)[0]
    m.paint(face_, lin((C[0] - 90, C[1] - 90), (C[0] + 40, C[1] + 96), *gold.fill), ("#c98f28", 100, 4))
    m.stroke(lay(arc(22, 0, M - 11, M - 11, 118, 292, 6))[0], lin((C[0] - 90, C[1] - 90), (C[0], C[1] + 90), (0, "#ffffff", 0.95), (1, "#ffffff", 0.15)), 6)
    for x, y, r in ((-14, -68, 9), (-34, 62, 11), (24, 82, 6)):
        m.fill(lay(ell(x, y, r))[0], "#e0a338", o=70)
        m.stroke(lay(arc(x, y, r - 2, r - 2, 20, 160, 3))[0], "#fffbe0", 3, o=85)
    ink = "#5a3208"
    face = m.group(d=B(lambda f: look_(f).at(-34, 0, 18), mk), r=-12, s=B(lambda f: (100 * max(cos(turn_(f)), 0.05), 100), mk))
    # Awake, a yawn, and asleep.
    open_ = come(t, (0, 1), (yawn, 1), (yawn + 7, 0.1), (yawn + 28, 0.1), (yawn + 33, 0.62), (doze - 8, 0.55), (doze - 2, 0.1), (END, 0.1))
    gape = come(t, (0, 0.34), (yawn - 2, 0.34, "io"), (yawn + 10, 1.0), (yawn + 22, 0.95), (yawn + 31, 0.0), (END, 0))
    for x in (-21, 21):
        face.stroke(arc(x, -14, 13, 11, 14, 166, 4), ink, 7, o=B(lambda f: 100 if open_(f) < 0.2 else 0, 1) if t.enters else 100)
        if t.enters:
            e = face.group(pivot=(x, -10), s=B(lambda f: (100, 100 * open_(f)), 2), o=B(lambda f: 100 if open_(f) >= 0.2 else 0, 1))
            e.fill(ell(x, -10, 9.5, 13), ink)
            e.fill(ell(x - 3, -15, 3.8, 4.6), "#ffffff")
    face.fill([ell(-28, 16, 9, 5.5), ell(28, 16, 9, 5.5)], "#ff8a5c", o=62)
    face.stroke(arc(0, 14, 8, 6, 20, 160, 3), ink, 5.5, o=B(lambda f: 100 if gape(f) < 0.15 else 0, 1) if t.enters else 100)
    if t.enters:
        g = face.group(pivot=(0, 14), s=B(lambda f: (70 + 30 * gape(f), 100 * max(gape(f), 0.1)), 2), o=B(lambda f: 100 if gape(f) >= 0.15 else 0, 1))
        g.stroke(ell(0, 25, 12, 14), ink, 6)
        g.fill(ell(0, 25, 12, 14), "#7a1f12")
        g.fill(ell(0, 32, 8, 5.5), "#ff7d6b")

    # ---- what it says in its sleep
    for i, (a, dx, dy, size) in enumerate(((8, 0, 0, 26), (62, 7, -5, 34)) if not t.enters else ()):
        life = 88
        z = t.layer("z", moon, pivot=(0, 0), ip=a, op=a + life, d=B(lambda f, a=a, dx=dx, dy=dy: (232 + dx + 34 * (f - a) / life + 7 * math.sin((f - a) / 13), 116 + dy - 84 * (f - a) / life), 6, a, a + life),
                    s=B(lambda f, a=a: (100 * smooth((f - a) / 26),) * 2, 5, a, a + life), r=B(lambda f, a=a: 10 * math.sin((f - a) / 15), 8, a, a + life), o=B(lambda f, a=a: 100 * during(f, a, a + life, 18), 5, a, a + life))
        q = size / 2
        p = poly((-q, -q), (q, -q), (-q, q), (q, q), closed=False)
        z.stroke(p, "#33408f", 17)
        z.stroke(p, "#dfe8ff", 7.5)

    # ---- the cup: its near side, the glaze and the sign that slide round it, the handle
    front = t.layer("cup", root)

    def handle(f):
        return spline(*[s.at(f, r_, y, 70)[:2] for r_, y in ((112, 312), (168, 300), (192, 346), (160, 394), (88, 402))], closed=False)
    hand = Morph(handle, keys)
    ear = [(hand, (BRONZE.dark, 100, 41), (lin((340, 300), (440, 408), *BRONZE.fill), 100, 25)), (hand.move(-2, -5), (BRONZE.hi, 80, 4.5))]
    below = front if not t.enters else front.group(o=B(lambda f: 100 if 70 + yaw(f) > 40 else 0, 1))
    for p, *paints in ear:
        below.paint(p, *paints)
    half = arc(CX, 276, 126, 126 * flat, 0, 180, 6)
    side = spline(*[(CX + p[0], *p[1:]) for p in prof], closed=False)
    foot = arc(CX, 444, 46, 46 * flat, 0, 180, 4)
    edge = join(arc(CX, 276, 126, 126 * flat, 90, 0, 3), side, foot, side.mirror(CX), arc(CX, 276, 126, 126 * flat, 180, 90, 3), closed=False)
    whole = join(arc(CX, 276, 126, 126 * flat, 180, 0, 6), side, foot, side.mirror(CX))
    front.stroke(edge, BRONZE.dark, 16)
    front.fill(whole, lin((130, 276), (382, 300), *round_bands(BRONZE)))
    front.fill(whole, lin((CX, 286), (CX, 456), (0, BRONZE.hi, 0.2), (0.4, BRONZE.lo, 0), (1, BRONZE.dark, 0.6)))
    gl = spline((CX + 119, 299, 0), (CX + 114, 336), (CX + 92, 392), (CX + 66, 420, 0), closed=False)
    glaze = join(arc(CX, 299, 119, 119 * flat, 180, 0, 6), gl, arc(CX, 420, 66, 66 * flat, 0, 180, 4), gl.mirror(CX))
    front.fill(glaze, lin((136, 310), (366, 370), "#262a7f", "#536ecb", "#34328e", "#21195f", "#4840a6"))
    front.stroke(arc(CX, 420, 66, 66 * flat, 4, 176, 4), BRONZE.dark, 4, o=70)
    skin = t.layer("sign", root).clip(glaze)
    r = radius(prof)
    for i, (x, y) in enumerate(((162, 344), (190, 392), (322, 396), (346, 340), (128, 372), (392, 360))):
        skin.fill(s.wrap(spark_path(9 + i % 2 * 4).move(x, y), r), "#fff1c1", o=B(wave(28, 2, i / 5, 72), 6))
    em = crescent(246, 372, 38, rot=-24)
    e1 = s.wrap(em, r)
    skin.paint(e1, (BRONZE.dark, 100, 12), lin((206, 334), (290, 412), "#fffbe0", "#ffdf74", "#f3b63c"))
    skin.paint(s.wrap(star(282, 356, 15, 7, 5, round_out=2), r), (BRONZE.dark, 100, 9), "#fff0a8")
    if t.enters:
        above = front.group(o=B(lambda f: 100 if 70 + yaw(f) <= 40 else 0, 1))
        ov = t.layer("handle", root, o=B(lambda f: 100 if 70 + yaw(f) <= 40 else 0, 1))
        for p, *paints in ear:
            ov.paint(p, *paints)
    lip = t.layer("lip", root)
    lip.stroke(half, BRONZE.dark, 15)
    lip.fill(join(arc(CX, 276, 126, 126 * flat, -3, 183, 6), arc(CX, 281, 110, 110 * flat - 3, 183, -3, 6)), lin((130, 260), (382, 296), *BRONZE.fill[::-1]))
    lip.stroke(arc(CX, 281, 110, 110 * flat - 3, -3, 183, 6), BRONZE.dark, 4)
    lip.stroke(arc(CX, 278, 119, 119 * flat, 14, 166, 6), BRONZE.hi, 4.4, o=95)
    if t.enters:
        for q in (-1, 1):
            dust(t, None, CX + q * 130, 478, down + 1, 0.8, side=q, dur=24)
        spark(t, 352, 420, 116, 36, parent=root)
    else:
        shine(lip, whole, whole.bbox(), 40, 86, 0.4)
        spark(t, 352, 420, 120, 34, parent=root, dur=36)


PLUME = Mat(["#34458f", "#5568b8", "#34458f"], ["#ffffff", "#dfe8ff", "#a9bcf2"], "#ffffff", "#5f78c8")
WING = Mat(["#27357c", "#3f55b4", "#27357c"], ["#93aefc", "#5b79e6", "#3a50b8"], "#dbe5ff", "#2c3c94")


@trophy("night_owl", fit=(0.97, (256, 490)), acts=True)
def night_owl(t):
    """Thirty nights awake. The owl flies in out of the dark, sits down so hard that the branch dips, folds its wings,
    opens its eyes, and its head goes right round; then it sits there, breathes and winks."""
    HX, HY, HW, HH = 256, 160, 121, 93
    land, fold, wake, spin, done = 34, 37, 47, 60, 110
    yaw = cache(add(come(t, (0, 0), (spin, 0), (spin + 8, -24, "go"), (spin + 26, 170), (spin + 32, 184, "go"), (done, 374), (done + 7, 354), (done + 16, 361), (done + 24, 360), (END, 360)), t.live(sway(16), (120, 176))))
    turn = cache(add(come(t, (0, 16), (14, 14), (land, -6), (land + 16, 0), (END, 0)), t.live(sway(11), (112, 176))))
    s = Turned(turn, cx=256, foot=436, step=[0, 8, 16, 24, 32, land, 46, 54, 62, 110, 122, 134, 146, 158, 170, END] if t.enters else 9)
    step = s.step
    breath = t.live(sway(1, 1, -0.08), (100, 172))

    # ---- the night ----
    halo_ = come(t, (0, 0.0), (land - 6, 0.0), (wake, 1.12), (wake + 20, 1), (END, 1))
    light = t.layer("halo", pivot=(256, 232), ip=land - 5 if t.enters else 0, s=B(lambda f: (100 * halo_(f) + t.live(sway(5), (110, 170))(f),) * 2, 4))
    glow(light, (256, 232), 236, "#8fa6ff", 0.30)
    for i, (x, y, r) in enumerate(((66, 126, 15), (448, 96, 18), (462, 236, 11), (48, 262, 10))):
        born = come(t, (0, 0.0), (4 + 6 * i, 0.0, "out"), (14 + 6 * i, 1.25), (24 + 6 * i, 1), (END, 1))
        g = t.layer("star", pivot=(x, y), s=B(lambda f, i=i, born=born: (born(f) * (84 + 18 * math.sin(TAU * (f / END + i * 0.27))),) * 2, [*range(0, 54, 3), *range(60, END, 9), END] if t.enters else 9),
                    r=B(lambda f, i=i: 12 * math.sin(TAU * (f / END + i * 0.3)), 9))
        g.fill(spark_path(r * 1.5, 0.3).move(x, y), "#e4ebff")

    # ---- the branch ----
    whole = [0, *range(3, 80, 2), *range(82, 132, 4), *range(136, END, 9), END] if t.enters else 9
    dip = add(come(t, (0, 0), (land, 0, "out"), (land + 6, 3.9), (land + 15, -2.6), (land + 25, 1.5), (land + 36, -0.7), (land + 48, 0.25), (land + 60, 0), (END, 0)), t.live(sway(0.5, 1, 0.1), (110, 172)))
    grows = come(t, (0, 0.0), (2, 0.0, "out"), (13, 1.05), (20, 0.98), (28, 1), (END, 1))
    # It hangs in the night: no ground, and no shadow on it.
    root_y = (lambda f: 208 * sin(dip(f)))
    size = come(t, (0, 0.0), (8, 0.0, "lin"), (10, 0.10, "lin"), (19, 0.27, "in"), (land, 0.97, "out"), (land + 12, 1), (END, 1))
    fly_x = come(t, (0, 118), (8, 118, "io"), (20, -34, "io"), (land, 0), (END, 0))
    fly_y = come(t, (0, -300), (8, -300, "lin"), (19, -262, "io"), (28, -150, "in"), (land, -4, "lin"), (land + 1, 0), (END, 0))
    bank = add(come(t, (0, 20), (10, 20), (22, -14), (land - 3, 5), (land + 8, -1.2), (land + 18, 0), (END, 0)), t.live(sway(0.8, 1, 0.2), (112, 172)))
    press = add(come(t, (0, 0), (land - 3, -0.05), (land + 5, 0.085), (land + 14, -0.025), (land + 22, 0.01), (land + 26, 0), (spin, 0), (spin + 8, -0.02), (done - 4, 0.02), (done + 8, 0), (END, 0)), lambda f: 0.013 * breath(f))
    root = pose(t, "owl", None, (256, 436), d=lambda f: (fly_x(f), fly_y(f) + root_y(f)), r=bank, k=size, squash=press, step=whole)
    air = 8 if t.enters else 0

    tail = t.layer("tail", root, pivot=(256, 420), ip=air, d=B(lambda f: (-26 * sin(turn(f)), 0), step), s=B(come(t, (0, 150), (fold, 150), (fold + 12, 94), (fold + 22, 100), (END, 100)), whole).map(lambda v: (v, 100)) if t.enters else (100, 100))
    for dx in (-24, 24, 0):
        p = poly((256 + dx - 17, 410), (256 + dx + 17, 410), (256 + dx * 1.2 + 16, 488, 15), (256 + dx * 1.2 - 16, 488, 15), r=3)
        tail.stroke(p, WING.dark, 14)
        body(tail, p, WING, w=6, edge=4)

    wood = enamel("#8a5a34")
    br = t.layer("branch", pivot=(48, 446), ip=2 if t.enters else 0, r=B(dip, whole), s=B(lambda f: (100 * grows(f), 100 * min(1, 0.4 + 0.6 * grows(f))), whole) if t.enters else (100, 100))
    b = spline((48, 440), (150, 428), (256, 436), (372, 426), (468, 438), (470, 458), (372, 452), (256, 464), (150, 456), (50, 464))
    tw = spline((390, 432), (430, 402), (448, 394), (452, 408), (424, 438))
    for p in (tw, b):
        br.stroke(p, wood.dark, 16)
        body(br, p, wood, ang=84, w=6, edge=5)
    br.stroke([spline((92, 448), (130, 444), (168, 446), closed=False), spline((330, 446), (372, 441), (408, 444), closed=False)], wood.dark, 4, o=45)
    for i, (x, y, a) in enumerate(((452, 396, 34), (84, 434, -30))):
        pops = come(t, (0, 0), (11 + 4 * i, 0, "out"), (20 + 4 * i, 118), (29 + 4 * i, 100), (END, 100))
        rustle = add(come(t, (0, 0), (land, 0, "out"), (land + 7 + 2 * i, -20), (land + 18 + 2 * i, 14), (land + 30, -8), (land + 43, 4), (land + 56, 0), (END, 0)), t.live(sway(4.5, 1, -0.1 - 0.12 * i), (112, 172)))
        g = br.group(pivot=(x, y), r=B(rustle, whole), s=B(pops, whole).map(lambda v: (v, v)) if t.enters else (100, 100))
        q = leaf(x, y, a, 46, 27)
        g.stroke(q, LEAFY.dark, 13)
        body(g, q, LEAFY, w=5, edge=3)

    # ---- the body ----
    bd = t.layer("body", root, ip=air)
    m = spline(*[(256 + 98 * math.copysign(abs(math.cos(a)) ** 0.86, math.cos(a)) * (1 - 0.10 * math.sin(a)), 298 + 138 * math.copysign(abs(math.sin(a)) ** 0.9, math.sin(a)))
                 for a in (TAU * i / 12 for i in range(12))])
    bd.stroke(m, PLUME.dark, 17)
    bd.fill(m, lin((256, 130), (256, 450), "#c9d6fb", "#9fb3ee", "#7088d6"))
    chest = t.layer("belly", root, pivot=(256, 340), ip=air, s=B(lambda f: (100 + 2.2 * breath(f), 100 + 0.8 * breath(f)), 9))
    bel = spline((256, 236), (312, 256), (326, 336), (298, 408), (256, 424), (214, 408), (186, 336), (200, 256))
    chest.paint(s.wrap(bel, 104), ("#7f95dc", 100, 9), lin((256, 236), (256, 424), "#fffdf6", "#fbeed6", "#e6c79c"))
    bits = [Path([(x - 13, y - 7) * 3, (x, y + 11, x - 11, y + 9, x + 11, y + 9), (x + 13, y - 7) * 3], False)
            for r, n in enumerate((2, 3, 4, 3, 2)) for x, y in ((256 + 32 * (c - (n - 1) / 2), 284 + 27 * r) for c in range(n))]
    chest.stroke(s.wrap(bits, 104), "#b98a5a", 6.5)

    # The wings: long feathers under a short cover. Spread they beat; folded they lie on the round of the body, the one
    # on the near side wider than the other.
    spread = come(t, (0, 1.0), (fold, 1.0, "io"), (fold + 13, -0.07), (fold + 22, 0.05), (fold + 31, 0), (END, 0))
    beat = (lambda f: math.sin(TAU * (f - 8) / 10.0) * (1 - smooth((f - land + 5) / 6))) if t.enters else (lambda f: 0.0)
    lift = come(t, (0, 0), (land - 7, 0), (land, 34), (fold + 2, 20), (fold + 12, 0), (END, 0))
    wing_step = [8, *range(9, fold + 34, 2), *range(fold + 38, END, 12), END] if t.enters else 9
    for q in (-1, 1):
        px, py = 256 + q * 83, 222

        def side(f, q=q):
            """How much of the wing is seen: the near side of the body shows more of it."""
            return 1 - 1.05 * q * sin(turn(f)) * (1 - clamp(spread(f)))

        def at(f, q=q):
            return 86 * (sin(q * 74 + turn(f)) - sin(q * 74)) + q * 5 * clamp(spread(f)), 86 * sin(PITCH) * (cos(74 + q * turn(f)) - cos(74)) - 0.7 * breath(f)
        # Spread they also reach towards us, so they look shorter.
        wg = t.null("wing", root, pivot=(px, py), d=B(at, wing_step), s=B(lambda f, side=side: (side(f) * (100 - 33 * clamp(spread(f))), 100 - 30 * clamp(spread(f))), wing_step))
        for k, (long, rest, fan) in enumerate(((164, -7, 122), (180, -3, 101), (190, 0, 81), (188, 5, 60), (118, 0, 84))):
            def way(f, q=q, rest=rest, fan=fan, k=k):
                p = spread(max(0, f - (2 if k < 4 else 0)))
                late_ = max(0, f - 0.5 * (4 - k))
                return q * (rest * (1 - clamp(p)) - fan * p - (36 * beat(late_) + lift(f)) * clamp(p)) + q * (0.8 if k < 4 else 0.4) * breath(f)
            w = t.layer("feathers", wg, pivot=(px, py), ip=air, r=B(way, wing_step))
            fe = spline(*[(px + q * x, py + y) for x, y in ((-20, 2), (8, -16), (34, 14), (40, long * 0.5), (26, long * 0.86), (6, long), (-12, long * 0.84), (-24, long * 0.45))])
            w.stroke(fe, WING.dark, 15)
            body(w, fe, WING, w=6, edge=5, ang=66)
            if k == 4:
                rows = [spline(*[(px + q * x, py + y) for x, y in ((-14, y0), (-2, y0 + 14), (10, y0 + 2), (20, y0 + 13), (32, y0 - 4))], closed=False) for y0 in (30, 60)]
                w.stroke(rows, WING.dark, 5.5, o=75)
                w.stroke([p.move(0, -5) for p in rows], "#c3d2ff", 3, o=80)
            else:
                w.stroke(spline((px + q * 10, py + 40), (px + q * 12, py + long * 0.6), (px + q * 6, py + long - 18), closed=False), WING.dark, 4.5, o=55)
    grip = come(t, (0, -10), (land - 4, -16, "in"), (land, 0), (END, 0))
    for q in (-1, 1):
        f_ = t.layer("claw", root, ip=air, d=B(lambda f: (0, grip(f)), whole) if t.enters else (0, 0))
        for k in (-1, 1, 0):
            p = ell(256 + q * 42 + k * 16, 440, 10.5, 15)
            f_.stroke(p, GOLD.dark, 13)
            body(f_, p, GOLD, w=4, edge=0.1, hi=0, lo=0)

    # ---- the head: a ball that turns ----
    nods = add(come(t, (0, 0), (land, 0, "out"), (land + 7, 19), (land + 16, -5), (land + 24, 2), (spin, 0), (spin + 14, -8), (done, -6), (done + 9, 4), (done + 18, 0), (END, 0)), lambda f: -2.2 * breath(f))
    cocks = add(come(t, (0, 0), (land, 0), (spin, 0), (spin + 9, 4), (spin + 24, 0), (done - 4, -5), (done + 7, 2.5), (done + 17, 0), (END, 0)), t.live(sway(2.6, 1, 0.03), (118, 176)))
    head = pose(t, "head", root, (256, 236), d=lambda f: (0.32 * turn(f), nods(f)), r=cocks, step=whole)
    hc, hs = (lambda f, a=0: cos(yaw(f) + a)), (lambda f, a=0: sin(yaw(f) + a))
    hk = [8, spin, *range(spin + 2, done + 24, 3), *range(done + 30, END, 9), END] if t.enters else 9
    always = range(air, END + 1)

    def shown(fn):
        """The opacity of a thing that is seen while fn(f); None: it never is, in this act."""
        if not any(fn(f) for f in always):
            return None
        return 100 if all(fn(f) for f in always) else B(lambda f: 100 if fn(f) else 0, 1)

    def half(y):
        """How wide the head is, y above or below its middle."""
        return HW * max(0.0, 1 - abs(y / HH) ** 2.5) ** (1 / 2.5)

    def on(f, x, y, back=0):
        """A point of the face, or of the nape, where the turn has taken it; past the edge it waits there."""
        a0 = math.degrees(math.asin(clamp(x / max(1, half(y)), -1, 1)))
        a = clamp(a0 + (yaw(f) + back + 180) % 360 - 180, -90, 90)
        return HX + half(y) * sin(a), HY + y + 9 * (cos(a) - cos(a0))

    # An ear tuft: one shape, carried round and leaning out from the middle.
    ear, inner = (spline((HX - 25 * k, HY - 54), (HX - 15 * k, HY - 92), (HX, HY - 130 + 26 * (1 - k), 0), (HX + 15 * k, HY - 92), (HX + 25 * k, HY - 54), (HX, HY - 54 + 16 * k)) for k in (1, 0.5))
    near = {q: shown(lambda f, q=q: hc(f, 52 * q) >= 0) for q in (-1, 1)}
    gone = {q: shown(lambda f, q=q: hc(f, 52 * q) < 0) for q in (-1, 1)}

    def tuft(g, q, o):
        return g.group(pivot=(HX, HY - 54), d=B(lambda f: (82 * hs(f, 52 * q), 7 * hc(f, 52 * q)), hk), r=B(lambda f: 17 * hs(f, 52 * q) + 1.2 * q * breath(f), hk),
                       s=B(lambda f: (100 * (0.62 + 0.38 * abs(hc(f, 52 * q))), 100), hk), o=o)

    def beak(f):
        c, n = hc(f), hs(f)
        x, w_, tip_ = HX + 112 * n, 18 * max(abs(c), 0.62), HX + 141 * n
        y = HY + 6 * (c - 1)
        return Path([(x, y - 2, x - w_ * 0.6, y, x + w_ * 0.6, y), (lerp(x, tip_, 0.5) + w_, y + 23, lerp(x, tip_, 0.3) + w_ * 1.1, y + 10, lerp(x, tip_, 0.7) + w_ * 0.8, y + 38),
                     (tip_, y + 58, tip_ + 4, y + 52, tip_ - 4, y + 52), (lerp(x, tip_, 0.5) - w_, y + 23, lerp(x, tip_, 0.7) - w_ * 0.8, y + 38, lerp(x, tip_, 0.3) - w_ * 1.1, y + 10)])
    bill = Morph(beak, hk)

    def draw_beak(g):
        g.stroke(bill, GOLD.dark, 15)
        g.fill(bill, lin((HX, HY), (HX, HY + 58), "#ffe564", "#ffb010", "#e06d08"))
        g.stroke(bill.inset(5), lin((HX, HY), (HX, HY + 44), (0, "#fffbd0", 0.95), (1, "#fffbd0", 0)), 4)
    h = t.layer("head back", head, ip=air)
    for q in (-1, 1):
        if gone[q] is not None:
            g = tuft(h, q, gone[q])
            g.stroke(ear, PLUME.dark, 25)
            g.fill(ear, lin((HX, HY - 128), (HX, HY - 34), "#465fc4", "#6680dc", "#7f98ee"))
    away = shown(lambda f: hc(f) < 0)
    if away is not None:
        draw_beak(h.group(o=away))

    ball = spline(*[(HX + HW * math.copysign(abs(math.cos(a)) ** 0.8, math.cos(a)), HY + HH * math.copysign(abs(math.sin(a)) ** 0.8, math.sin(a))) for a in (TAU * i / 16 for i in range(16))])
    h = t.layer("head", head, ip=air)
    for q in (-1, 1):
        tuft(h, q, near[q]).stroke(ear, PLUME.dark, 25)
    h.stroke(ball, PLUME.dark, 25)
    h.fill(ball, lin((HX, HY - HH), (HX, HY + HH), (0, "#a9bdf8"), (0.3, "#dbe5ff"), (0.62, "#f4f7ff"), (1, "#9db2ee")))
    for q in (-1, 1):
        g = tuft(h, q, near[q])
        g.fill(ear, lin((HX, HY - 128), (HX, HY - 34), "#5b79e6", "#7f98ee", "#a9bdf8"))
        g.group(o=B(lambda f, q=q: 100 * clamp(3 * hc(f, 52 * q) - 0.6), hk)).fill(inner, "#3c52b2")
    seen = (lambda f: hc(f, 180) > -0.62)
    if shown(seen) is not None:
        # The nape: rows of feathers, no face.
        nk = [f for f in hk if spin + 5 <= f <= done]
        nape = h.group(o=shown(seen))
        nape.fill(Morph(lambda f: spline(*[on(f, x, y, 180) for x, y in ((0, -70), (54, -62), (92, -22), (90, 24), (52, 66), (0, 80), (-52, 66), (-90, 24), (-92, -22), (-54, -62))]), nk),
                  lin((HX, HY - 70), (HX, HY + 80), "#8fa8f2", "#7690e6", "#5b75d2"))
        rows = [Morph(lambda f, y=y, e=e, n=n: spline(*[(*on(f, e * (2 * j / (2 * n) - 1), y + (15 if j % 2 else 0), 180), *(() if j % 2 else (0,))) for j in range(2 * n + 1)], closed=False), nk)
                for y, e, n in ((-44, 54, 3), (-16, 80, 4), (12, 80, 4), (40, 58, 3))]
        nape.stroke(rows, "#34458f", 6, o=B(lambda f: 100 * clamp(3 * hc(f, 180) - 0.2), nk))

    face = t.layer("face", head, ip=air, o=shown(lambda f: hc(f) > -0.72)).clip(ball)
    disc_ = Morph(lambda f: spline(*[on(f, x, y) for x, y in ((0, -38), (46, -60), (92, -40), (104, 12), (64, 62), (0, 66), (-64, 62), (-104, 12), (-92, -40), (-46, -60))]), hk)
    face.paint(disc_, ("#6a80cc", 100, 9), lin((HX - 90, HY - 60), (HX + 90, HY + 66), "#ffffff", "#f3f6ff", "#cdd9f8"))
    h = t.layer("head light", head, ip=air)
    h.stroke(ball.inset(8), lin((HX - 110, HY - 90), (HX + 90, HY + 80), (0, "#ffffff", 0.95), (0.5, "#ffffff", 0)), 5)

    # Eyes lead: they look where the head will go.
    look_x = add(come(t, (0, 0), (wake + 7, 0), (spin, -10), (spin + 14, -10, "go"), (spin + 22, 10), (done - 6, 10), (done + 4, -7), (done + 14, 0), (END, 0)), t.live(sway(7, 1, 0.05), (118, 176)))
    look_y = add(come(t, (0, 9), (land - 6, 9), (wake, 0), (END, 0)), t.live(sway(1.6, 1, 0.3), (118, 176)))
    squeezed = (lambda f: t.enters and land - 1 <= f < wake)
    ek = [8, wake - 1, wake, *range(wake + 2, done + 24, 3), *range(done + 30, END, 9), END] if t.enters else 9
    for i, q in enumerate((-1, 1)):
        winks = [(spin - 1, 8), (done + 26 + 11 * i, 9)] if t.enters else [(46 + 12 * i, 9), (122, 8)]
        pop = come(t, (0, 1.0), (wake, 0.2, "out"), (wake + 6, 1.16), (wake + 14, 0.97), (wake + 20, 1), (END, 1))

        def lid(f, winks=winks, pop=pop):
            shut = max(smooth((f - a) / 3.0) * (1 - smooth((f - a - 0.55 * n) / (0.45 * n))) for a, n in winks)
            return pop(f) * (1 - shut)
        lk = sorted({air, *([wake + v for v in range(0, 21, 2)] if t.enters else []), *[a + v for a, n in winks for v in range(0, n + 1)], END})
        a0 = math.degrees(math.asin(52 / half(0))) * q
        e = t.layer("eye", head, pivot=(0, 0), ip=air, d=B(lambda f, a0=a0: (HX + half(0) * hs(f, a0), HY - 1 + 9 * (hc(f, a0) - cos(a0))), hk), s=B(lambda f, a0=a0: (100 * max(0.02, hc(f, a0)) / cos(a0), 100), hk),
                    o=shown(lambda f, a0=a0: hc(f, a0) > 0.04))
        open_ = e.group(s=B(lambda f, lid=lid: (100 * (0.94 + 0.06 * lid(f)), 100 * max(0.08, lid(f))), lk), o=B(lambda f, lid=lid: 0 if squeezed(f) or lid(f) < 0.14 else 100, 1))
        open_.fill(ell(0, 0, 47), "#232c5c")
        open_.fill(ell(0, 0, 39.5), rad((-8, -12), 56, (0, "#fff8b0"), (0.45, "#ffd02e"), (1, "#f08a0c")))
        open_.stroke(ell(0, 0, 32), "#d8700a", 3, o=55)
        wide = come(t, (0, 100), (wake, 66, "out"), (wake + 9, 114), (spin + 8, 88), (done - 8, 88), (done + 6, 108), (done + 18, 100), (END, 100))
        pu = open_.group(d=B(lambda f: (look_x(f), look_y(f)), ek), s=B(lambda f: (wide(f) + 3 * breath(f),) * 2, ek))
        pu.fill(ell(-2 * q, 0, 22.5), "#14121f")
        pu.fill(ell(-12, -12, 10.5), "#ffffff")
        pu.fill(ell(9, 12, 5), "#ffffff", o=85)
        e.group(o=B(lambda f, lid=lid: 100 if lid(f) < 0.14 and not squeezed(f) else 0, 1)).stroke(arc(0, -4, 32, 17, 12, 168, 4), "#232c5c", 11)
        if t.enters:
            e.group(o=B(lambda f: 100 if squeezed(f) else 0, 1)).stroke(poly((q * 24, -23), (-q * 20, 0), (q * 24, 23), closed=False, r=3), "#232c5c", 12)
    draw_beak(t.layer("beak", head, ip=air, o=shown(lambda f: hc(f) >= 0)))

    if t.enters:
        def fluff(g, i):
            k = 0.85 + 0.25 * (i % 3) / 2
            q = spline((0, 21, 0), (10, 5), (11, -13), (1, -24), (-9, -14), (-10, 4)).scale(k, c=(0, 0))
            quill = spline((-4 * k, 33 * k), (0, 20 * k), (1, -10 * k), closed=False)
            g.stroke(quill, PLUME.dark, 9)
            g.stroke(q, PLUME.dark, 10)
            g.fill(q, lin((0, -22), (0, 20), "#ffffff", "#e6edff", "#b4c5f5"))
            g.stroke(quill, "#7f95dc", 3.4)
        for i, (x, y, x1, y1) in enumerate(((112, 292, 84, 390), (400, 286, 426, 372), (84, 262, 60, 330), (428, 254, 452, 316))):
            # The landing costs it a few feathers; they rock down beside it.
            t0 = land + 1 + 2 * i
            l = t.layer("fluff", pivot=(0, 0), ip=t0, op=t0 + 56, r=B(lambda f, t0=t0, i=i: (-30 if i % 2 else 30) + 38 * math.sin((f - t0) * 0.16 + i), 4, t0, t0 + 56),
                        d=B(lambda f, x=x, y=y, x1=x1, y1=y1, t0=t0, i=i: (lerp(x, x1, 1 - math.exp(-(f - t0) / 9)) + 13 * math.sin((f - t0) * 0.16 + i), lerp(y, y1, (f - t0) / 56) - 26 * math.sin(math.pi * clamp((f - t0) / 30))), 4, t0, t0 + 56),
                        s=B(lambda f, t0=t0: (100 * smooth((f - t0) / 5) * (1 - smooth((f - t0 - 42) / 14)),) * 2, 4, t0, t0 + 56))
            fluff(l, i)
        spark(t, 172, 98, 124, 38, parent=head, dur=42)
    else:
        spark(t, 172, 98, 14, 38, parent=head, dur=42)
        spark(t, 350, 312, 92, 32, parent=root, dur=42)
