"""Two years, three years, ten torrents saved, a hundred nights. A house is put up in the oak; an island comes up
from far below and gets its golden crown; a lighthouse is pulled out of its rock like a telescope."""
from art import trophy
from art.beasts import drop, part
from art.nature import BUOY_RED, BUOY_WHITE, Few, Sparse, beside, buoy, clump, cloud, deep, limb, riding, wood
from space import *  # noqa: F403


PINE = ("#0b4f4a", "#1c8069", "#3cb588", "#a4f0ac")


def blown(t, name, x, y, t0, life, to, colour, dark, k=1.0, seed=0, parent=None):
    """A leaf torn off by the wind: it turns over on its way to the point `to`, and is gone there."""
    def at(f):
        q = (f - t0) / life
        return lerp(x, to[0], q ** 0.8) + 14 * math.sin(q * 7 + seed), lerp(y, to[1], q ** 1.5) + 11 * math.sin(q * 8 + seed * 2)
    l = t.layer(name, parent, pivot=(0, 0), ip=t0, op=t0 + life, d=B(at, 4, t0, t0 + life), r=B(lambda f: 50 * seed + 380 * (f - t0) / life * (1 if seed % 2 else -1), 6, t0, t0 + life),
                s=B(lambda f: (100 * k * smooth((f - t0) / 5) * (1 - smooth((f - t0 - life + 9) / 9)),) * 2, 3, t0, t0 + life))
    q = leaf(0, 13, 0, 27, 16)
    l.stroke(q, dark, 7)
    l.fill(q, colour)
    return l


