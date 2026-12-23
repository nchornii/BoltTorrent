"""Uploaded in all: 100 GB, 1 TB, 10 TB. Higher each time: a balloon that sags and is lit anew, a rocket that
rolls about its own axis, a planet whose ring is knocked out of its plane by a passing moon."""
from space import *  # noqa: F403
from art import trophy
from art.air import Beat, Flex, blinks, bolts, eyes, mouth_of, trail


def cloud(t, x, y, k, d=None, squash=None, colour="#dfe9f7", parent=None, o=100, grow=None):
    """A small cloud; d(f) is where it has drifted to, squash(f) how far it is sat upon, grow(f) how much nearer it is."""
    squash, grow = squash or (lambda f: 0.0), grow or (lambda f: 1.0)
    l = t.layer("cloud", parent, pivot=(x, y + 18), d=B(d or (lambda f: (0.0, 0.0)), 4), o=o,
                s=B(lambda f: (100 * k * grow(f) * (1 + squash(f)), 100 * k * grow(f) / (1 + squash(f))), 3))
    p = spline((x - 62, y + 18, 0), (x - 70, y - 2), (x - 46, y - 18), (x - 28, y - 40), (x + 6, y - 44), (x + 28, y - 22),
               (x + 56, y - 22), (x + 70, y + 2), (x + 60, y + 18, 0))
    l.stroke(p, tone(colour, -0.32, 2.4), 9 / k)
    l.fill(p, lin((x, y - 44), (x, y + 18), "#ffffff", colour, tone(colour, -0.1, 1.6)))
    l.stroke(spline((x - 34, y - 12), (x - 18, y - 30), (x + 4, y - 33), closed=False), "#ffffff", 5, o=95)
    l.stroke(spline((x - 48, y + 9), (x - 8, y + 5), (x + 44, y + 9), closed=False), tone(colour, -0.1, 1.8), 4, o=70)
    return l


# ---- 100 GB ------------------------------------------------------------------------------------------

ENVELOPE = ((0, 32), (84, 53), (138, 112), (145, 184), (100, 266), (38, 328))