@trophy("veteran_2", fit=(0.965, (256, 498)), acts=True)
def tree_house(t):
    """In its second year the oak gets a tenant. The house is put up before our eyes: floor, walls, the roof dropped on
    top, the ladder let down, sign and swing; then the light goes on and somebody looks out."""
    grass, bark, plank, roof = enamel("#58b947"), enamel("#8a5a34"), enamel("#d2924e"), enamel("#d8453a")
    up, floor, walls, land, lets, light = 8, 27, 35, 55, 60, 82
    yaw = add(come(t, (0, -34), (up, -34, "out"), (50, 6), (72, 0), (END, 0)), t.live(sway(15)))
    s = Turned(yaw, cx=256, foot=432, step=grid(t, yaw, 40))
    far, step = sin(PITCH), s.step

    # ---- the hill ----
    swell_ = come(t, (0, 0.0, "out"), (13, 1.05), (21, 0.98), (31, 1), (END, 1))
    shadow_of(t, 486, 184).tr["s"] = B(lambda f: (100 * swell_(f), 14 * swell_(f)), 3)
    hill = t.layer("hill", pivot=(256, 484), s=B(lambda f: (100 * (0.3 + 0.7 * swell_(f)) if swell_(f) > 0.01 else 0, 100 * swell_(f)), 2 if t.enters else 9))
    h = spline((48, 476, 0), (94, 432), (176, 406), (256, 398), (336, 406), (418, 432), (464, 476, 0), (256, 492))
    hill.stroke(h, grass.dark, 16)
    hill.fill(h, lin((160, 400), (330, 490), "#7fdc58", "#58b947", "#2e9a3c"))
    hill.stroke(spline((84, 450), (118, 428), (182, 413), (256, 406), (330, 413), closed=False), lin((92, 440), (330, 409), (0, "#ffffff", 0.2), (0.3, "#ffffff", 0.75), (1, "#ffffff", 0)), 5)
    for x, y, z in ((98, 458, 44), (150, 436, 18), (206, 466, 84), (330, 470, 84), (372, 438, 18), (418, 458, 44)):
        riding(hill, s, x, y, z).stroke(svg(f"M{x - 9} {y} L{x - 5} {y - 15} L{x} {y} L{x + 5} {y - 18} L{x + 10} {y}")[0], grass.dark, 5, o=75)
    for x, y, r, z in ((128, 462, 9, 60), (394, 464, 9, 62), (296, 476, 7, 100)):
        d = riding(hill, s, x, y, z)
        d.fill(star(x, y, r * 1.5, r * 0.75, 6, round_out=5), "#ffffff")
        d.fill(ell(x, y, r * 0.5), "#ffb400")

    # ---- the tree ----
    tall = come(t, (0, 0.0), (up, 0.0, "out"), (up + 16, 1.05), (up + 25, 0.98), (up + 34, 1), (END, 1))
    thin = come(t, (0, -0.3), (up, -0.3, "out"), (up + 18, 0.03), (up + 27, 0), (land, 0, "out"), (land + 4, 0.05), (land + 11, -0.012), (land + 19, 0.008), (land + 28, 0), (END, 0))
    lean = add(come(t, (0, 0), (up, 0.0), (22, -0.05), (34, 0.03), (48, -0.012), (land, 0), (land + 8, 0.018), (land + 20, -0.012), (land + 33, 0), (END, 0)), t.live(sway(0.012, 1, -0.1)))
    whole = [0, *range(up, 100, 2), *range(100, END, 9), END] if t.enters else 9
    tree = pose(t, "tree", None, (256, 432), lean=lean, squash=thin, k=tall, step=whole)

    def heap(name, cx, cy, rx, ry, z, seed, born, dl=0.0, n=9):
        """A ball of leaves at the depth z. It swells out of its bough, and rustles when the roof comes down."""
        size = come(t, (0, 0.0), (born, 0.0, "out"), (born + 10, 1.09), (born + 18, 0.97), (born + 26, 1), (land + 2, 1), (land + 8, 1.05), (land + 17, 0.98), (land + 27, 1), (END, 1))
        at = deep(s, z).at
        rx_, ry_ = (t.live(sway(a, 1, p), (90, 172)) for a, p in ((2.6, seed * 0.13), (2.2, seed * 0.17 + 0.2)))

        def place(f):
            p = at(f, cx, cy)
            return p[0] - cx + rx_(f), p[1] - cy + ry_(f)
        fr = [born, *range(born + 2, born + 28, 3), *range(land, land + 30, 4), *range(land + 38, END, 9), END] if t.enters else 9
        l = t.layer(name, tree, pivot=(cx, cy), ip=born if t.enters else 0, d=B(place, fr), s=B(lambda f: (100 * max(size(f), 0),) * 2, fr), r=B(t.live(sway(1.4, 1, seed * 0.21)), 9))
        clump(l, cx, cy, rx, ry, seed, n, [tone(c, dl) for c in PINE], yaw=yaw, step=step)
    heap("leaves back l", 146, 210, 80, 68, -44, 3, 10, -0.05)
    heap("leaves back r", 362, 208, 80, 68, -48, 7, 11, -0.05)
    heap("leaves l", 162, 136, 90, 72, -10, 21, 12, -0.012)
    heap("leaves r", 348, 134, 88, 72, -16, 25, 14, -0.02)

    tr = t.layer("trunk", tree)
    trunk = spline((176, 436, 0), (208, 410), (220, 366), (222, 300), (230, 230), (256, 210), (282, 230), (290, 300), (292, 366), (304, 410), (336, 436, 0), (292, 426), (256, 440), (220, 426))
    trunk = deep(s, lambda x, y: 26 * clamp((y - 370) / 60) * clamp(abs(x - 256) / 60))(trunk)
    boughs = [(limb((240, 372, 17), (206, 322, 13), (168, 286, 10), (116, 258, 5)), (240, 372), 40), (limb((272, 372, 17), (306, 322, 13), (346, 286, 10), (398, 254, 5)), (272, 372), 44)]
    arms = [deep(s, lambda x, y, r=r, z=z: z * clamp(math.hypot(x - r[0], y - r[1]) / 150))(p) for p, r, z in boughs]
    tr.stroke([*arms, trunk], bark.dark, 16)
    hi, mid, lo = bark.fill
    for p in (*arms, trunk):
        tr.fill(p, lin((190, 250), (350, 440), mix(hi, bark.hi, 0.35), hi, mid, lo, mix(lo, bark.dark, 0.3)))
    girth = 36
    tr.stroke(spline((206, 418), (225, 374), (229, 318), closed=False), bark.hi, 4, o=70)
    tr.stroke([deep(s, 30)(q) for q in (spline((188, 310), (160, 290), (124, 268), closed=False), spline((320, 316), (346, 296), (384, 272), closed=False))], bark.hi, 4, o=60)
    tr.stroke([s.wrap(q, girth) for q in (spline((282, 402), (278, 366), (280, 330), closed=False), spline((236, 414), (243, 388), closed=False), spline((262, 424), (266, 410), closed=False))], bark.dark, 5.5, o=65)

    # ---- the house: a true box under a true roof ----
    front_z, eave_z, back_z, deck_z = 48, 66, -62, 76

    def corner(x, y, z, z0):
        """A corner drawn at (x, y) on the plane z0, moved back to z."""
        return lambda f: s.xyz(f, x - 256, y - z0 * far, z)

    def quad(*corners):
        return s.morph(lambda f: Path([(*c(f),) * 3 for c in corners]))

    def seam(a, b):
        return s.morph(lambda f: Path([(*a(f),) * 3, (*b(f),) * 3], False))
    wide = come(t, (0, 0.0), (floor, 0.0, "out"), (floor + 9, 1.07), (floor + 16, 0.98), (floor + 23, 1), (END, 1))
    thud = come(t, (0, 0), (land, 0, "out"), (land + 4, 9), (land + 11, -4), (land + 19, 1.6), (land + 28, 0), (END, 0))
    deck = t.null("deck", tree, pivot=(256, 290), d=B(lambda f: (0, thud(f)), whole), s=B(lambda f: (100 * wide(f), 100 * smooth((f - floor) / 5) if t.enters else 100), whole))

    dk = t.layer("deck", deck)
    x0, x1, y0, y1 = 136, 376, 276, 299
    face = deep(s, deck_z)(rrect(x0, y0, x1 - x0, y1 - y0, 6))
    for x, shade in ((x0, bark.fill[1]), (x1, bark.fill[2])):
        side = quad(corner(x, y0, deck_z, deck_z), corner(x, y0, back_z, deck_z), corner(x, y1, back_z, deck_z), corner(x, y1, deck_z, deck_z))
        dk.paint(side, (bark.dark, 100, 14), shade)
    top_ = quad(corner(x0, y0, deck_z, deck_z), corner(x0, y0, back_z, deck_z), corner(x1, y0, back_z, deck_z), corner(x1, y0, deck_z, deck_z))
    dk.paint(top_, (bark.dark, 100, 14), mix(bark.fill[0], "#e8b06c", 0.5))
    dk.paint(face, (bark.dark, 100, 14), lin((140, 276), (370, 300), *bark.fill), (bark.hi, 40, 3))
    dk.stroke([deep(s, deck_z)(poly((x, y0 + 5), (x, y1 - 4), closed=False)) for x in (176, 216, 256, 296, 336)], bark.dark, 4, o=60)

    raised = come(t, (0, 0.0), (walls, 0.0, "out"), (walls + 11, 1.10), (land - 2, 0.97), (land, 1.0, "out"), (land + 4, 0.90), (land + 11, 1.02), (land + 19, 0.99), (land + 28, 1), (END, 1))
    hs = t.layer("house", deck, pivot=(256, 272), ip=walls if t.enters else 0, s=B(lambda f: (100 * (1 + 0.35 * (1 - raised(f)) * (raised(f) > 0.5)), 100 * raised(f)), [walls, *range(walls + 2, 100, 2), END] if t.enters else 9))
    F = deep(s, front_z)
    low = 273
    if t.enters:
        # As long as it has no roof we look into it.
        hs.paint(quad(*[corner(256 + sx * 82, 162, z, front_z) for sx, z in ((-1, front_z), (-1, back_z + 14), (1, back_z + 14), (1, front_z))]), (plank.dark, 100, 14), lin((180, 140), (330, 164), "#7a4526", "#40200f"))
    for sx, light_ in ((-1, 0.18), (1, -0.42)):
        x_top, x_low = 256 + sx * 82, 256 + sx * 76
        side = quad(corner(x_top, 162, front_z, front_z), corner(x_top, 162, back_z + 14, front_z), corner(x_low, low, back_z + 14, front_z), corner(x_low, low, front_z, front_z))
        c = mix(plank.fill[1], plank.hi, light_) if light_ > 0 else mix(plank.fill[1], plank.dark, -light_)
        hs.paint(side, (plank.dark, 100, 14), c)
        hs.stroke([seam(corner(256 + sx * lerp(82, 76, k), lerp(162, low, k), front_z, front_z), corner(256 + sx * lerp(82, 76, k), lerp(162, low, k), back_z + 14, front_z)) for k in (0.25, 0.45, 0.65, 0.85)], plank.dark, 4, o=55)
    wall = F(poly((174, 162), (338, 162), (332, low), (180, low), r=4))
    hs.paint(wall, (plank.dark, 100, 14), lin((180, 170), (330, 270), *plank.fill), (plank.hi, 60, 3))
    hs.stroke([F(poly((179, y), (334, y), closed=False)) for y in (188, 209, 230, 251)], plank.dark, 4.5, o=55)
    hs.fill(wall, lin((256, 156), (256, 214), (0, "#4a1430", 0.55), (1, "#4a1430", 0)))
    door = join(arc(290, 220, 27, 29, 180, 360, 5), poly((317, low - 1), (263, low - 1), closed=False))
    hs.paint(F(door), (plank.dark, 100, 14), lin((264, 194), (316, 282), "#d07c42", "#a45428", "#743416"))
    hs.stroke([F(poly((281, 196), (281, 270), closed=False)), F(poly((299, 196), (299, 270), closed=False))], "#4d1f0c", 4, o=70)
    hs.stroke(F(arc(290, 220, 22, 24, 190, 280, 3)), "#f0a868", 3, o=70)
    hs.fill(F(ell(273, 242, 5)), GOLD.fill[1])

    # The window, and who lives behind it.
    on = come(t, (0, 0.0), (light, 0.0, "hold"), (light + 2, 1.0), (light + 5, 0.3), (light + 9, 1), (END, 1)) if t.enters else (lambda f: 1.0)
    warm = add(come(t, (0, 0.0), (light, 0.0, "hold"), (light + 3, 1.0), (light + 6, 0.4), (light + 16, 1), (END, 1)), t.live(sway(0.12, 1, 0.2)))
    pane = rrect(189, 194, 54, 54, 9)
    wk = [light - 1, *range(light, light + 18, 2), 110, 128, 146, 163, END] if t.enters else 9
    hs.fill(F(pane), B(lambda f: mix("#2b437c", "#ffcb4a", on(f)), wk) if t.enters else "#ffcb4a")
    hs.fill(F(pane), rad((216, 240), 36, (0, "#ffffff", 0.9), (1, "#ffe27a", 0)), o=B(lambda f: 90 * clamp(warm(f)), wk))
    halo_ = t.layer("glow", deck, pivot=(0, 0), ip=light if t.enters else 0, d=B(lambda f: F.at(f, 216, 224), step), o=B(lambda f: 80 * clamp(warm(f)), wk))
    glow(halo_, (0, 0), 92, "#ffd45c", 0.55)
    room = t.layer("tenant", deck, pivot=(256, 272), ip=light + 4 if t.enters else 0).clip(F(pane))
    look0 = light + 8
    peeps = come(t, (0, 48), (look0, 48, "out"), (look0 + 10, -5), (look0 + 17, 2), (look0 + 24, 0), (END, 0))
    side_ = add(come(t, (0, 0), (look0 + 8, 0), (look0 + 15, -1), (look0 + 24, -1), (look0 + 32, 0.7), (look0 + 44, 0), (END, 0)), t.live(sway(1, 1, 0.12), (130, 176)))
    fur, cap_ = enamel("#e07f35"), enamel("#3f7be8")
    fr = [light + 4, *range(look0, look0 + 48, 3), *range(look0 + 54, END, 9), END] if t.enters else 9
    deepin = deep(s, 26)
    g = room.group(pivot=(290, 240), s=(80, 80), d=B(lambda f: (deepin.at(f, 216, 240)[0] - 290 + 2.5 * side_(f), peeps(f) - 14 + 1.0 * math.sin(TAU * 2 * f / END)), fr), r=B(lambda f: 5 * side_(f), fr))
    for sx in (-1, 1):
        ear = Path([(290 + sx * 8, 226, 290 + sx * 8, 226, 290 + sx * 10, 214), (290 + sx * 21, 202) * 3, (290 + sx * 24, 232, 290 + sx * 26, 218, 290 + sx * 24, 232)])
        g.paint(ear, (fur.dark, 100, 10), fur.fill[1])
    head = spline((290, 215), (312, 223), (319, 242), (310, 260), (290, 266), (270, 260), (261, 242), (268, 223))
    g.paint(head, (fur.dark, 100, 11), lin((270, 218), (310, 262), *fur.fill))
    face = g.group(d=B(lambda f: (6 * side_(f) + 0.12 * yaw(f), 0), fr))
    face.fill([ell(281, 253, 11, 9), ell(299, 253, 11, 9)], "#ffe6c4")
    lids_ = (look0 + 28,) if t.enters else (44, 118, 131)

    def shut(f):
        return max(smooth((f - a) / 3) * (1 - smooth((f - a - 4) / 4)) for a in lids_)
    winks = sorted({0, END, *[a + k for a in lids_ for k in (0, 2, 3, 5, 7, 8)]})
    for sx in (-1, 1):
        e = face.group(pivot=(290 + sx * 12, 240), s=B(lambda f: (100, 100 - 90 * shut(f)), winks))
        e.fill(ell(290 + sx * 12, 240, 8.2, 9.4), "#2a1420")
        e.fill(ell(290 + sx * 12 - 2.6, 236, 3.2), "#ffffff")
    face.fill(ell(290, 249, 4.4, 3.2), "#7a2a24")
    cap = spline((266, 226, 0), (276, 206), (300, 196), (326, 206), (334, 226, 0), (318, 216), (312, 226, 0), (290, 219))
    tip = g.group(pivot=(300, 206), r=B(lambda f: -14 * side_(max(0, f - 3)), fr))
    tip.paint(cap, (cap_.dark, 100, 10), lin((270, 200), (330, 230), *cap_.fill))
    g.stroke(spline((267, 225), (290, 217), (313, 225), closed=False), cap_.dark, 15)
    g.stroke(spline((267, 225), (290, 217), (313, 225), closed=False), "#ffffff", 7)
    tip.paint(ell(333, 228, 6), (cap_.dark, 100, 8), "#ffffff")

    fs = t.layer("window", deck, pivot=(256, 272), ip=walls if t.enters else 0, s=hs.tr["s"])
    fs.stroke(F(pane), plank.dark, 16)
    fs.stroke(F(pane), plank.fill[0], 5)
    sill = F(rrect(180, 249, 72, 13, 5))
    fs.paint(sill, (roof.dark, 100, 12), lin((184, 246), (248, 260), *roof.fill), (roof.hi, 60, 3))
    for i, x in enumerate((194, 209, 224, 239)):
        # Something is in flower on the sill.
        c = riding(fs, s, x, 246, front_z + 6)
        c.fill(ell(x, 247, 7.5, 5), "#1c8069")
        c.fill(ell(x, 245, 4.4), ("#ffffff", "#ffd23f")[i % 2])

    # ---- the roof comes down on it ----
    ks = come(t, (0, 0.0), (land - 17, 0.0, "lin"), (land - 14, 0.35, "in"), (land, 1), (END, 1))
    high = come(t, (0, -76), (land - 17, -76, "lin"), (land - 14, -78, "in"), (land, 0, "out"), (land + 4, 10), (land + 11, -4), (land + 19, 1), (land + 28, 0), (END, 0))
    tip_ = come(t, (0, 14), (land - 14, 14), (land, -3, "out"), (land + 6, 2.5), (land + 14, -1), (land + 22, 0), (END, 0))
    rf = t.layer("roof", deck, pivot=(256, 130), ip=land - 17 if t.enters else 0, d=B(lambda f: (0, high(f)), whole), r=B(tip_, whole), s=B(lambda f: (100 * ks(f),) * 2, whole))
    gable = F(poly((256, 80), (350, 166), (162, 166), r=4))
    rf.paint(gable, (plank.dark, 100, 13), lin((170, 100), (340, 170), *plank.fill))
    rf.fill(gable, lin((256, 88), (256, 146), (0, "#4a1430", 0.5), (1, "#4a1430", 0)))
    rf.paint(F(ell(256, 138, 14)), (plank.dark, 100, 11), B(lambda f: mix("#2b437c", "#ffe07a", on(f)), wk) if t.enters else "#ffe07a")
    rf.stroke([F(poly((256, 125), (256, 151), closed=False)), F(poly((243, 138), (269, 138), closed=False))], plank.dark, 4)
    ridge, eaves = (256, 60), 168
    for sx in (-1, 1):
        # Its two slopes run back from the front edge; courses of tiles on them.
        ex = 256 + sx * 126
        slope = quad(corner(*ridge, eave_z, eave_z), corner(*ridge, back_z, eave_z), corner(ex, eaves, back_z, eave_z), corner(ex, eaves, eave_z, eave_z))
        rf.paint(slope, (roof.dark, 100, 14), roof.fill[0] if sx < 0 else roof.fill[1])
        for i in range(1, 5):
            k = i / 5
            a, b = corner(256 + sx * 126 * k, lerp(60, eaves, k), eave_z, eave_z), corner(256 + sx * 126 * k, lerp(60, eaves, k), back_z, eave_z)
            rf.stroke(seam(a, b), roof.dark, 4.5, o=55)
        rf.stroke(seam(corner(256 + sx * 6, 66, 6, eave_z), corner(256 + sx * 120, eaves - 5, 6, eave_z)), roof.dark, 4, o=40)
    R = deep(s, eave_z)
    slabs = poly((256, 60), (382, 168), (366, 194), (256, 102), (146, 194), (130, 168), r=6)
    rf.paint(R(slabs), (roof.dark, 100, 15), lin((150, 90), (370, 190), *roof.fill), (roof.hi, 70, 4))
    for sx in (-1, 1):
        for k in (0.2, 0.4, 0.6, 0.8):
            x, y = 256 + sx * lerp(0, 118, k), lerp(81, 181, k)
            rf.stroke(R(poly((x + sx * 9, y - 12), (x - sx * 6, y + 11), closed=False)), roof.dark, 4.5, o=60)
        rf.stroke(R(poly((256 + sx * 16, 78), (256 + sx * 104, 154), closed=False)), "#ffd0c0", 4, o=70) if sx < 0 else None
    hops = come(t, (0, 0), (land, 0, "out"), (land + 7, -16, "in"), (land + 14, 0, "out"), (land + 18, -5, "in"), (land + 22, 0), (END, 0))
    ball = riding(rf, s, 256, 38, 6).group(d=B(lambda f: (0, hops(f)), whole))
    ball.stroke(ell(256, 38, 12), GOLD.dark, 14)
    body(ball, ell(256, 38, 12), GOLD, w=4, edge=0.1, hi=0, lo=0)

    # ---- what hangs from the floor ----
    lw = t.layer("rails", deck, ip=floor + 8 if t.enters else 0)
    stand = come(t, (0, 0.0), (floor + 8, 0.0, "out"), (floor + 17, 112), (floor + 25, 100), (END, 100))
    for a, b in ((144, 170), (342, 368)):
        g = lw.group(pivot=(256, 278), s=B(lambda f: (100, stand(f)), whole))
        P = deep(s, deck_z - 4)
        rail = [P(poly((a, 246), (a, 277), closed=False)), P(poly((b, 246), (b, 277), closed=False)), P(poly((a - 4, 246), (b + 4, 246), closed=False))]
        g.stroke(rail, plank.dark, 15)
        g.stroke(rail, plank.fill[0], 5.5)

    def hang(name, x, y, z, t0, first, late_, amp):
        """It is let down on its ropes, brakes and swings itself out; afterwards it stirs, each in its own time."""
        out_ = come(t, (0, 0.0), (t0, 0.0, "in"), (t0 + 9, 1.10, "out"), (t0 + 14, 0.95), (t0 + 19, 1), (END, 1))
        turn = add(come(t, (0, first), (t0 + 6, first), (t0 + 17, -0.72 * first), (t0 + 29, 0.45 * first), (t0 + 42, -0.22 * first), (t0 + 56, 0.07 * first), (t0 + 70, 0), (END, 0)), t.live(sway(amp, 1, late_), (138, 176)))
        k = [t0, *range(t0 + 2, t0 + 22, 2), *range(t0 + 25, t0 + 72, 4), *range(t0 + 80, END, 9), END] if t.enters else 9
        at = deep(s, z).at
        return t.layer(name, deck, pivot=(x, y), ip=t0 if t.enters else 0, d=B(lambda f: tuple(p - q for p, q in zip(at(f, x, y), (x, y))), k), r=B(turn, k), s=B(lambda f: (100 * cos(yaw(f)), 100 * out_(f)), k))
    cord, rope = "#5a3410", "#f0d09a"
    ld = hang("ladder", 256, 292, deck_z, lets, 7, -0.06, 1.5)
    ropes = [spline((x, 292), (x - 2, 340), (x + 1, 398), closed=False) for x in (238, 274)]
    ld.stroke(ropes, cord, 12)
    for i in range(5):
        rung = poly((234, 314 + i * 20), (278, 314 + i * 20), closed=False)
        ld.stroke(rung, plank.dark, 16)
        ld.stroke(rung, plank.fill[0], 6.5)
    ld.stroke(ropes, rope, 4.5)
    sn = hang("sign", 158, 292, deck_z - 8, lets + 5, 26, -0.1, 3.5)
    for x in (142, 174):
        sn.stroke(poly((x, 290), (x, 326), closed=False), cord, 9)
        sn.stroke(poly((x, 290), (x, 326), closed=False), rope, 3.4)
    part(sn, rrect(126, 322, 64, 54, 9), plank, w=5, edge=4, ang=60)
    two = text("2", FONT, 50, 158, 349, 0)
    sn.stroke(two, plank.dark, 11)
    sn.fill(two, lin((142, 330), (174, 370), *GOLD.fill[1:6]))
    heap("leaves low l", 106, 252, 52, 44, 44, 31, 18, 0.012, 7)
    heap("leaves low r", 402, 250, 52, 44, 40, 35, 20, 0.0, 7)
    sg = hang("swing", 354, 292, deck_z - 8, lets + 10, -34, -0.16, 5)
    for x in (338, 370):
        sg.stroke(poly((x, 290), (x, 378), closed=False), cord, 11)
        sg.stroke(poly((x, 290), (x, 378), closed=False), rope, 4.5)
    part(sg, rrect(324, 374, 60, 15, 6), roof, w=5, edge=3, ang=80, skirt=14)

    if t.enters:
        # The roof shakes a few leaves out of the crown.
        for i, (x, y, dx, dy) in enumerate(((112, 150, -40, 150), (150, 90, -76, 120), (390, 130, 52, 150), (356, 84, 84, 130), (420, 220, 26, 190), (88, 230, -30, 190))):
            blown(t, "leaf", x, y, land + 1 + 2 * (i % 3), 40 + 4 * (i % 3), (x + dx, y + dy), ("#5fcf98", "#a4f0ac", "#2fa57c")[i % 3], PINE[0], 1.0, i)
        spark(t, 150, 100, 126, 36, dur=44)
    else:
        spark(t, 148, 104, 22, 36, dur=44)
        spark(t, 256, 36, 104, 34, dur=44)


HONEY = ("#8f3c08", "#e07d18", "#ffb52c", "#fff08a")


@trophy("veteran_3", fit=(0.95, (256, 238)), acts=True)
def golden_tree(t):
    """In its third year it does not need the ground any more. The island comes up out of the depth, turning, and brakes
    on its crystals; the spring runs over the edge, golden leaves gather to a crown, the lanterns light one by one."""
    here, spill, leafs, lamps = 38, 42, 46, 68
    c0 = (256, 256)
    yaw = add(come(t, (0, -96, "lin"), (here, 8, "out"), (here + 12, 13), (here + 34, 0), (END, 0)), t.live(sway(15)))
    s = Turned(yaw, cx=256, foot=344, step=grid(t, yaw, 45))
    far, step = sin(PITCH), s.step
    # It comes nearer at an even pace, from far below.
    near = (lambda f: smooth((f - 2) / 7) / (1 + 7 * (1 - clamp((f - 2) / (here - 2))) ** 1.5) + 0.035 * settle(f, here - 3, 1, 26, 0.07) * calm(f)) if t.enters else (lambda f: 1.0)
    down = add(come(t, (0, 150, "lin"), (12, 118, "lin"), (here, -8, "out"), (here + 9, -17), (here + 26, 5), (here + 44, -3), (here + 62, 2), (here + 78, 0), (END, 0)), t.live(sway(5, 1, 0.05)))
    tilt = add(come(t, (0, 12), (16, 10), (here, -7), (here + 16, 4), (here + 34, -2.2), (here + 54, 0.8), (here + 72, 0), (END, 0)), t.live(sway(1.2, 1, 0.2)))
    power = add(come(t, (0, 1.2), (here - 12, 1.2, "in"), (here, 1.4, "out"), (here + 26, 0.9), (END, 0.9)), t.live(sway(0.16, 1, 0.35)))
    whole = [0, 2, *range(5, here + 14, 2), *range(here + 14, 120, 4), *range(124, END, 9), END] if t.enters else 9
    crowned = come(t, (0, 0.0), (leafs + 2, 0.0), (leafs + 24, 1.25), (leafs + 40, 0.9), (END, 0.9))
    rich = add(crowned, t.live(sway(0.1, 1, 0.1)))
    back = t.layer("halo", pivot=(256, 160), d=B(lambda f: (0, down(f)), whole), s=B(lambda f: (72 + 30 * rich(f),) * 2, whole), o=B(lambda f: min(100, 80 * rich(f)), whole))
    glow(back, (256, 160), 225, "#ffc93a", 0.5)

    rock, grass, bark = enamel("#7f74a0"), enamel("#5fbf45"), enamel("#9a5f30")

    def crumbs(front):
        """Bits of the rock float round the island and follow it, each a little later than the one before."""
        for i, (a0, r, k, y) in enumerate(((69, 222, 19, 408), (-56, 196, 17, 424), (-128, 176, 12, 398), (118, 184, 13, 392))):
            n = 4 + 3 * i
            ang = (lambda f, a0=a0, n=n: a0 + 1.35 * yaw(max(0, f - n)) if t.enters else a0 + 1.35 * yaw(f - n))
            shows = B(lambda f, ang=ang: 100 if (cos(ang(f)) > 0) == front else 0, 1)
            if not any(shows.fn(f) for f in range(0, END + 1, 2)):
                continue

            def at(f, r=r, y=y, i=i, n=n, ang=ang):
                g = max(0, f - n) if t.enters else f - n
                q = near(max(g, 0) if t.enters else f)
                return 256 + r * q * sin(ang(f)), 256 + q * (y - 256 + r * far * cos(ang(f)) * 0.7) + down(g) + 4 * math.sin(TAU * (f / END + 0.21 * i))
            l = t.layer("crumb", pivot=(0, 0), d=B(at, whole), r=B(lambda f, i=i: 9 * math.sin(TAU * (f / END + 0.17 * i)), 9), s=B(lambda f, n=n, ang=ang: (100 * near(max(0, f - n)) * (1 + 0.12 * cos(ang(f))),) * 2, whole), o=shows)
            p = poly((-k, -k * 0.5), (-k * 0.2, -k), (k, -k * 0.4), (k * 0.6, k * 0.8), (-k * 0.5, k * 0.75), r=3)
            l.paint(p, (rock.dark, 100, 13), lin((-k, -k), (k, k), *rock.fill))
            l.fill(poly((-k * 0.8, -k * 0.42), (-k * 0.15, -k * 0.85), (k * 0.8, -k * 0.35), (k * 0.05, -k * 0.02)), "#ffffff", o=36)
            l.fill(poly((k * 0.05, -k * 0.02), (k * 0.8, -k * 0.35), (k * 0.52, k * 0.7), (k * 0.1, k * 0.72)), "#2a1a5a", o=26)
    crumbs(False)

    isle = pose(t, "isle", None, c0, d=lambda f: (0, down(f)), r=tilt, k=near, step=whole)

    # ---- the crystals under the island, and the rock over them ----
    aura = t.layer("aura", isle, pivot=(256, 440), s=B(lambda f: (62 + 42 * power(f),) * 2, whole), o=B(lambda f: min(100, 88 * power(f)), whole))
    glow(aura, (256, 440), 96, "#38dcff", 0.95)
    gem_ = t.layer("crystals", isle)
    for x, y, w, h, a, z in ((172, 412, 12, 34, 34, 10), (342, 412, 12, 34, -36, 16), (206, 424, 17, 52, 21, 44), (308, 424, 18, 50, -23, 40), (256, 432, 25, 74, 0, 30)):
        g = riding(gem_, s, x, y, z).group(pivot=(x, y), r=a)
        body_ = poly((x - w, y - 12), (x + w, y - 12), (x + w * 1.05, y + h * 0.55), (x, y + h), (x - w * 1.05, y + h * 0.55), r=1.5)
        g.stroke(body_, "#0d5f9e", 14)
        g.fill(body_, lin((x, y), (x, y + h), "#1fa9ee", "#5fe3ff"))

        def cut(f, az, x=x, w=w):
            """Where an edge of the six-sided crystal stands."""
            return x + w * clamp(sin(az + 1.3 * yaw(f)), -0.98, 0.98)
        g.fill(s.morph(lambda f, x=x, y=y, w=w, h=h, cut=cut: poly((x - w, y - 12), (cut(f, -20), y - 12), (cut(f, -20), y + h * 0.6), (x, y + h), (x - w * 1.05, y + h * 0.55))), "#d4fbff")
        g.fill(s.morph(lambda f, x=x, y=y, w=w, h=h, cut=cut: poly((cut(f, 28), y - 12), (x + w, y - 12), (x + w * 1.05, y + h * 0.55), (x, y + h), (cut(f, 28), y + h * 0.6))), "#1285d2")

    rk = t.layer("rock", isle)
    rnd, n = random.Random(5), 9
    rings = []
    for j, (r, y, jit) in enumerate(((182, 346, 0.02), (158, 388, 0.08), (104, 430, 0.12), (30, 462, 0.10))):
        rings.append([(r * q * sin(a), y - 400 + 9 * (rnd.random() - 0.5) * (j > 0), r * q * cos(a)) for i in range(n)
                      for a, q in ((360 * (i + 0.5 * (j % 2)) / n + 9 * (rnd.random() - 0.5), 1 + jit * 2 * (rnd.random() - 0.5)),)])
    faces = []
    for j in range(3):
        for i in range(n):
            a, b = rings[j], rings[j + 1]
            i1 = (i + 1) % n
            faces += [[a[i], a[i1], b[i]], [a[i1], b[i1], b[i]]] if (i + j) % 3 == 0 else [[a[i], a[i1], b[i1], b[i]]]
    solid3(rk, outward(faces, (0, -20, 0)), s.view(400), rock, w=15, edge=0, step=step, gain=1.7, level=0.62)
    glow(rk, (256, 462), 84, "#38dcff", 0.75, opacity=B(lambda f: min(100, 70 * power(f)), whole))

    # ---- the turf: a round top with a fringe that goes round with it ----
    gr = t.layer("grass", isle)
    ry, mid_y = 198 * far, 344

    def fringe(u):
        u = math.radians(u)
        return 14 + 8 * math.sin(7 * u + 0.6) + 5 * math.sin(12 * u + 2.0)

    def turf(f):
        w = yaw(f)
        low = [(256 + 198 * sin(a), mid_y + ry * cos(a) + fringe(a - w) * smooth((92 - abs(a)) / 14)) for a in range(84, -85, -12)]
        return spline((58, mid_y - 2), (92, 321), (172, 307), (256, 303), (340, 307), (420, 321), (454, mid_y - 2), *low)
    lawn = s.morph(turf)
    gr.paint(lawn, (grass.dark, 100, 16), lin((170, 306), (320, 400), "#93e05c", "#5fbf45", "#2f9440"))
    gr.stroke(s.morph(lambda f: spline(*[(256 + 194 * sin(a), mid_y + ry * cos(a) + 0.42 * fringe(a - yaw(f)) - 4) for a in range(-80, 81, 16)], closed=False)), "#c9f58a", 4, o=45)
    gr.stroke(spline((84, 334), (130, 319), (190, 312), closed=False), "#e9ffb0", 5, o=75)
    for i, (r, az, k) in enumerate(((158, -58, 9), (178, -36, 7), (172, 84, 8), (180, 12, 8), (176, -12, 6), (150, -100, 7))):
        d = gr.group(d=B(lambda f, r=r, az=az: s.at(f, r, mid_y - 5, az)[:2], step))
        d.fill(star(0, 0, k * 1.15, k * 0.58, 5, round_out=4), ("#ffffff", "#ffd1ea")[i % 2])
        d.fill(ell(0, 0, k * 0.36), "#ffb400")

    # The spring: a pool, a sill, and the water that falls over the edge.
    wet = come(t, (0, 0.0), (spill, 0.0, "in"), (spill + 16, 1), (END, 1))
    wide_ = 9.5

    def rim(f, r, az, y=mid_y):
        return s.at(f, r, y, 52 + az)[:2]
    pool = s.morph(lambda f: spline(*[(s.at(f, 140 + 34 * sin(a), mid_y - 3, 55 + 19 * cos(a))[:2]) for a in range(0, 360, 45)]))
    gr.paint(pool, ("#1766bd", 100, 9), lin((330, 340), (400, 366), "#8fe6ff", "#2ea8f5"))
    gr.stroke(s.morph(lambda f: spline(*[s.at(f, 140 + 23 * sin(a), mid_y - 3, 55 + 12 * cos(a))[:2] for a in (200, 235, 270)], closed=False)), "#ffffff", 3.6, o=90)

    w = t.layer("water", isle, ip=spill if t.enters else 0)
    wk = [spill, *range(spill + 2, spill + 20, 2), *[f for f in step if f > spill + 20], END] if t.enters else step

    def sheet(f, a0, a1):
        """The water between two angles: over the sill, over the edge, and straight down."""
        q = wet(f)
        end = mid_y + 10 + 108 * q
        a, b = [], []
        for az, out_ in ((a0, a), (a1, b)):
            x, y = rim(f, 160, az, mid_y - 3)
            x1, y1 = rim(f, 160 + 38 * clamp(q * 3), az)
            x2 = x1 + (4 if az > 0 else 1)
            out_ += [(x, y), (x1, y1), (x2, max(end * 0.5 + y1 * 0.5, y1 + 1)), (x2 + (3 if az > 0 else -2), max(end, y1 + 2))]
        left, right = spline(*a, closed=False), spline(*b[::-1], closed=False)
        return join(left, right)
    tone_ = lin((0, 372), (0, 456), (0, "#1766bd", 1), (0.5, "#1766bd", 0.9), (1, "#1766bd", 0))
    skin = Morph(lambda f: sheet(f, -wide_ - 1.6, wide_ + 1.6), wk)
    w.fill(skin, tone_)
    w.fill(Morph(lambda f: sheet(f, -wide_, wide_), wk), lin((0, 352), (0, 458), (0, "#7fdcff", 1), (0.25, "#d6f8ff", 1), (0.45, "#5cc0fb", 1), (0.72, "#7fd4ff", 0.9), (1, "#d8f6ff", 0)))

    def runs(top, low_, cycles, ph, at_=0):
        """Down and down again, `cycles` times in a loop, beginning at the part `ph` of the way."""
        n_, keys = END / cycles, []
        for c in range(cycles + 1):
            a, b = (c - ph) * n_, (c + 1 - ph) * n_ - 1
            for f, v in ((a, 0.0), (b, 1.0)):
                if 0 <= f <= END:
                    keys.append((round(f), v, "lin" if v == 0 else "hold"))
        if keys[0][0] > 0:
            keys.insert(0, (0, ph, "lin"))
        if keys[-1][0] < END:
            keys.append((END, ph, "lin"))
        return keys
    for i, (az, cycles, ph, l_, o_) in enumerate(((-6.5, 5, 0.1, 26, 95), (-2.2, 6, 0.55, 20, 80), (2.0, 5, 0.75, 30, 95), (6.2, 6, 0.3, 22, 85), (0, 5, 0.42, 16, 70))):
        # Streaks of light in it run down without an end.
        ks = runs(0, 1, cycles, ph)
        g = w.group(d=B(lambda f, az=az: rim(f, 199, az), step), o=B(lambda f: 100 * smooth((wet(f) - 0.8) * 5), wk) if t.enters else 100)
        g = g.group(d=K(*[(f, (0, lerp(-2, 58, v)), e) for f, v, e in ks]), o=K(*[(f, o_ * (1 - v) if v else o_, e) for f, v, e in ks]))
        g.stroke(poly((0, 0), (0, l_), closed=False), "#ffffff", 4.5)

    # ---- the tree ----
    lean = add(come(t, (0, 0), (here - 8, 0.04), (here + 8, -0.05), (here + 24, 0.03), (here + 42, -0.012), (here + 60, 0), (END, 0)), t.live(sway(0.014, 1, -0.1)))
    tree = pose(t, "tree", isle, (256, 344), lean=lean, step=whole)

    def heap(name, cx, cy, rx, ry, z, seed, born, dl=0.0, n=9):
        size = come(t, (0, 0.0), (born, 0.0, "out"), (born + 12, 1.10), (born + 22, 0.97), (born + 32, 1), (END, 1))
        at = deep(s, z).at
        rx_, ry_ = (t.live(sway(a, 1, p), (96, 172)) for a, p in ((3, seed * 0.13), (2.4, seed * 0.17 + 0.2)))

        def place(f):
            p = at(f, cx, cy)
            return p[0] - cx + rx_(f), p[1] - cy + ry_(f)
        fr = [born, *range(born + 2, born + 18, 3), *range(born + 20, born + 36, 5), *range(born + 42, END, 10), END] if t.enters else 9
        l = t.layer(name, tree, pivot=(cx, cy), ip=born if t.enters else 0, d=B(place, fr), s=B(lambda f: (100 * max(size(f), 0),) * 2, fr), r=B(t.live(sway(1.5, 1, seed * 0.21)), 9))
        clump(l, cx, cy, rx, ry, seed, n, [tone(c, dl) for c in HONEY], yaw=yaw, step=step)
    heap("gold back l", 138, 196, 76, 60, -44, 3, leafs + 2, -0.05)
    heap("gold back r", 376, 194, 78, 60, -48, 7, leafs + 6, -0.05)

    tr = t.layer("trunk", tree)
    trunk = spline((168, 350, 0), (208, 328), (218, 288), (216, 246), (232, 210), (256, 200), (280, 210), (296, 246), (294, 288), (304, 328), (346, 350, 0), (300, 346), (256, 358), (212, 346))
    trunk = deep(s, lambda x, y: 28 * clamp((y - 290) / 60) * clamp(abs(x - 256) / 60))(trunk)
    limbs = [((230, 262), 34, 112, [(230, 262, 17), (198, 220, 12), (156, 190, 8), (112, 178, 3.5)]), ((282, 262), 30, 402, [(282, 262, 17), (316, 218, 12), (358, 188, 8), (402, 176, 3.5)]),
             ((240, 226), -40, 166, [(240, 226, 17), (214, 166, 11), (180, 112, 7), (166, 76, 3)]), ((272, 226), -36, 344, [(272, 226, 17), (300, 166, 11), (332, 112, 7), (344, 74, 3)]),
             ((256, 220), 10, 262, [(256, 220, 16), (252, 150, 10), (258, 96, 6), (256, 56, 3)])]

    def reaching(root, z, x):
        """A bough comes nearer or goes away as the tree turns."""
        return tr.group(pivot=root, s=B(lambda f: (100 * (cos(yaw(f)) + clamp(z / (x - root[0]), -1, 1) * sin(yaw(f))), 100), step))
    for root_, z, x, p in limbs:
        reaching(root_, z, x).stroke(limb(*p), bark.dark, 16)
    tr.stroke(trunk, bark.dark, 16)
    hi, mid, lo = bark.fill
    grain = lin((180, 200), (344, 352), mix(hi, bark.hi, 0.35), hi, mid, lo, mix(lo, bark.dark, 0.3))
    for root_, z, x, p in limbs:
        g = reaching(root_, z, x)
        g.fill(limb(*p), grain)
        g.stroke(limb(*p).inset(5), lin((180, 200), (344, 352), (0, bark.hi, 0.75), (0.42, bark.hi, 0.28), (0.62, bark.hi, 0)), 3.6)
    tr.fill(trunk, grain)
    girth = 40
    tr.stroke(spline((214, 334), (226, 296), (224, 250), closed=False), bark.hi, 4, o=60)
    tr.stroke([s.wrap(q, girth) for q in (spline((226, 338), (231, 306), closed=False), spline((290, 340), (285, 318), closed=False), spline((262, 346), (264, 330), closed=False), spline((240, 246), (244, 226), closed=False))], bark.dark, 5.5, o=60)
    three = s.wrap(text("3", FONT, 62, 256, 286, 0), girth)
    for q in three:
        tr.paint(q, (bark.dark, 100, 14), lin((238, 264), (276, 312), *GOLD.fill[1:6]))

    def lantern(x, y, z, length, i):
        """A small lamp on a string: it drops, swings itself to rest and is lit."""
        t0, q = lamps + 5 * i, 1 if x < 256 else -1
        out_ = come(t, (0, 0.0), (t0, 0.0, "in"), (t0 + 8, 1.12, "out"), (t0 + 13, 0.95), (t0 + 18, 1), (END, 1))
        turn = add(come(t, (0, 0), (t0, q * 26), (t0 + 13, -q * 17), (t0 + 25, q * 10), (t0 + 38, -q * 5), (t0 + 50, 0), (END, 0)), t.live(sway(5, 1, -0.13 - 0.05 * i), (128, 176)))
        lit_ = come(t, (0, 0.0), (t0 + 11, 0.0, "hold"), (t0 + 12, 1.0), (t0 + 15, 0.25), (t0 + 20, 1), (END, 1)) if t.enters else (lambda f: 1.0)
        breath = t.live(sway(0.16, 2, 0.23 * i))
        at = deep(s, z).at
        k = [t0, *range(t0 + 2, t0 + 22, 2), *range(t0 + 26, t0 + 54, 5), *range(t0 + 60, END, 9), END] if t.enters else 9
        l = t.layer("lantern", tree, pivot=(x, y), ip=t0 if t.enters else 0, d=B(lambda f: tuple(a - b for a, b in zip(at(f, x, y), (x, y))), k), r=B(turn, k), s=B(lambda f: (100 * min(1, 1.6 * out_(f)), 100 * out_(f)), k))
        l.stroke(poly((x, y), (x, y + length), closed=False), "#3a1d10", 5)
        glow(l, (x, y + length + 20), 58, "#ffe27a", 0.85, opacity=B(lambda f: 82 * lit_(f) * (1 + breath(f)), k))
        b = rrect(x - 15, y + length + 4, 30, 35, 10)
        l.stroke(b, GOLD.dark, 12)
        l.fill(b, "#8a6a3c") if t.enters else None
        l.fill(b, rad((x - 3, y + length + 18), 27, (0, "#ffffff"), (0.4, "#fff3b0"), (1, "#ffb52e")), o=B(lambda f: 100 * lit_(f), k) if t.enters else 100)
        for yy in (y + length + 2, y + length + 41):
            l.stroke(poly((x - 9, yy), (x + 9, yy), closed=False), GOLD.dark, 11)
            l.stroke(poly((x - 9, yy), (x + 9, yy), closed=False), GOLD.fill[1], 4)
        # The bars of its cage go round.
        for az in (-48, 0, 48):
            l.stroke(s.morph(lambda f, az=az: spline((x + 9 * sin(az + 2 * yaw(f)), y + length + 5), (x + 14 * sin(az + 2 * yaw(f)), y + length + 21), (x + 9 * sin(az + 2 * yaw(f)), y + length + 38), closed=False)), "#c9780f", 2.6, o=70)
    for i, a in enumerate(((116, 214, 16, 18), (188, 206, 60, 14), (326, 204, 66, 15), (398, 212, 10, 19))):
        lantern(*a, i)

    def flock(front):
        """Golden leaves come round it from far out and gather in the crown."""
        rnd = random.Random(12)
        for i in range(16):
            a0, r0, t0, turn_, h0 = TAU * i / 16 + rnd.uniform(-0.15, 0.15), rnd.uniform(188, 214), 26 + (i * 5) % 14, rnd.uniform(2.2, 3.4), rnd.uniform(-40, 40)
            t1 = t0 + 34 + (i * 3) % 7
            if (i % 2 == 0) != front:
                continue

            def at(f, a0=a0, r0=r0, t0=t0, t1=t1, turn_=turn_, h0=h0):
                q = (f - t0) / (t1 - t0)
                a, r = a0 + turn_ * q, lerp(r0, 40, smooth(q) ** 1.3)
                return 256 + r * math.cos(a), lerp(186 + h0, 142, smooth(q)) + 0.36 * r * math.sin(a)
            l = t.layer("leaf", pivot=(0, 0), ip=t0, op=t1, d=B(at, 5, t0, t1), r=K((t0, 47 * i, "lin"), (t1, 47 * i + (1 if i % 2 else -1) * 5 * (t1 - t0))),
                        s=K((t0, (0, 0), "soft"), (t0 + 8, (100, 100), "hold"), (t1 - 7, (100, 100), "soft"), (t1, (30, 30))))
            q = leaf(0, 13, 0, 28, 17)
            l.stroke(q, HONEY[0], 7.5)
            l.fill(q, ("#ffd84f", "#ff9d2e", "#fff3a6")[i % 3])
    if t.enters:
        flock(False)
    heap("gold top", 256, 96, 90, 64, -16, 12, leafs + 14)
    heap("gold l", 168, 138, 86, 64, 22, 21, leafs + 8, -0.012)
    heap("gold r", 346, 134, 88, 66, 16, 25, leafs + 11, -0.02)
    heap("gold m", 256, 166, 78, 54, 70, 31, leafs + 17, 0.012)
    if t.enters:
        flock(True)
    crumbs(True)

    if t.enters:
        for i in range(5):
            x = 256 + 22 * (i - 2)
            mote(t, [(x, 456 + 6 * (i % 2)), (x + 14 * (i - 2), 474), (x + 22 * (i - 2), 488)], here - 6 + 2 * i, here + 18 + 2 * i, 5 + i % 3, ("#e8ffff", "#6fe6ff")[i % 2])
        spark(t, 168, 92, 118, 38, parent=tree, tint="#fff0a0", dur=40)
    else:
        # Now and then a leaf comes down.
        for t0, pts, k in ((14, [(118, 250), (92, 290), (112, 330), (84, 366)], 0), (96, [(424, 236), (446, 276), (424, 318), (440, 350)], 1)):
            l = t.layer("leaf", pivot=(0, 0), ip=t0, op=t0 + 70, d=B(lambda f, t0=t0, k=k: ((76, 424)[k] + (1 - 2 * k) * -0.25 * (f - t0) + 15 * math.sin((f - t0) * 0.11), (238, 232)[k] + 1.7 * (f - t0)), 5, t0, t0 + 70),
                        r=B(lambda f, t0=t0: 48 * math.sin((f - t0) * 0.11 + 1.4), 5, t0, t0 + 70), s=B(lambda f, t0=t0: (88 * smooth((f - t0) / 12) * (1 - smooth((f - t0 - 54) / 16)),) * 2, 5, t0, t0 + 70))
            q = leaf(0, 13, 0, 28, 17)
            l.stroke(q, HONEY[0], 7.5)
            l.fill(q, ("#ffd84f", "#ff9d2e")[k])
        spark(t, 168, 92, 30, 38, parent=tree, tint="#fff0a0", dur=44)
        spark(t, 338, 94, 118, 36, parent=tree, tint="#fff0a0", dur=44)