@trophy("up_100g", fit=(0.985, (256, 256)), acts=True)
def balloon(t):
    """A balloon comes floating out of the distance, the burner roars and lights it up from inside, and it hangs
    there and slowly turns."""
    neck, tilt = 328, 15
    # Everything on it is there six times round, so a sixth of a turn closes the loop.
    yaw = add(come(t, (0, -230, "go"), (112, 0), (END, 0)), lambda f: 60 * (f - (END if t.enters else 0)) / END)
    keys = Glide([*range(0, 60, 6), 60, 68, 78, 90, 104, 120, 136, 152, 166], yaw, 60) if t.enters else 12
    s = Turned(yaw, lambda f: PITCH, foot=neck, step=keys)
    dip = math.sin(math.radians(tilt))

    def at(f, r, y, az):
        a = az + yaw(f)
        return CX + r * sin(a), y + r * cos(a) * dip, cos(a)
    far = come(t, (0, 0.0, "out"), (44, 0.84), (66, 1), (END, 1))
    lift = come(t, (0, 176, "out"), (44, 20), (58, 24), (80, -13), (102, 6), (122, 0), (END, 0))
    side = come(t, (0, 70, "out"), (44, -14), (74, 6), (100, 0), (END, 0))
    bob, lull = t.live(sway(5, 1, 0.25)), t.live(sway(1.2))
    root = pose(t, "float", None, (CX, 250), d=lambda f: (side(f), lift(f) + bob(f)), k=far, r=lambda f: -0.16 * side(f) + lull(f), step=3 if t.enters else swing())
    puff = [come(t, (0, 0), (a, 0, "out"), (a + 18, 1.08), (a + 30, 1), (END, 1)) for a in (4, 10)]
    cloud(t, 82, 226, 0.78, lambda f: (come(t, (0, 60), (70, 0), (END, 0))(f) + t.live(sway(9))(f), 0), grow=puff[1])
    # The basket hangs from the bag and swings after it.
    loose = trail(lambda f: side(f) * 1.2, 0.02, 0.05, 1.0, 40) if t.enters else (lambda f: 0.0)
    lag = t.live(sway(1.6, 1, -0.12))
    hang = B(lambda f: 0.62 * loose(f) + lag(f), 3 if t.enters else swing())
    behind = t.layer("basket", root, pivot=(CX, neck), r=hang)
    roar = come(t, (0, 0.6), (50, 0.6, "out"), (60, 2.1), (76, 1.9), (94, 0.9), (112, 1), (END, 1))
    wicker, sack = enamel("#a9672f"), enamel("#d9a45a")
    dry = Turned(yaw, lambda f: tilt, foot=392, step=keys)

    def rig(g, near):
        """Six ropes and six sandbags: the half of them behind the basket, or the half in front."""
        for i in range(6):
            shows = B(lambda f, a=60 * i: 100 if (cos(a + yaw(f)) > 0) == near else 0, 1)
            if not any(shows.fn(f) for f in range(END + 1)):
                continue
            h = g.group(o=shows)
            line = Morph(frozen(lambda f, a=60 * i: poly(at(f, 33, neck + 14, a)[:2], at(f, 47, 390, a)[:2], closed=False), lambda f, o=shows: o.fn(f) > 0), keys)
            h.stroke(line, "#5b2a0c", 8)
            h.stroke(line, "#e2a76c", 3)

            def bag_at(f, a=60 * i + 30):
                x, y, z = at(f, 53, 408, a)
                return x - CX, y - 408, z
            shows = B(lambda f, at_=bag_at: 100 if (at_(f)[2] > 0) == near else 0, 1)
            held = frozen(bag_at, lambda f, o=shows: o.fn(f) > 0)
            b = g.group(pivot=(CX, 408), d=B(lambda f, h=held: h(f)[:2], keys), s=B(lambda f, h=held: (round(88 + 12 * abs(h(f)[2])), 100), keys), o=shows)
            b.stroke(poly((CX, 400), (CX, 418), closed=False), "#5b2a0c", 5)
            body(b, spline((CX, 412), (CX + 11, 425), (CX + 10, 441), (CX, 445), (CX - 10, 441), (CX - 11, 425)), sack, w=6, edge=3)
    rig(behind, False)
    dry.bowl(behind, 392, 50, BRONZE, "#5a2408", 10)
    dry.metal(behind, [(15, 368, 0), (19, 390, 0)], SILVER, up=0, down=0.2, strips=False, dark=11)
    behind.paint(dry.ring(15, 368), "#33405c", (SILVER.hi, 90, 3))
    jet = behind.group(pivot=(CX, 370), s=B(lambda f: (100 * roar(f) ** 0.45, 100 * roar(f)), 3 if t.enters else 60))
    flame(jet, CX, 370, 30, 46, seed=0.2, line=5, halo=False, cycles=4, step=5)
    basket = [(48, 394, 0), (47, 420), (40, 456, 0)]
    dry.metal(behind, basket, wicker, up=0.2, down=0.45, strips=False)
    for y in (418, 437):
        r = radius(basket)(y) + 1
        behind.stroke(dry.half(r, y), wicker.dark, 4, o=65)
        behind.stroke(dry.half(r, y + 3.5), wicker.hi, 2.4, o=45)
    dry.meridians(behind, basket, 12, 398, 454, wicker.dark, 66, 4)
    dry.lip(behind, 392, 50, BRONZE, 10)
    rig(behind, True)

    # ---- the bag
    env = t.layer("envelope", root)
    side_ = spline(*[(r, y, *([0] if i == 5 else [])) for i, (r, y) in enumerate(ENVELOPE)], closed=False).pts
    side_ = [(*side_[0][:4], 44, 32), *side_[1:]]        # the crown is round, not pointed

    def meridian(f, a):
        a = clamp((a + yaw(f) + 180) % 360 - 180, -90, 90)
        u, v = sin(a), cos(a) * dip
        return [tuple(q for i in (0, 2, 4) for q in (CX + p[i] * u, p[i + 1] + p[i] * v)) for p in side_]

    def strip(f, a0, a1):
        left, right = meridian(f, a0), Path(meridian(f, a1), False).reverse().pts
        return Path([(*left[0][:2], *right[-1][2:4], *left[0][4:]), *left[1:], *right[:-1]])

    def edge(a):
        return [tuple(q for i in (0, 2, 4) for q in (CX + p[i] * a, p[i + 1])) for p in side_]
    whole = join(Path(edge(1), False), arc(CX, neck, 38, 38 * dip, 0, 180, 4), Path(edge(-1), False).reverse())
    env.stroke(whole, "#5a1f0a", 17)
    env = t.layer("cloth", root).clip(whole)
    cream, red = "#fff3c9", "#fc4635"
    env.fill(whole, lin((110, 80), (402, 260), tone(cream, 0.03), cream, tone(cream, -0.13, 1.1, -8)))

    def seen(a, wide=15):
        return lambda f: abs((a + yaw(f) + 180) % 360 - 180) < 90 + wide
    for i in range(6):
        on = seen(60 * i)
        if any(on(f) for f in range(END + 1)):
            m = Morph(frozen(lambda f, a=60 * i: strip(f, a - 15, a + 15), on), keys)
            env.group(o=B(lambda f, on=on: 100 if on(f) else 0, 1)).paint(m, lin((110, 80), (402, 260), tone(red, 0.06), red, tone(red, -0.13, 1.1, -8)), ("#8a3a12", 55, 3))
    # The apron hangs in six swags round the widest place, a stone at the lowest point of each.
    reach, teal = radius([(r, y - r * sin(PITCH)) for r, y in ENVELOPE]), enamel("#108ab2")

    def swag(f, k, top=False):
        c = 60 * k
        pts = [(c - 30, 196), (c - 15, 219), (c, 228), (c + 15, 219), (c + 30, 196)]
        a = [clamp((c + yaw(f) + 180) % 360 - 180 + p[0] - c, -90, 90) for p in pts]
        low = [(CX + reach(p[1]) * sin(q), p[1] + reach(p[1]) * cos(q) * dip) for p, q in zip(pts, a)]
        high = [(CX + reach(176) * sin(q), 176 + reach(176) * cos(q) * dip) for q in (a[4], a[2], a[0])]
        return spline((*low[0], 0), *low[1:4], (*low[4], 0), (*high[0], 0), high[1], (*high[2], 0))
    for k in range(6):
        on = seen(60 * k, 30)
        if any(on(f) for f in range(END + 1)):
            m = Morph(frozen(lambda f, k=k: swag(f, k), on), keys)
            env.group(o=B(lambda f, on=on: 100 if on(f) else 0, 1)).paint(m, (teal.dark, 100, 7), lin((112, 176), (400, 240), *teal.fill))
    hem = arc(CX, 178, reach(178), reach(178) * dip, 0, 180, 6)
    env.stroke(hem, "#8a5a10", 11, cap=1)
    env.stroke(hem, "#ffd465", 6.5, cap=1)
    for k in range(6):
        def gem_at(f, a=60 * k):
            x, y, z = at(f, reach(222), 222, a)
            return round(x - CX, 1), round(y - 260, 1), z
        held = frozen(gem_at, lambda f, g=gem_at: g(f)[2] > 0.2)
        jewel(env.group(pivot=(CX, 260), d=B(lambda f, h=held: h(f)[:2], keys), s=B(lambda f, h=held: (round(100 * max(h(f)[2], 0.05)), 100), keys),
                        o=B(lambda f, g=gem_at: 100 if g(f)[2] > 0.2 else 0, 1)), CX, 260, 11, "#ff6539")
    # The fire seen through the cloth, light and shade.
    env.fill(whole, rad((CX, neck), 270, (0, "#fff6b0", 0.95), (0.35, "#ffb52e", 0.62), (1, "#ff7a1e", 0)), o=B(lambda f: 12 + 5 * t.live(sway(1, 2))(f) + 72 * clamp((roar(f) - 1) / 1.1), 4 if t.enters else 9))
    env.fill(whole, lin((120, 60), (400, 300), (0, "#ffffff", 0.42), (0.35, "#ffffff", 0), (0.55, "#7a2408", 0), (1, "#5a1406", 0.6)))
    env.fill(ell(190, 112, 28, 46, 28), rad((190, 112), 46, (0, "#ffffff", 0.95), (0.5, "#ffffff", 0.5), (1, "#ffffff", 0)))
    env = t.layer("line", root)
    env.stroke(whole, lin((110, 40), (400, 330), "#8f3812", "#6a240b", "#4c1606"), 8)
    collar = Turned(yaw, lambda f: tilt, foot=neck, step=keys)
    collar.metal(env, [(39, neck, 0), (31, neck + 20, 0)], BRONZE, up=0.1, down=0.4, strips=False)
    env.stroke(arc(CX, neck, 39, 39 * dip, 10, 170, 4), BRONZE.hi, 3.4, o=90)
    cloud(t, 414, 438, 1.0, lambda f: (come(t, (0, -70), (70, 0), (END, 0))(f) + t.live(sway(-8))(f), 0), grow=puff[0])
    if t.enters:
        spark(t, 168, 84, 120, 40, parent=root, dur=40)
    else:
        spark(t, 176, 78, 24, 38, parent=root, dur=40)
        spark(t, 352, 214, 112, 36, parent=root, dur=40)