@trophy("rescuer_10", fit=(0.935, (252, 254)), acts=True)
def helicopter(t):
    """The life-ring had to learn to fly. It comes out of the distance nose first, brakes, and the ring swings on;
    then it hangs in the air, and the smallest passenger waves from the door."""
    red, steel = enamel("#ee3340"), SILVER
    white = Mat(red.line, ["#ffffff", "#f2f5fb", "#cfd8e8"], "#ffffff", "#8592b3")
    here = 56                                          # it has arrived
    yaw = add(come(t, (0, 118, "out"), (here, 44), (here + 22, 22), (here + 44, 32), (END, 32)), t.live(sway(12)))
    pitch = come(t, (0, 2), (30, 6), (here, 20), (here + 26, 12), (END, 13))
    keys = Glide([*range(0, 80, 6), 80, 90, 100, 112, 126, 144, 162], yaw, 44) if t.enters else swing()
    size = come(t, (0, 0.0, "out"), (14, 0.22, "io"), (here, 1.05), (here + 24, 0.985), (here + 44, 1), (END, 1))
    far = come(t, (0, 214), (18, 176, "io"), (here, -20), (here + 24, 8), (here + 46, 0), (END, 0))
    high = add(come(t, (0, -92), (18, -58), (38, 40, "io"), (here + 4, 10), (here + 26, -5), (here + 46, 0), (END, 0)), t.live(sway(6, 1, 0.0)))
    bank = add(come(t, (0, -4), (22, -15), (38, -12, "io"), (here + 2, 10), (here + 24, -5), (here + 44, 2), (here + 62, 0), (END, 0)), t.live(sway(1.7, 1, 0.3)))
    c = (208, 198)
    A, H, D = 122, 86, 92                              # the cabin: half as long, high, deep

    def view(f):
        return View(yaw(f), pitch(f), c=c)

    def at(f, *p):
        return view(f).at(*p)

    def flat(path, z):
        """A drawing in the upright plane of the flight, z in front of it."""
        return Morph(lambda f: path.map(lambda x, y, v=view(f): v.at(x, y, z)), keys)

    def m(fn):
        return Morph(fn, keys)
    fly = t.null("fly", pivot=c, d=B(lambda f: (far(f), high(f)), 3), r=B(bank, 3), s=B(lambda f: (100 * size(f),) * 2, 3))
    cabin = Egg(view, (A, H, D), step=keys)

    # ---- the ring on its rope: it lags behind and swings on
    hook = (c[0], c[1] + H * cos(13) - 2)
    swing_ = add(come(t, (0, 0), (20, -16), (40, -30, "io"), (here + 8, 38), (here + 32, -22), (here + 54, 12), (here + 76, -6), (here + 96, 2), (END, 0)), t.live(sway(4.6, 1, 0.12)))
    line = t.null("line", fly, pivot=hook, r=B(lambda f: swing_(f) - bank(f), 3))
    L, R, r = 142, 45, 15.5
    rope = t.layer("rope", line)
    drawn = poly((hook[0], hook[1]), (hook[0], hook[1] + L - R - 18), closed=False)
    rope.stroke(drawn, "#5a3a18", 14)
    rope.stroke(drawn, "#f3d9a4", 6)
    whirl = add(come(t, (0, -120), (here, 40), (here + 40, -52), (here + 84, -24), (END, -30)), t.live(sway(17, 1, 0.2)))
    rk = Glide([*range(0, 150, 9), 150, 164], whirl, 44) if t.enters else swing()
    o = (hook[0], hook[1] + L)

    def hoop(a0=0, a1=360, dx=0.0, dy=0.0):
        n = 8 if a1 - a0 >= 360 else 1
        return Morph(lambda f: arc(o[0] + dx, o[1] + dy, R * (abs(cos(whirl(f))) + 0.02), R, a0, a1, n), rk)
    buoy_ = t.layer("buoy", line)
    eye_ = ell(o[0], o[1] - R - 20, 9)
    buoy_.stroke(eye_, GOLD.dark, 15)
    buoy_.stroke(eye_, GOLD.fill[1], 6)
    whole = hoop()
    buoy_.paint(whole, ("#7a0f1c", 100, 2 * r + 15), (lin((o[0] - 50, o[1] - 50), (o[0] + 46, o[1] + 50), "#ff7a72", "#ee3340", "#b3122c"), 100, 2 * r))
    for a in (45, 135, 225, 315):
        buoy_.stroke(hoop(a - 19, a + 19), "#1b5fc4", 2 * r + 1, cap=1)
        buoy_.stroke(hoop(a - 14, a + 14), lin((o[0] - 50, o[1] - 50), (o[0] + 50, o[1] + 50), "#ffffff", "#eaf0fb", "#aebcd8"), 2 * r, cap=1)
    buoy_.stroke(hoop(dx=4, dy=6), "#2a1048", r * 0.7, o=20)
    buoy_.stroke(hoop(dx=-3.5, dy=-5), "#ffffff", r * 0.42, o=62)

    # ---- what is behind the cabin: the far skid, the tail
    def skids(z, name):
        l = t.layer(name, fly)
        s = 1 if z > 0 else -1
        legs = [m(lambda f, x=x: poly(at(f, x * 0.8, H - 16, s * 40), at(f, x, 118, z), closed=False)) for x in (-56, 60)]
        l.stroke(legs, steel.dark, 19)
        l.stroke(legs, steel.fill[1], 8)
        rail = m(lambda f: spline(at(f, -140, 95, z), at(f, -118, 114, z), at(f, -74, 119, z), (*at(f, 122, 119, z), 0), closed=False))
        l.paint(rail, (steel.dark, 100, 25), (lin((0, c[1] + 104), (0, c[1] + 130), *steel.fill[:6]), 100, 11))
    skids(-62, "far skid")
    tail = t.layer("tail", fly)
    p0, p1 = (34, -14, 0), (252, -56, 0)

    def wing(s):
        q = m(lambda f: poly(at(f, 216, -52, s * 8), at(f, 252, -58, s * 6), at(f, 256, -56, s * 56), at(f, 230, -50, s * 56), r=5))
        tail.paint(q, (red.dark, 100, 14), "#c9d3e6" if s < 0 else "#ffffff", (red.fill[2], 100, 3))
    wing(-1)
    boom = m(lambda f: tube(at(f, *p0), 42, at(f, *p1), 13))
    tail.paint(boom, (red.dark, 100, 15), lin((c[0] + 90, c[1] - 90), (c[0] + 120, c[1] + 30), "#ff8f86", "#f4414b", "#c01a34", "#8e0f28"))
    tail.stroke(m(lambda f: poly(at(f, 112, -64, 16), at(f, 236, -67, 8), closed=False)), "#ffd0c8", 5, o=75)
    fin = poly((226, -58), (262, -134), (294, -134), (276, -50), r=9)
    lay = slab3(tail, fin, 11, view, red, step=keys, n=3)
    tail.paint(lay(fin)[0], lin((c[0] + 190, c[1] - 130), (c[0] + 240, c[1] - 40), "#ff8f86", "#f4414b", "#b3142f"), ("#ffb8b0", 80, 3))
    wing(1)
    tail.fill([flat(p.rot(-10, (150, -33)), 27) for p in text("10", FONT, 40, 150, -33, 0)], "#ffffff")
    # The small rotor on the near side of the fin.
    q0 = (272, -104)
    tail.fill(flat(ell(*q0, 37), 15), "#dfe8f7", o=40)
    tail.stroke(flat(ell(*q0, 37), 15), "#e4faff", 3, o=55)
    turned = B(lambda f: (100 * abs(cos(yaw(f))) + 1, 100), keys)
    small = tail.group(d=B(lambda f: at(f, *q0, 16), keys), s=turned).group(r=K((0, 0, "lin"), (END, 360 * 9)))
    for a in (0, 90):
        blade = rrect(-34, -6, 68, 12, 6).rot(a, (0, 0))
        small.fill(blade, "#ffffff", o=62)
    knob = tail.group(d=B(lambda f: at(f, *q0, 19), keys))
    part(knob, ell(0, 0, 9), GOLD, w=4, edge=0.1, hi=0, lo=0, skirt=10)
    beacon = tail.group(d=B(lambda f: at(f, 280, -141, 0), keys))
    glow(beacon, (0, 0), 34, "#ff5a4a", 1.0, opacity=B(lambda f: 100 * smooth(math.sin(TAU * 3 * f / END) * 2.4), 4))
    part(beacon, ell(0, 0, 8), enamel("#ff5a4a"), w=3, edge=0.1, hi=0, lo=0, skirt=10)

    # ---- the cabin
    hull_ = cabin.shape()
    b = t.layer("cabin", fly)
    b.paint(hull_, (red.dark, 100, 15), rad((c[0] - 40, c[1] - 52), 190, "#ff9a90", "#f64552", "#d92238", "#8e0f28"))
    skin = t.layer("skin", fly).clip(hull_)
    belly = m(lambda f: Path([*cabin.belt(20, step=keys).fn(f).pts, *poly((c[0] + 190, c[1] + 40), (c[0] + 190, c[1] + 130), (c[0] - 190, c[1] + 130), (c[0] - 190, c[1] + 40)).pts]))
    skin.fill(belly, lin((c[0] - 60, c[1] + 10), (c[0] + 60, c[1] + 90), "#ffffff", "#f2f5fb", "#a9b7d4"))
    skin.stroke(cabin.belt(20), GOLD.fill[1], 8)
    for s in (0.62,):
        skin.stroke(cabin.shape(-7), lin((c[0] - 90, c[1] - 80), (c[0] + 60, c[1] + 40), (0, "#ffffff", 0.75), (0.5, "#ffffff", 0.05), (1, "#ffffff", 0)), 5)
    glass = lin((c[0] - 110, c[1] - 60), (c[0] - 10, c[1] + 20), "#e4fbff", "#7fd0ff", "#1f6fd8")
    for pane, z in ((spline((-86, 8), (-86, -46, 0), (-62, -50), (-36, -40, 0), (-32, 4, 0), (-58, 10)), 1), (spline((-95, 8), (-95, -46, 0), (-118, -50), (-142, -38, 0), (-146, 4, 0), (-120, 10)), 2)):
        w = cabin.lay(pane)
        skin.paint(w, (red.dark, 100, 13), glass)
        if z == 1:
            skin.fill(cabin.lay(spline((-80, 2), (-80, -40), (-68, -44), (-66, -14), (-72, 5))), "#ffffff", o=66)
            skin.fill(cabin.lay(spline((-58, 4), (-55, -42), (-48, -42), (-49, -10), (-51, 5))), "#ffffff", o=32)
    door = cabin.lay(poly((-20, -45), (34, -45), (34, 13), (-20, 13), r=9))
    skin.paint(door, (red.dark, 100, 14), lin((c[0], c[1] - 60), (c[0] + 60, c[1] + 20), "#4a2140", "#2a1230"))
    warm = t.live(sway(8, 2))
    skin.fill(door, rad((c[0] + 56, c[1] + 12), 74, (0, "#ffcf6b", 0.8), (1, "#ff9a3c", 0)))
    cross = poly(*[(x - 62, y + 36) for x, y in ((-4, -10), (4, -10), (4, -4), (12, -4), (12, 4), (4, 4), (4, 10), (-4, 10), (-4, 4), (-12, 4), (-12, -4), (-4, -4))])
    skin.fill(cabin.lay(cross, fine=False), "#e0222f")

    # ---- the passenger: a seed with a sprout on its head
    peep = come(t, (0, 46), (here + 40, 46, "out"), (here + 54, -6), (here + 66, 2), (here + 78, 0), (END, 0))
    wave = (lambda f: during(f, here + 52, here + 104, 9)) if t.enters else (lambda f: during(f, 42, 112, 12))
    lids = (lambda f: 1 - 0.92 * max(during(f, a, a + 7, 3) for a in ((here + 114,) if t.enters else (20, 124, 134))))
    inside = t.layer("passenger", fly).clip(door)
    seat = (lambda f: cabin.at(f, 1, -4, 0.86))
    s = inside.group(d=B(lambda f: (seat(f)[0], seat(f)[1] + peep(f)), 3 if t.enters else keys), r=B(add(lambda f: -0.8 * bank(f) - 6 * wave(f), t.live(sway(3, 1, 0.1))), 4), s=(98, 98))
    seed, green = enamel("#ffbf2e"), enamel("#5cd048")
    s.stroke(poly((0, -22), (0, -40), closed=False), green.dark, 11)
    for i in (-1, 1):
        lf = s.group(pivot=(0, -38), r=B(lambda f, i=i: i * (5 * math.sin(TAU * (2 * f / END + 0.1 * i)) + 7 * wave(f) * math.sin(f * 0.45)), 4))
        p = leaf(0, -38, i * 62, 26, 13)
        lf.stroke(p, green.dark, 9)
        lf.fill(p, green.fill[1 if i > 0 else 0])
    s.stroke(poly((0, -22), (0, -40), closed=False), green.fill[1], 4)
    for i in (-1, 1):
        arm = s.group(pivot=(i * 18, 2), r=B(lambda f, i=i: -i * (0 if i < 0 else 1) * wave(f) * (122 + 20 * math.sin(TAU * f / 15)), 2))
        q = spline((i * 18, 2), (i * 28, 12), (i * 31, 21), closed=False)
        arm.stroke(q, seed.dark, 14)
        arm.stroke(q, seed.fill[1], 6)
    shape = Path([(0, -30, -9, -28, 9, -28), (24, 6, 24, -16, 24, 22), (0, 27, 13, 27, -13, 27), (-24, 6, -24, 22, -24, -16)])
    s.stroke(shape, seed.dark, 13)
    body(s, shape, seed, w=4, edge=4)
    face = s.group(d=B(lambda f: (-0.22 * (yaw(f) - 32) - 2.4, 0), keys))
    for i in (-1, 1):
        e = face.group(pivot=(i * 9, 0), s=B(lambda f: (100, 100 * lids(f)), 2))
        e.fill(ell(i * 9, 0, 5.8, 7), "#3a1420")
        e.fill(ell(i * 9 - 1.8, -2.6, 2.4), "#ffffff")
    face.fill([ell(-16, 9, 4.2, 2.8), ell(16, 9, 4.2, 2.8)], "#ff7a4a", o=75)
    mouth = face.group(pivot=(0, 9), s=B(lambda f: (100, 62 + 44 * wave(f)), 3))
    mouth.fill(Path([(-6, 9, -6, 9, -4, 8), (6, 9, 4, 8, 6, 9), (0, 17, 5, 17, -5, 17)]), "#8a1f2a")
    sill = t.layer("sill", fly)
    edge = cabin.lay(spline((-23, 15), (6, 15), (37, 15), closed=False), 1.03)
    sill.paint(edge, (GOLD.dark, 100, 21), (lin((c[0], c[1] + 6), (c[0], c[1] + 24), *GOLD.fill[:6]), 100, 10))
    winch = t.layer("winch", fly)
    part(winch, ell(hook[0], hook[1] + 4, 15, 11), enamel("#ffb52e"), w=4, edge=0.1, hi=0, lo=0, skirt=12)
    skids(62, "near skid")

    # ---- the mast and the great rotor: a level disc, the same from every side
    mast = t.layer("mast", fly)
    x, y = c[0], c[1] - H * cos(13)
    part(mast, spline((x - 26, y - 14, 0), (x + 26, y - 14, 0), (x + 46, y + 16, 0), (x, y + 25), (x - 46, y + 16, 0), k=0.4), steel, w=6, edge=4)
    mast.stroke(poly((x, y - 50), (x, y - 12), closed=False), steel.dark, 26)
    mast.stroke(poly((x, y - 50), (x, y - 12), closed=False), lin((x - 9, 0), (x + 9, 0), *steel.fill[:6]), 12)
    y -= 52
    lift = add(come(t, (0, 0), (here - 14, -5, "io"), (here + 8, 7), (here + 30, -2), (here + 50, 0), (END, 0)), t.live(sway(0.8, 1, 0.5)))
    bl = t.layer("rotor", fly, pivot=(x, y), r=B(lift, 4))
    level = bl.group(pivot=(x, y), s=(100, 17))
    whole = ell(x, y, 186)
    level.fill(whole, rad((x, y), 186, (0, "#8fbbe8", 0.30), (0.7, "#8fbbe8", 0.42), (1, "#a9cff3", 0.55)))
    level.stroke(whole, "#7fa6d6", 9, o=80)
    level.stroke(whole, "#e4faff", 4, o=70)
    hub = level.group(pivot=(x, y), r=K((0, 0, "lin"), (END, 360 * 7)))
    for i in range(4):
        blade = hub.group(pivot=(x, y), r=i * 90)
        for a0, op in ((-26, 30), (-48, 17)):
            blade.fill(join(arc(x, y, 178, 178, a0, -2), arc(x, y, 46, 46, -2, a0)), "#a9d2f8", o=op)
        # It spins too fast for the eye: the blades are a shimmer in the disc, not four boards.
        blade.fill(poly((x - 2, y - 17), (x + 172, y - 28), (x + 180, y + 26), (x - 2, y + 14), r=7), lin((x, y), (x + 180, y), (0, "#ffffff", 0.75), (1, "#eef8ff", 0.42)))
    level.stroke(ell(x, y, 157), "#ffb457", 11, o=60)
    part(bl, ell(x, y - 2, 18, 13), GOLD, w=5, edge=3, skirt=13)
    if t.enters:
        spark(t, 126, 150, here + 58, 40, parent=fly, dur=36)
    else:
        spark(t, 126, 150, 6, 38, parent=fly, dur=36)
        spark(t, 302, 158, 92, 34, parent=fly, dur=36)


@trophy("night_100", fit=(0.98, (256, 494)), acts=True)
def lighthouse(t):
    """A hundred nights the light did not go out. A rock breaks out of the sea with the lamp on it, the tower pulls
    out under it like a telescope, the lamp catches and its two beams swing round."""
    risen, pull, blaze = 27, 32, 64
    yaw = add(come(t, (0, -46), (12, -46), (risen + 4, 9), (risen + 24, -4), (risen + 44, 0), (END, 0)), t.live(sway(16)))
    s = Turned(yaw, cx=256, foot=404, step=grid(t, yaw, 45))
    far, step = sin(PITCH), s.step
    lamp = (256, 134)
    blue, red, rock = enamel("#2467d6"), enamel("#e8313d"), enamel("#77708f")
    rise = come(t, (0, 236), (9, 236, "out"), (risen, -16), (risen + 10, 7), (risen + 20, -3), (risen + 30, 0), (END, 0))
    press = come(t, (0, 0), (pull, 0), (56, 0.0, "out"), (60, 0.03), (67, -0.018), (76, 0.006), (86, 0), (END, 0))
    whole = [0, *range(8, 92, 2), *range(96, END, 9), END] if t.enters else 9

    # ---- the sea ----
    well = come(t, (0, 0.0, "out"), (13, 1.05), (21, 0.985), (30, 1), (END, 1))
    sea_y = 462

    def rough(f):
        """What the rock does to the water as it comes up: it heaves in the middle, and a ring of waves goes out."""
        q = f - 9
        return smooth(q / 9) * math.exp(-0.05 * max(q, 0)) if t.enters else 0.0

    def water(name, x0, x1, y, amp, ph, bottom, dark, foam_):
        beats = [0, 9, *range(12, 60, 4), *range(66, 130, 8), *range(138, END, 10), END] if t.enters else 9

        def crest(f, d=0.0, dy=0.0, a=0, b=10):
            pts = []
            for i in range(a, b + 1):
                k = i / 10
                v = amp * math.sin(TAU * (2 * k - f / END) + ph) * math.sin(math.pi * k) ** 0.4
                away = abs(k - 0.5)
                v += rough(f) * (-34 * math.exp(-(away / 0.16) ** 2) + 26 * math.sin(TAU * (away * 2.2 - (f - 9) / 26)) * math.sin(math.pi * k) ** 0.5)
                pts.append((lerp(x0 + d, x1 - d, k), y + dy + v))
            return spline(*pts, closed=False)

        def body_(f):
            c = crest(f).pts
            u, v = c[0], c[-1]
            return Path([(u[0], u[1], u[0] - 2, u[1] + 16, u[4], u[5]), *c[1:-1], (v[0], v[1], v[2], v[3], v[0] + 2, v[1] + 16),
                         (x1 - 62, bottom - 10, x1 - 26, bottom - 24, x1 - 110, bottom + 3), (x0 + 62, bottom - 10, x0 + 110, bottom + 3, x0 + 26, bottom - 24)])
        l = t.layer(name, pivot=(256, 480), s=B(lambda f: (100 * (0.25 + 0.75 * well(f)) if well(f) > 0.01 else 0, 100 * well(f)), [*range(0, 34, 3), END]) if t.enters else (100, 100))
        m = Morph(body_, beats)
        l.stroke(m, dark, 16)
        l.fill(m, lin((256, y - 14), (256, bottom), *foam_))
        return l, lambda *a: Morph(lambda f: crest(f, *a), beats)
    back, crest = water("sea back", 46, 466, 412, 11, 0.6, 470, blue.dark, ("#4c9bf5", "#1f5cc4", "#143f96"))
    back.stroke(crest(16, 11), "#a9dcff", 5, o=80)

    land = t.null("land", pivot=(256, 440), d=B(lambda f: (0, rise(f)), whole))
    spin = [0, 8, *range(12, 40, 4), *range(46, 90, 7), *range(100, END, 14), END] if t.enters else 9

    def above(path):
        """Only what is over the water is seen of a thing that comes up out of it."""
        return Morph(lambda f: path.map(lambda x, y: (x, min(y, sea_y + 10 - rise(f)))), whole) if t.enters else path

    # ---- the beams: two cones of light, seen from any side ----
    power = add(come(t, (0, 0.0), (blaze, 0.0, "hold"), (blaze + 1, 0.9), (blaze + 4, 0.15), (blaze + 7, 0.8), (blaze + 9, 0.4, "out"), (blaze + 15, 1.3), (blaze + 40, 1.05), (blaze + 70, 0.8), (END, 0.8)), t.live(sway(0.05, 2, 0.1)))
    reach = come(t, (0, 0.0), (blaze + 8, 0.0, "out"), (blaze + 21, 1.06), (blaze + 32, 1), (END, 1))

    def aim(f):
        """Where the first beam points: 0 to the right, 90 to us. Half a turn looks like a whole one, for there are two."""
        run = 9 + 180 * f / END - 17 * math.sin(TAU * f / END)          # it lingers aside and is soon past us
        return run - 180 - 200 * (1 - smooth((f - blaze) / 78)) ** 1.5 if t.enters else run
    H = {0: 32, 1: 46, 2: 58, 3: 46}
    pulled = {i: come(t, (0, 0.0), (a, 0.0, "out"), (a + 9, 1.07), (a + 15, 0.98), (a + 22, 1), (END, 1)) for i, a in ((3, pull), (2, pull + 6), (1, pull + 12), (0, pull + 18))}

    def sunk(i):
        """How far below its place the band i of the tower is: all that are not pulled out yet under it."""
        return lambda f: sum(H[j] * (1 - pulled[j](f)) for j in range(i, 4))
    tower_ = pose(t, "tower", land, (256, 404), squash=press, step=whole)
    head = t.null("head", tower_, pivot=(256, 180), d=B(lambda f: (0, sunk(0)(f)), whole))
    first = blaze + 8 if t.enters else 0
    bk = [first, *range(first + 3, 120, 4), *range(122, END, 5), END] if t.enters else 6

    def beams(front):
        for j in (0, 1):
            def seen(f, j=j):
                return f >= first and (sin(aim(f) + 180 * j) > 0) == front
            if not any(seen(f) for f in range(END + 1)):
                continue

            def cone(k, j=j):
                def now(f):
                    a, L = aim(f) + 180 * j, 212 * reach(f)
                    c, z = cos(a), sin(a)
                    near = 1 + 0.42 * z * L / 212                 # it widens as it comes to us
                    x0, y0, x1, y1 = lamp[0] + 34 * c, lamp[1] + 34 * z * far, lamp[0] + L * c, lamp[1] + L * z * far
                    r0, r1 = 15 * k, 44 * k * near
                    way = 1 if c >= 0 else -1
                    # Its far end is a disc across the beam; seen from its side it is a line, from the front it is round.
                    return Path([(x0, y0 - r0, x0 - way * 0.55 * r0 * abs(z), y0 - r0, x0, y0 - r0), (x1, y1 - r1, x1, y1 - r1, x1 + way * 0.55 * r1 * abs(z), y1 - r1),
                                 (x1 + way * max(r1 * abs(z), 1), y1, x1 + way * max(r1 * abs(z), 1), y1 - 0.55 * r1, x1 + way * max(r1 * abs(z), 1), y1 + 0.55 * r1),
                                 (x1, y1 + r1, x1 + way * 0.55 * r1 * abs(z), y1 + r1, x1, y1 + r1), (x0, y0 + r0, x0, y0 + r0, x0 - way * 0.55 * r0 * abs(z), y0 + r0),
                                 (x0 - way * r0 * abs(z), y0, x0 - way * r0 * abs(z), y0 + 0.55 * r0, x0 - way * r0 * abs(z), y0 - 0.55 * r0)])
                return Morph(frozen(now, seen), bk)

            def rim(f, j=j):
                a = aim(f) + 180 * j
                return lamp[0] + 212 * reach(f) * max(abs(cos(a)), 0.36), lamp[1]
            l = t.layer("beam", head, ip=first, o=B(lambda f, seen=seen: 100 if seen(f) else 0, 1))
            g = l.group(o=B(lambda f: min(100, 76 * power(f)), bk))
            end = B(frozen(rim, seen), bk)
            g.fill(cone(1.0), Grad(2, lamp, end, [(0, "#fff6c0", 0), (0.13, "#fff6c0", 0.1), (0.24, "#fff0a8", 0.85), (0.36, "#ffe26b", 0.68), (0.65, "#ffd23f", 0.32), (0.98, "#ffd23f", 0), (1, "#ffd23f", 0)]))
            g.fill(cone(0.5), Grad(2, lamp, end, [(0, "#ffffff", 0), (0.13, "#ffffff", 0.1), (0.26, "#ffffff", 0.9), (0.45, "#fff3b0", 0.55), (0.92, "#fff3b0", 0), (1, "#fff3b0", 0)]))
    beams(False)

    # ---- the rock ----
    rnd, n = random.Random(8), 9
    rings = [[(r * q * sin(a), y - 430 + 8 * (rnd.random() - 0.5) * (j > 0), r * q * cos(a)) for i in range(n)
              for a, q in ((360 * (i + 0.5 * (j % 2)) / n + 8 * (rnd.random() - 0.5) + 6, 1 + jit * 2 * (rnd.random() - 0.5)),)]
             for j, (r, y, jit) in enumerate(((104, 398, 0.05), (152, 424, 0.07), (184, 456, 0.03)))]
    faces = [rings[0]]
    for j in range(2):
        for i in range(n):
            a, b, i1 = rings[j], rings[j + 1], (i + 1) % n
            faces += [[a[i], a[i1], b[i]], [a[i1], b[i1], b[i]]] if (i + j) % 3 == 0 else [[a[i], a[i1], b[i1], b[i]]]
    rk = t.layer("rock", land, ip=9 if t.enters else 0)
    if t.enters:
        rk.clip(above(poly((20, 340), (492, 340), (492, 500), (20, 500))))
    solid3(rk, outward(faces, (0, 40, 0)), s.view(430), rock, w=16, edge=2, edge_o=30, step=step, gain=1.5, level=0.22)

    # ---- the tower: five bands, each a little wider than the one above ----
    def r_at(y):
        return lerp(48, 78, (y - 182) / 222)          # one straight line all the way down
    rk.stroke(arc(256, 404, 78, 78 * far, 0, 180, 6), red.dark, 17)
    white = lin((184, 0), (328, 0), "#cdbfc4", "#ffffff", "#ffffff", "#efe6e4", "#cbb9b4", "#a08d92")
    crimson = lin((184, 0), (328, 0), "#b81526", "#ff6a68", "#f0323e", "#e0222f", "#a30d1e", "#7a0f1c")
    tw = t.layer("tower", tower_, ip=9 if t.enters else 0)
    if t.enters:
        # What is not pulled out yet is inside the lowest band.
        foot = arc(256, 404, 86, 86 * far, 0, 180, 6)
        tw.clip(above(Path([(40, 0) * 3, *[(p[0], p[1], p[2], p[3], p[4], p[5]) for p in join(poly((40, 404), closed=False), foot.reverse(), poly((472, 404), closed=False)).pts], (472, 0) * 3])))
    glim = come(t, (0, 0.0), (blaze, 0.0), (blaze + 12, 1), (END, 1))
    wk = [blaze - 1, *range(blaze, blaze + 14, 3), END] if t.enters else 9
    lit = B(lambda f: mix("#5a2a3a", "#ffdf70", glim(f)), wk) if t.enters else "#ffdf70"
    girth = radius([(r_at(182), 182), (r_at(404), 404)])

    def window(g, y, w, h, az):
        q = join(arc(256, y, w, h, 180, 360, 4), poly((256 + w, y + h + 6), (256 - w, y + h + 6), closed=False))
        p = s.wrap(q, girth, az)
        g.group(o=s.facing(az, 8)).paint(p, (red.dark, 100, 11), lit)
    for i, (y0, y1) in enumerate(((182, 214), (214, 260), (260, 318), (318, 364), (364, 404))):
        g = tw.group(d=B(lambda f, i=i: (0, sunk(i)(f)), whole)) if i < 4 and t.enters else tw
        low = y1 + (9 if i < 4 else 0)
        a, b = r_at(y0), r_at(low)
        y2 = y0 + (7 if i else 0)          # above that the band over it has drawn its own edge
        g.stroke([poly((256 + q * r_at(y2), y2), (256 + q * b, low), closed=False) for q in (-1, 1)], red.dark, 17, cap=1)
        band = join(arc(256, y0, a, a * far, 180, 0, 6), arc(256, low, b, b * far, 0, 180, 6))
        g.fill(band, crimson if i % 2 else white)
        g.stroke(arc(256, y0 + 2, a, a * far, 8, 172, 6), "#ffffff" if i % 2 else "#8b7480", 3, o=35) if i else None
        if i == 0:
            g.fill(band, lin((0, 186), (0, 226), (0, "#1d1426", 0.55), (1, "#1d1426", 0)))
        if i == 4:
            g.fill(band, lin((0, 368), (0, 420), (0, "#1d1426", 0), (1, "#1d1426", 0.36)))
        g.fill(poly((256 - 0.86 * a, y0 + a * far * 0.5), (256 - 0.6 * a, y0 + a * far * 0.8), (256 - 0.6 * b, low + b * far * 0.8), (256 - 0.86 * b, low + b * far * 0.5)), "#ffffff", o=26)
        if i == 1:
            for az in (-57, 0, 57):
                window(g, 242, 10, 12, az)
        if i == 2:
            for q in s.wrap(text("100", FONT, 44, 257, 301, 0), girth):
                g.paint(q, (red.dark, 100, 12), lin((226, 280), (286, 322), *GOLD.fill[1:6]))
        if i == 3:
            for az in (-50, 50):
                window(g, 346, 9, 11, az)
        if i == 4:
            window(g, 392, 14, 14, 0)

    # ---- the lamp room ----
    hd = t.layer("lamp room", head, ip=9 if t.enters else 0)
    if t.enters:
        hd.clip(Morph(lambda f: (lambda y: poly((40, -20), (472, -20), (472, y), (40, y)))(min(260, sea_y + 10 - rise(f) - sunk(0)(f))), whole))
    floor_ = lathe(256, [(68, 164, 0), (68, 172, 0), (53, 192, 0)], far)
    hd.paint(floor_, (GOLD.dark, 100, 15), lin((188, 170), (324, 176), *round_bands(GOLD)))
    hd.fill(ell(256, 164, 64, 64 * far), lin((192, 152), (320, 176), "#6b3508", "#8f500c", "#5a2c06"))
    posts = 12

    def railing(front):
        way = (0, 180) if front else (180, 360)
        ring_ = arc(256, 136, 63, 63 * far, *way, 6)
        for i in range(posts):
            az = 360 * i / posts
            show = B(lambda f, az=az: 100 if (cos(az + yaw(f)) > 0) == front else 0, 1)
            if any(show.fn(f) for f in range(0, END + 1, 2)):
                g = hd.group(d=B(lambda f, az=az: s.at(f, 63, 0, az)[:2], step), o=show)
                g.stroke(poly((0, 136), (0, 162), closed=False), GOLD.dark, 9)
                g.stroke(poly((0, 136), (0, 162), closed=False), GOLD.fill[1], 3.2)
        hd.stroke(ring_, GOLD.dark, 13)
        hd.stroke(ring_, lin((193, 0), (319, 0), *GOLD.fill), 5.5)
    railing(False)
    room = join(arc(256, 98, 36, 36 * far, 180, 360, 4), arc(256, 166, 36, 36 * far, 0, 180, 4))
    hd.stroke(room, GOLD.dark, 14)
    hd.fill(room, "#6b4218")
    hd.fill(room, rad(lamp, 58, (0, "#ffffff"), (0.4, "#fff3a0"), (1, "#ffb52e")), o=B(lambda f: 100 * clamp(0.12 + power(f)), [0, blaze - 1, *range(blaze, blaze + 18, 2), *range(blaze + 22, END, 9), END] if t.enters else 9))
    for i in range(8):
        az = 45 * i + 22
        show = B(lambda f, az=az: 100 if cos(az + yaw(f)) > 0.08 else 0, 1)
        if any(show.fn(f) for f in range(0, END + 1, 2)):
            hd.group(d=B(lambda f, az=az: s.at(f, 36, 0, az)[:2], step), o=show).stroke(poly((0, 98), (0, 166), closed=False), GOLD.dark, 4.5)
    pk = [blaze - 1, *range(blaze, blaze + 20, 2), *range(blaze + 24, END, 9), END] if t.enters else 9
    core = hd.group(o=B(lambda f: min(100, 110 * power(f)), pk))
    glow(core, lamp, 44, "#ffffff", 0.95)
    core.fill(ell(*lamp, 13), "#ffffff")
    railing(True)
    cap = join(spline((205, 102, 0), (217, 66), (256, 44), (295, 66), (307, 102, 0), closed=False), arc(256, 102, 51, 51 * far, 0, 180, 5))
    hd.stroke(cap, red.dark, 16)
    body(hd, cap, red, w=6, edge=5)
    for i in range(10):
        # The ribs of the dome.
        az = 36 * i
        show = B(lambda f, az=az: 55 * clamp(3 * cos(az + yaw(f))), step)
        if any(show.fn(f) > 0 for f in range(0, END + 1, 2)):
            hd.stroke(s.morph(lambda f, az=az: spline((256, 46), (256 + 38 * sin(az + yaw(f)), 63 + 38 * far * cos(az + yaw(f))), (256 + 50 * sin(az + yaw(f)), 101 + 50 * far * cos(az + yaw(f))), closed=False)), red.dark, 4, o=show)
    hd.stroke(spline((222, 86), (232, 68), (250, 58), closed=False), "#ffffff", 7, o=85)
    hd.stroke(poly((256, 44), (256, 24), closed=False), GOLD.dark, 14)
    hd.stroke(ell(256, 20, 10), GOLD.dark, 12)
    body(hd, ell(256, 20, 10), GOLD, w=4, edge=0.1, hi=0, lo=0)

    fl = t.layer("flash", head, pivot=lamp, ip=blaze if t.enters else 0, s=B(lambda f: ((60 + 24 * power(f) + 10 * abs(sin(aim(f))) ** 3),) * 2, pk), o=B(lambda f: min(100, 84 * power(f)), pk))
    glow(fl, lamp, 112, "#fff0a0", 0.85)
    beams(True)

    # ---- the near water ----
    front, crest = water("sea", 26, 486, 450, 12, 0.0, 498, "#154a9e", ("#5cc0ff", "#2a86ee", "#1c60ca", "#154a9e"))
    front.stroke(crest(15, 12), "#ffffff", 8, o=92)
    front.stroke(crest(30, 28, 2, 6), "#a9e2ff", 5, o=60)
    for i, (x, y) in enumerate(((130, 480), (204, 487), (326, 486), (392, 477))):
        g = front.group(d=B(lambda f, i=i: (9 * math.sin(TAU * (f / END + i * 0.23)), 2 * math.sin(TAU * (f / END + i * 0.3))), 9))
        g.stroke(spline((x - 14, y + 2), (x, y - 4), (x + 14, y + 2), closed=False), "#8fd6ff", 4, o=60)

    if t.enters:
        def bead(g, i):
            drop(g, 0.8 + 0.2 * (i % 3))
        for q in (-1, 1):
            burst(t, None, (256 + 140 * q, 424), 5, 13, bead, power=160, up=0.6, spread_=84, dur=36, fall=0.95, lead=-90 + 20 * q, seed=6 + q, stagger=1.4, turn=30)
        for i, (x, y, t0) in enumerate(((150, 424, 30), (362, 426, 33), (186, 432, 38), (326, 434, 42))):
            # Water runs off the rock.
            mote(t, [(x, y), (x + (x - 256) * 0.05, y + 14), (x + (x - 256) * 0.09, y + 30)], t0, t0 + 24, shape=lambda g: drop(g, 0.8))
        for x, y, t0, k in ((92, 74, 96, 34), (424, 60, 116, 38)):
            spark(t, x, y, t0, k, dur=44, tint="#cfe0ff")
    else:
        for x, y, t0, k in ((92, 74, 14, 34), (424, 60, 74, 38), (104, 236, 128, 30)):
            spark(t, x, y, t0, k, dur=46, tint="#cfe0ff")