# ---- 1 TB --------------------------------------------------------------------------------------------

def rocket_flame(g, x, y, w, h, step=5):
    def at(f, k=1.0, seed=0.0):
        p = flame_path(0, 0, w * k, h * k, f, seed, 0, 1.0, 4)
        long = 1 + 0.07 * math.sin(TAU * (4 * f / END + seed))
        return p.map(lambda a, b: (x + a, y - b * long))
    m = Morph(lambda f: at(f), step)
    glow(g, (x, y + h * 0.35), h * 0.9, "#ff8a1e", 0.5)
    g.paint(m, ("#b3240a", 100, 15), lin((x, y), (x, y + h), "#ffd23f", "#ff8a1e", "#ff4a16"))
    g.fill(Morph(lambda f: at(f, 0.62, 0.2), step), lin((x, y), (x, y + h * 0.6), "#fff6c4", "#ffd23f"))
    g.fill(Morph(lambda f: at(f, 0.32, 0.5), step), "#ffffff")


@trophy("up_1t", acts=True)
def rocket(t):
    """The rocket flies in from far away, rolls to face us, brakes with its nose up, and hovers on its flame."""
    axis = 32
    yaw = add(come(t, (0, -200, "go"), (64, 13), (92, -4), (116, 0), (END, 0)), t.live(sway(15)))
    keys = grid(t, yaw, 64)
    s = Turned(yaw, foot=404, step=keys)
    back = t.null("sky", pivot=(256, 256), r=axis)
    # Stars: some stand there, others pass by slowly.
    for i, (x, y, r, a) in enumerate(((70, 150, 20, 60), (424, 330, 22, 66), (46, 232, 15, 72))):
        size = add(come(t, (0, 0), (a, 0, "out"), (a + 14, 1.15), (a + 26, 1), (END, 1)), t.live(sway(0.22, 2, i / 3)))
        l = t.layer("star", back, pivot=(x, y), s=B(lambda f, z=size: (100 * z(f),) * 2, 5))
        glow(l, (x, y), r * 1.4, "#ffe9a8", 0.6)
        l.fill(spark_path(r, 0.16).move(x, y), ("#ffe38a", "#ffffff", "#bfe6ff")[i])
    if not t.enters:
        for i, (x, y, r, a, dur) in enumerate(((432, 120, 17, 6, 90), (56, 296, 16, 56, 90), (446, 210, 14, 84, 88))):
            l = t.layer("star", back, pivot=(0, 0), ip=a, op=a + dur, d=K((a, (x, y), "lin"), (a + dur, (x, y + 92))),
                        s=K((a, (0, 0), "soft"), (a + dur // 2, (100, 100), "soft"), (a + dur, (0, 0))))
            l.fill(spark_path(r, 0.16), ("#ffffff", "#bfe6ff", "#ffe38a")[i])
    far = come(t, (0, 0.0, "out"), (50, 1.03), (72, 0.985), (92, 1), (END, 1))
    way = come(t, (0, 214, "out"), (50, -16), (76, 9), (100, -2), (118, 0), (END, 0))
    nose = add(come(t, (0, 10), (34, 6), (62, -13), (88, 6), (112, -2), (132, 0), (END, 0)), t.live(sway(2.2, 1, 0.2)))
    hover = t.live(sway(5.5))
    blast = add(come(t, (0, 1.5), (34, 1.35), (56, 0.6), (74, 1.16), (96, 0.96), (112, 1), (END, 1)), t.live(sway(0.06, 2)))
    ship = pose(t, "ship", back, (256, 280), d=lambda f: (0, way(f) + hover(f)), r=nose, k=far, step=3 if t.enters else swing())
    fire = t.layer("fire", ship, pivot=(256, 392), s=B(lambda f: (100 * (0.72 + 0.28 * blast(f)), 100 * blast(f)), 3 if t.enters else swing(2)))
    rocket_flame(fire, 256, 384, 76, 126)
    red = enamel("#e8313d")
    # Four fins a quarter of a turn apart: each a blade that is thick at its root and sharp outside.
    blade = ((58, 292), (122, 346), (150, 432), (98, 410), (46, 402))

    def fin(g, az, near):
        def now(f, face):
            pts = [s.at(f, r, y, az)[:2] for r, y in blade]
            x, y, z = s.at(f, 60, 352, az)
            m = (x + face * 15 * z, y - face * 15 * sin(az + yaw(f)) * sin(PITCH))
            return spline((*pts[0], 0), pts[1], (*pts[2], 0), pts[3], (*pts[4], 0), m, k=0.5)
        shows = B(lambda f: 100 if (cos(az + yaw(f)) > 0.02) == near else 0, 1)
        if not any(shows.fn(f) for f in range(END + 1)):
            return
        for first in (1, -1):
            # The face that looks at the eye is drawn last.
            o = B(lambda f, first=first: 100 if shows.fn(f) and (sin(az + yaw(f)) >= 0) == (first > 0) else 0, 1)
            if not any(o.fn(f) for f in range(END + 1)):
                continue
            h = g.group(o=o)
            for face in (first, -first):
                p = Morph(frozen(lambda f, face=face: now(f, face), lambda f, o=o: o.fn(f) > 0), keys)
                h.stroke(p, red.dark, 15)
            for face in (first, -first):
                p = Morph(frozen(lambda f, face=face: now(f, face), lambda f, o=o: o.fn(f) > 0), keys)
                h.paint(p, lin((106, 296), (406, 430), *(("#ff8d86", "#f0323e", "#d01f2e") if face < 0 else ("#f0323e", "#c21527", "#8d0a1a"))), ("#ff9d97" if face < 0 else "#e0404a", 60, 3))
    behind = t.layer("fins behind", ship)
    for az in (180, 90, 270):
        fin(behind, az, False)
    if t.enters:
        fin(behind, 0, False)
    l = t.layer("rocket", ship)
    s.metal(l, [(43, 380, 0), (54, 404, 0)], enamel("#59657f"), up=0.1, down=0.4, strips=False)
    hull = spline((256, 26, 0), (318, 110), (340, 220), (322, 320), (300, 384, 0), (212, 384, 0), (190, 320), (172, 220), (194, 110))
    hull = join(Path(hull.pts[:5], False), arc(256, 384, 44, 9, 0, 180, 4), Path([hull.pts[5], *hull.pts[6:]], False))
    l.stroke(hull, SILVER.dark, 15)
    l.fill(hull, lin((170, 200), (342, 222), "#8392ad", "#dfe7f1", "#ffffff", "#e9eff6", "#b6c3d6", "#8b9ab4", "#66748f", "#8897b1"))
    skin = t.layer("paint", ship).clip(hull)
    cap = join(poly((120, 0), (392, 0), closed=False), arc(256, 116, 64, 64 * sin(PITCH), 0, 180, 4))
    skin.fill(cap, lin((190, 60), (322, 74), "#b81526", "#ff5a5f", "#ff8f8c", "#f0323e", "#b3101f", "#8d0718"))
    skin.stroke(arc(256, 116, 64, 64 * sin(PITCH), 0, 180, 4), SILVER.dark, 7)
    skin.stroke(arc(256, 123, 67, 67 * sin(PITCH), 0, 180, 4), "#ffffff", 4, o=70)

    def belly(f, dy=0.0):
        # A wave painted round the hull: it runs along as the hull turns.
        return spline(*[(256 + 80 * sin(a), 288 + dy + 22 * sin(a - yaw(f) + 30) + 16 * cos(a)) for a in range(-100, 101, 25)], closed=False)
    skin.fill(Morph(lambda f: Path([*belly(f).pts, (350, 400) * 3, (162, 400) * 3]), keys), lin((172, 290), (342, 310), "#0b4aa0", "#3fa6ff", "#9ae6ff", "#1a6fe0", "#0c3f9e", "#1b2475"))
    edge_ = Morph(belly, keys)
    skin.paint(edge_, (SILVER.dark, 100, 11), ("#ffd45e", 100, 5))
    ring_ = arc(256, 354, 62, 62 * sin(PITCH), 0, 180, 4)
    skin.stroke(ring_, red.dark, 14)
    skin.stroke(ring_, lin((180, 0), (332, 0), "#ff7a78", "#e8313d", "#9c0d1d"), 8)
    skin.stroke(hull.inset(8), lin((170, 80), (300, 300), (0, "#ffffff", 1), (0.5, "#ffffff", 0.25), (1, "#ffffff", 0)), 6)
    for i in range(8):
        j = s.spot(skin, 70, 144, 45 * i + 22)
        j.fill(ell(256, 144, 6), SILVER.dark)
        j.fill(ell(255, 142.5, 3), "#ffffff")
    # The window stands out of the hull: the side of its frame shows as it turns.
    c = (256, 210)

    def port_at(r, y=210):
        def now(f):
            x, yy, z = s.at(f, r, y, 0)
            return x - 256, yy - y - r * sin(PITCH), max(z, 0.05)
        return now
    shown = B(lambda f: 100 if cos(yaw(f)) > 0.12 else 0, 1)
    rim = skin.group(o=shown)
    for r in (70, 80):
        at = frozen(port_at(r), lambda f: cos(yaw(f)) > 0.12)
        g = rim.group(pivot=c, d=B(lambda f, at=at: at(f)[:2], keys), s=B(lambda f, at=at: (128 * at(f)[2], 128), keys))
        g.fill(ell(*c, 47 if r == 70 else 45), SILVER.dark if r == 70 else GOLD.dark)
    port = g
    port.fill(ell(*c, 41), lin((222, 172), (292, 244), *GOLD.fill[:7]))
    port.fill(ell(*c, 32), GOLD.dark)
    port.fill(ell(*c, 28), rad((248, 198), 46, (0, "#8fe6ff"), (0.4, "#2f8cf0"), (1, "#102a8c")))
    # Somebody is at the wheel. He sits deeper than the glass, so he moves less than the frame.
    deep = B(lambda f: (-9 * sin(yaw(f)) + 0.10 * nose(f), 0), keys)
    pilot = port.group(d=deep)
    pilot.fill(Path([(233, 226, 233, 226, 238, 216), (279, 226, 274, 216, 268, 238), (256, 238, 264, 238, 244, 238)]), lin((236, 216), (276, 238), "#ffb35a", "#e8622c"))
    pilot.fill(ell(256, 211, 21.5, 19.5), "#7a3a1c")
    pilot.fill(ell(256, 211, 18.5, 16.5), lin((244, 196), (268, 228), "#fff4e2", "#ffcf9e"))
    face = pilot.group(d=B(lambda f: (7 * sin(yaw(f)), 0), keys))
    for q in (-1, 1):
        face.fill(ell(256 + q * 12.5, 216, 3.8, 2.6), "#ff8f8f", o=80)
    thrill = come(t, (0, 1), (60, 1), (96, 0), (END, 0))
    eyes(face, (256, 209), 7.2, 3.1, 4.5, lambda f: (0, 0), blinks(104) if t.enters else blinks(46, 128), wide=lambda f: 1 + 0.25 * thrill(f), ink="#2b1230", w=3)
    mouth_of(face, 256, 216, 4.6, lambda f: 0.8 * thrill(f), ink="#2b1230", line=2.2, spans=((0, 60), (60, 8), (100, 80)))
    port.stroke(arc(*c, 20.5, 20.5, 190, 258, 3), "#ffffff", 5, o=85)
    if not t.enters:
        shine(skin, hull, hull.bbox(), 70, 128, 0.5)
    outline(t.layer("line", ship), hull, SILVER, 8, (172, 60, 340, 360))
    near = t.layer("fins", ship)
    for az in (90, 270, 180) if t.enters else (90, 270):
        fin(near, az, True)
    fin(near, 0, True)
    if t.enters:
        spark(t, 226, 92, 118, 42, parent=ship, dur=40)
    else:
        spark(t, 222, 92, 20, 40, parent=ship, dur=40)
        spark(t, 312, 250, 104, 34, parent=ship, dur=40)


# ---- 10 TB -------------------------------------------------------------------------------------------

@trophy("up_10t", acts=True)
def planet(t):
    """A ring whirls up out of nothing, a planet swells in the middle of it, and a moon comes round from behind and stays."""
    c, R = (256, 256), 142
    lull = t.live(sway(1))
    # How far the pole leans to the eye: the ring is seen from above at first and lies down round the planet.
    lean = add(come(t, (0, 62), (24, 58), (66, 11, "io"), (90, 19.5), (110, 17), (END, 17)), t.live(sway(4)))
    roll = add(come(t, (0, 6), (66, -21), (92, -15.5), (112, -17), (END, -17)), t.live(sway(2.4, 1, 0.2)))
    yaw = add(come(t, (0, -330, "go"), (118, 0), (END, 0)), t.live(sway(17)))
    keys = Glide([*range(0, 72, 6), 72, 80, 90, 102, 116, 132, 148, 164], None, 60) if t.enters else swing()
    wide = come(t, (0, 0.0, "out"), (46, 1.03), (62, 0.985), (78, 1), (END, 1))
    big = come(t, (0, 0.0), (14, 0.0, "out"), (50, 1.05), (66, 0.98), (82, 1), (END, 1))
    far_ = t.layer("halo", pivot=c, s=B(lambda f: (100 * big(f) + 3 * lull(f),) * 2, 5 if t.enters else swing()))
    glow(far_, c, 246, "#ff9d3e", 0.42)
    root = t.null("planet", pivot=c, d=B(lambda f: (0, 5 * t.live(sway(1, 1, 0.3))(f)), keys), r=B(roll, 3 if t.enters else swing()), s=(86, 86))
    flat = (lambda f: sin(lean(f)))
    size = B(lambda f: (100 * wide(f), 100 * wide(f) * flat(f)), 3 if t.enters else swing())
    # Ten stones on ten places: a tenth of a turn, twice, closes the loop.
    run = add(come(t, (0, -300, "go"), (130, 0), (END, 0)), lambda f: 72 * (f - (END if t.enters else 0)) / END)

    def half(a0, r1, r2, lap=0):
        return join(arc(*c, r1, r1, a0 - lap, a0 + 180 + lap, 6), arc(*c, r2, r2, a0 + 180 + lap, a0 - lap, 6))

    def ring_half(name, a0):
        # A circle seen at an angle is a circle made flat: one scale tips the whole ring. It is a plate with a side.
        l = t.layer(name, root)
        lap = 0 if a0 else 2                 # the front half laps over the back one, or a hair of light shows between them
        g = l.group(pivot=c, s=size, d=B(lambda f: (0, 9 * wide(f) * cos(lean(f))), keys))
        g.fill(half(a0, 281, 199, lap), "#7a3a04")
        g = l.group(pivot=c, s=size)
        g.fill(half(a0, 280, 200, lap), GOLD.dark)
        g.fill(half(a0, 270, 237, lap), lin((0, 100), (512, 420), "#fff2a0", "#f0ae3c", "#ffe68c", "#fff9cf", "#f3b845", "#d98b22", "#ffe17a"))
        g.fill(half(a0, 254, 250), "#a85510", o=75)
        g.fill(half(a0, 230, 210, lap), lin((0, 100), (512, 420), "#bff6ff", "#4fb4e6", "#d8fbff", "#7fd6f5", "#2f86cf", "#a6ecff"))
        g.stroke(arc(*c, 266, 266, a0 + 4, a0 + 176, 8), "#fffbd8", 3.4, o=85)

    def rocks(name, front):
        for i in range(10):
            def ang(f, i=i):
                return 36 * i + 20 + run(f)
            here = B(lambda f, ang=ang: 100 if (sin(ang(f)) > 0) == front and wide(f) > 0.3 else 0, 1)
            if not any(here.fn(f) for f in range(END + 1)):
                continue
            k = 0.98 if i % 2 else 0.8
            pace = [*range(0, 90, 4), *range(90, END, 8)] if t.enters else 9
            l = t.layer(name, root, pivot=(0, 0), d=B(frozen(lambda f, ang=ang: (c[0] + 253 * wide(f) * cos(ang(f)), c[1] - 4 + 253 * wide(f) * flat(f) * sin(ang(f))), lambda f, h=here: h.fn(f) > 0), pace),
                        s=B(lambda f, ang=ang, k=k: (100 * k * min(wide(f), 1) * (1 + 0.2 * sin(ang(f))),) * 2, pace), o=here)
            col = ("#ff245c", "#54dcff")[i % 2]
            g = poly((-11, -4), (-4, -12), (6, -11), (12, -2), (5, 11), (-7, 9))
            l.stroke(g, GOLD.dark, 9)
            l.fill(g, lin((-10, -10), (10, 10), tone(col, 0.18, 0.6), col, tone(col, -0.2)))
            l.fill(poly((-11, -4), (-4, -12), (0, -2)), "#ffffff", o=70)

    # The moon goes round on an ellipse with the planet in its focus: it stands where it is farthest out.
    e_, half_axis = 0.25, 178
    clock = add(come(t, (0, -196), (46, -196, "out"), (112, 9), (138, -2), (156, 0), (END, 0)), t.live(sway(7, 1, 0.1)))
    small = come(t, (0, 0.0), (48, 0.0, "out"), (72, 1), (END, 1))

    def moon_at(f):
        m = a = math.radians(clock(f) + 180)
        for _ in range(8):
            a -= (a - e_ * math.sin(a) - m) / (1 - e_ * math.cos(a))
        u, v = -half_axis * (math.cos(a) - e_), -half_axis * math.sqrt(1 - e_ * e_) * math.sin(a)
        return u * 0.74 + v * 0.60, -u * 0.68 + v * 0.62

    def moon(name, t0, t1):
        l = t.layer(name, pivot=(0, 0), ip=t0, op=t1, d=B(lambda f: tuple(round(a + b, 1) for a, b in zip(c, moon_at(f))), 3 if t.enters else swing()), s=B(lambda f: (100 * small(f),) * 2, 3))
        l.fill(ell(0, 0, 33), "#3a3f78")
        l.fill(ell(0, 0, 26), rad((-7, -8), 34, (0, "#f4f6ff"), (0.5, "#b9c2ee"), (1, "#6d78c0")))
        for az, h, r in ((-22, -9, 6.5), (24, -4, 5), (-4, 11, 7.5), (38, 11, 3.5), (-58, 6, 4)):
            q = math.sqrt(26 * 26 - h * h)
            turn = (lambda f, az=az: az + 1.3 * yaw(f) if not t.enters else az)
            p = l.group(pivot=(0, h), d=B(lambda f, turn=turn, q=q: (q * sin(turn(f)), 0), swing()), s=B(lambda f, turn=turn: (100 * max(cos(turn(f)), 0.1), 100), swing()))
            p.fill(ell(0, h, r), "#6d78bd")
            p.stroke(arc(0, h, r - 0.6, r - 0.6, 20, 160, 3), "#ffffff", 2.2, o=80)
    if t.enters:
        moon("moon behind", 46, 108)
    ring_half("ring back", 180)
    rocks("rock back", False)

    # ---- the ball: its pole leans to the eye as the ring does
    hub = t.null("ball", root, pivot=c, s=B(lambda f: (100 * big(f),) * 2, 3 if t.enters else 60))
    ball = t.layer("ball", hub)
    b = ell(*c, R)
    ball.stroke(b, "#7d2c12", 17)
    ball.fill(b, rad((204, 196), 236, (0, "#fff6c4"), (0.3, "#ffd267"), (0.58, "#f59b3a"), (0.82, "#d9602a"), (1, "#8c2a3c")))
    skin = t.layer("bands", hub).clip(b)

    def lat(f, h, amp=0.0, m=3, ph=0.0):
        """The circle at height h above the middle (down is positive), as much of it as is seen."""
        r, p = math.sqrt(R * R - h * h), lean(f)
        edge_ = math.degrees(math.acos(clamp(h * sin(p) / (r * cos(p)), -1, 1)))
        out = []
        for i in range(-4, 5):
            a = edge_ * i / 4
            out.append((c[0] + r * 1.02 * sin(a), c[1] + (h + amp * sin(m * (a - yaw(f)) + ph)) * cos(p) + r * 1.02 * cos(a) * sin(p)))
        return out

    def belt(h0, h1, col, o, amp, m, ph):
        def at(f):
            return Path([*spline(*lat(f, h0, amp, m, ph), closed=False).pts, *spline(*reversed(lat(f, h1, amp, m, ph + 60)), closed=False).pts])
        skin.fill(Morph(at, keys), col, o=o)
    belt(-131, -112, "#c94a2c", 80, 2, 3, 20)
    belt(-86, -68, "#fff2c0", 85, 3, 3, 110)
    belt(-54, -30, "#dd5b33", 78, 4, 2, 0)
    belt(-7, 15, "#1f9fae", 82, 4, 2, 150)
    belt(40, 54, "#fff0b0", 70, 3, 3, 70)
    belt(74, 112, "#a83248", 78, 3, 3, 45)
    # Storms cross the face; the great one has an eye.
    for a0, h, r, col, rim in ((-34, -19, 26, "#ff5a3c", "#fff0c0"), (46, -80, 13, "#ffe08a", "#b8452a"), (150, -40, 17, "#fff6d0", "#e8763a"), (232, 30, 15, "#ffe08a", "#b8452a")):
        q = math.sqrt(R * R - h * h)

        def spot_at(f, a0=a0, h=h, q=q):
            a, p = a0 + yaw(f), lean(f)
            return round(q * sin(a), 1), round(h * cos(p) + q * cos(a) * sin(p), 1), cos(a) * cos(p) - h / R * sin(p)
        if all(spot_at(f)[2] <= 0.05 for f in range(END + 1)):
            continue
        held = frozen(spot_at, lambda f, g=spot_at: g(f)[2] > 0.05)
        s = skin.group(pivot=c, d=B(lambda f, g=held: g(f)[:2], keys), s=B(lambda f, g=held, a0=a0: (100 * max(abs(cos(a0 + yaw(f))), 0.08) if g(f)[2] > 0.05 else 8, 100), keys),
                       o=B(lambda f, g=spot_at: 100 if g(f)[2] > 0.05 else 0, 1))
        s.fill(ell(*c, r * 1.62, r * 0.98), rim, o=90)
        s.fill(ell(*c, r * 1.34, r * 0.75), col)
        s.stroke(arc(*c, r * 0.9, r * 0.42, 150, 380, 4), mix(col, "#ffffff", 0.55), 3.6, o=90)
        s.fill(ell(*c, r * 0.42, r * 0.2), mix(col, "#7a1420", 0.55))
    # The light does not lean with the ball: it comes from the upper left.
    light = t.layer("light", hub).clip(b)
    light.fill(b, rad((200, 190), 240, (0, "#ffffff", 0.42), (0.28, "#ffffff", 0), (0.58, "#5a1430", 0), (1, "#3a0a34", 0.8)))
    dim = t.layer("shadow of the ring", root).clip(b)
    if t.enters:
        dim.tr["o"] = B(lambda f: 100 * clamp((big(f) - 0.8) / 0.2), 4)
    cast = dim.group(pivot=c, d=(0, 26), s=size)
    cast.fill(half(0, 262, 214), "#4a1030", o=34)
    light2 = t.layer("rim", hub).clip(b)
    light2.stroke(arc(*c, R - 8, R - 8, -8, 92), "#ff8a5c", 10, o=75)
    light2.stroke(arc(*c, R - 10, R - 10, 180, 274, 5), "#fffce0", 8, o=90)
    light2.fill(ell(198, 178, 26, 15, -38), "#ffffff", o=62)
    t.layer("edge", hub).stroke(b, lin((150, 150), (360, 380), "#c9601a", "#a03c1c", "#5e1c2c"), 8)
    ring_half("ring front", 0)
    rocks("rock front", True)
    moon("moon", 108 if t.enters else 0, END)
    if t.enters:
        spark(t, 196, 168, 116, 44, parent=root, dur=40)
    else:
        spark(t, 196, 168, 22, 42, parent=root, dur=40)
        spark(t, 336, 316, 108, 38, parent=root, dur=40)
