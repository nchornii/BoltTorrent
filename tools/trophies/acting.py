"""How a trophy acts. A trophy is a three-second scene: it gathers itself, does one big thing that is its
own, takes the consequence and comes back to rest. These are the moves those scenes are made of; every
one starts and ends at rest, so the loop closes by itself. STYLE.md says how to stage a scene.

All of them are functions of the frame (`f`), to be added, multiplied and handed to `pose`.
"""
import random

from parts import *  # noqa: F403
from parts import keyed


# ---- curves ------------------------------------------------------------------------------------------

def settle(f, t0, amp, period=22, decay=0.075):
    """What a hit leaves behind: full swing at once at t0, then smaller and smaller ones."""
    return 0.0 if f < t0 else amp * math.exp(-decay * (f - t0)) * math.cos(TAU * (f - t0) / period)


def swell(f, t0, t1):
    """0 before t0, 1 after t1, eased."""
    return smooth((f - t0) / (t1 - t0))


def during(f, t0, t1, soft=8):
    """1 between the two frames, 0 outside, eased over `soft` frames at both ends."""
    return smooth((f - t0) / soft) * (1 - smooth((f - t1 + soft) / soft))


def calm(f, soft=10):
    """0 at both ends of the loop: multiply a shake by it and the loop closes."""
    return smooth(f / soft) * (1 - smooth((f - END + soft) / soft))


def spin(t0, t1, turns=1, wind=16, over=12, home=22):
    """Degrees of a whole turn: it winds up the other way, goes round, passes the mark, comes back."""
    full = 360 * turns
    way = 1 if turns > 0 else -1
    return keyed((0, 0), (t0, 0), (t0 + 12, -wind * way, "go"), (t1, full + over * way),
                 (t1 + home // 2, full - over * 0.3 * way), (t1 + home, full), (END, full))


def leap(h, t0=14, air=36, crouch=0.16, stretch=0.12, land=0.2, wind=12, ring_=0.05):
    """A jump with weight. Returns (y(f), squash(f)): the offset, and how much it is flattened
    (above 0) or drawn out (below 0). It crouches for `wind` frames before it leaves at t0 + wind."""
    up = t0 + wind
    down = up + air
    tail = min(1.0, (END - down - 5) / 41)      # a late landing calms down sooner, so that the loop closes
    assert tail > 0.4, f"it lands at {down}: too late to come to rest"

    def y(f):
        k = (f - up) / air
        return -4 * h * k * (1 - k) if 0 < k < 1 else 0.0

    bend = keyed((0, 0), (t0, 0), (up - 3, crouch), (up + 4, -stretch), (up + air * 0.5, 0), (down - 3, -stretch * 0.8),
                 (down + 5, land), *[(down + round(5 + a * tail), land * v) for a, v in ((10, -0.36), (20, 0.16), (31, -ring_), (41, 0))])
    return y, bend


def come(t, *keys):
    """A value on its way in: `keys` in the first act, where it arrived in the calm one."""
    if t.enters:
        return keyed(*keys)
    last = keys[-1][1]
    return lambda f: last


def sway(amp, cycles=1, phase=0.0):
    """The calm swing: a sine that closes the loop."""
    return lambda f: amp * math.sin(TAU * (cycles * f / END + phase))


def add(*fns):
    return lambda f: sum(fn(f) for fn in fns)


# ---- bodies ------------------------------------------------------------------------------------------

def _shear(m):
    """[[1, m], [0, 1]] as turn, stretch, turn: (degrees, stretch, degrees); goes smoothly through 0."""
    s, half = (m + math.sqrt(m * m + 4)) / 2, math.degrees(math.atan(m / 2)) / 2
    return 45 - half, s, -45 - half


def pose(t, name, parent=None, pivot=(256, 480), d=None, r=None, lean=None, squash=None, k=None, step=2):
    """The null a whole body hangs on. All arguments are functions of the frame:

    d       (dx, dy)            r       degrees           k     a scale, 1 = as drawn
    squash  > 0 flatter and wider, < 0 taller and thinner; the volume stays
    lean    the top goes sideways while the foot stays planted (0.2 = 20 px for each 100 px of height)

    Lean is what makes a stiff picture alive: a body leans into a move and whips past when it stops.
    """
    zero = (lambda f: 0.0)
    d, r, lean, squash, k = d or (lambda f: (0.0, 0.0)), r or zero, lean or zero, squash or zero, k or (lambda f: 1.0)

    def size(f):
        q = squash(f)
        return 100 * k(f) * (1 + q), 100 * k(f) / (1 + q)
    if lean is zero:
        return t.null(name, parent, pivot=pivot, d=B(d, step), r=B(r, step), s=B(size, step))
    outer = t.null(name + " lean", parent, pivot=pivot, d=B(d, step), r=B(lambda f: r(f) + _shear(-lean(f))[0], step),
                   s=B(lambda f: (100 * _shear(-lean(f))[1], 100 / _shear(-lean(f))[1]), step))
    return t.null(name, outer, pivot=pivot, r=B(lambda f: _shear(-lean(f))[2], step), s=B(size, step))


def shadow_of(t, y, r=120, cx=256, height=None, wide=None):
    """The shadow on the floor under something that jumps: smaller and paler the higher it is.
    `height(f)`: its offset (negative is up), `wide(f)`: how much it is flattened."""
    height, wide = height or (lambda f: 0.0), wide or (lambda f: 0.0)
    g = ground(t, cx, y, r)

    def far(f):
        return clamp(1 + height(f) / 190, 0.35, 1.0)
    g.tr["s"] = B(lambda f: (100 * far(f) * (1 + wide(f)), 14 * far(f)), 3)
    g.tr["o"] = B(lambda f: 100 * far(f), 4)
    return g


# ---- things that fly about ---------------------------------------------------------------------------

def burst(t, parent, c, n, t0, draw, power=150, up=0.55, spread_=150, dur=54, grow=1.0, fall=1.0, seed=1, stagger=1.2, flip=False, turn=240, lead=-90):
    """`n` small things thrown out of the point c, each on its own arc, and gone before they land.

    draw(layer, i)   draws the i-th one round (0, 0)
    power            how far the fastest goes, px       lead     the middle direction (-90: up)
    spread_          the fan they leave in, degrees     fall     gravity, 0: straight lines
    flip             they turn over in the air like coins and confetti
    """
    rnd = random.Random(seed)
    for i in range(n):
        a = math.radians(lead + spread_ * ((i + 0.5) / n - 0.5) + rnd.uniform(-9, 9))
        v = power * (up + (1 - up) * rnd.random())
        b0 = round(t0 + stagger * ((i * 5) % n))
        life = min(round(dur * rnd.uniform(0.82, 1.08)), END - b0)
        if life < 12:
            continue
        r0, spin_ = rnd.uniform(0, 360), rnd.choice((-1, 1)) * turn * rnd.uniform(0.6, 1.2)
        beat, ph = rnd.uniform(0.16, 0.26), rnd.uniform(0, 6)

        def at(f, a=a, v=v, b0=b0, life=life):
            q = (f - b0) / life
            go = 1 - (1 - q) ** 2.1
            return c[0] + math.cos(a) * v * go, c[1] + math.sin(a) * v * go + fall * power * 0.85 * q * q

        def size(f, b0=b0, life=life, beat=beat, ph=ph):
            q = (f - b0) / life
            s = 100 * grow * smooth(q / 0.14) * (1 - smooth((q - 0.72) / 0.28))
            return (s * max(abs(math.cos(f * beat + ph)), 0.12) if flip else s), s
        l = t.layer("bit", parent, pivot=(0, 0), ip=b0, op=b0 + life, d=B(at, 4, b0, b0 + life), s=B(size, 3, b0, b0 + life),
                    r=B(lambda f, r0=r0, s=spin_, b0=b0, life=life: r0 + s * (f - b0) / life, 6, b0, b0 + life))
        draw(l, i)


def confetti(colours=("#ff4d6d", "#ffd23f", "#2ec4ff", "#7be04e", "#b07bff"), w=15, h=9):
    def draw(g, i):
        g.fill(rrect(-w / 2, -h / 2, w, h, 2.5), colours[i % len(colours)])
    return draw


def coins(r=15, mat=GOLD):
    def draw(g, i):
        c = ell(0, 0, r)
        g.stroke(c, mat.dark, r * 0.5)
        g.fill(c, lin((-r, -r), (r, r), *mat.fill))
        g.stroke(ell(0, 0, r * 0.62), mat.line[1], r * 0.18)
    return draw


def stars(r=14, mat=GOLD):
    def draw(g, i):
        k = r * (0.75 + 0.25 * (i % 3) / 2)
        s = star(0, 0, k, k * 0.5, 5, round_out=k * 0.16)
        g.stroke(s, mat.dark, k * 0.62)
        g.fill(s, lin((-k, -k), (k, k), *mat.fill[:5]))
    return draw


def hearts(r=15, colour="#ff3d63"):
    m = enamel(colour)

    def draw(g, i):
        k = r / 15 * (0.8 + 0.2 * (i % 2))
        p = Path([(0, 14, 0, 14, 0, 14), (-15, -3, -15, 5, -15, -13), (0, -6, -2, -14, 2, -14), (15, -3, 15, -13, 15, 5)]).scale(k, c=(0, 0))
        g.stroke(p, m.dark, 7 * k)
        g.fill(p, lin((-10, -12), (8, 12), *m.fill))
        g.fill(ell(-6 * k, -5 * k, 3.4 * k, 2.4 * k, -30), "#ffffff", o=90)
    return draw


def drops(r=9, colour="#59c2ff", dark="#1a63b8"):
    def draw(g, i):
        k = r * (0.7 + 0.3 * (i % 3) / 2)
        g.stroke(ell(0, 0, k), dark, k * 0.6)
        g.fill(ell(0, 0, k), rad((-k * 0.3, -k * 0.4), k * 1.5, (0, "#ffffff"), (0.45, colour), (1, dark)))
    return draw


def dust(t, parent, x, y, t0, k=1.0, side=0, colour="#d9dde8", dur=30):
    """Puffs kicked up where something lands. side: -1 or 1 one way, 0 both ways. Put it on the canvas
    before the thing that lands: the dust comes out from under it."""
    dark = tone(colour, -0.16)
    dur = min(dur, END - t0 - 2)
    for s in ((-1, 1) if side == 0 else (side,)):
        l = t.layer("dust", parent, pivot=(0, 0), ip=t0, op=t0 + dur,
                    d=K((t0, (x + s * 8 * k, y + 4 * k), "out"), (t0 + dur, (x + s * 74 * k, y - 8 * k))),
                    s=K((t0, (35 * s, 30), "out"), (t0 + round(dur * 0.4), (100 * s, 100), "in"), (t0 + dur, (62 * s, 8))),
                    o=K((t0, 100), (t0 + round(dur * 0.5), 92, "in"), (t0 + dur, 0)))
        # One cloud of three puffs, trailing off behind: outlined together, then filled together.
        puffs = [ell(0, -11 * k, 17 * k, 16 * k), ell(-21 * k, -7 * k, 13 * k, 11 * k), ell(17 * k, -5 * k, 11 * k, 9 * k)]
        l.stroke(puffs, dark, 6 * k)
        for p in puffs:
            x0, y0, x1, y1 = p.bbox()
            l.fill(p, lin(((x0 + x1) / 2, y0), ((x0 + x1) / 2, y1), "#ffffff", colour, mix(colour, dark, 0.55)))


def splash(t, parent, x, y, t0, k=1.0, n=7, colour="#59c2ff"):
    burst(t, parent, (x, y), n, t0, drops(9 * k, colour), power=92 * k, spread_=130, dur=38, fall=1.25, seed=round(x + y + t0), stagger=0.4, turn=0)


def wink(g, paths, t0, dur=22, o=80, colour="#ffffff", every=0, box=None):
    """Light that catches parts one after another (leaves, stones, facets): each path flashes, `every`
    frames after the one before it."""
    for i, p in enumerate(paths if isinstance(paths, (list, tuple)) else [paths]):
        a = t0 + i * every
        if a + dur <= END:
            g.fill(p, colour, o=K((a, 0, "out"), (a + round(dur * 0.3), o, "soft"), (a + dur, 0)))


def halo(t, c, r, colour, o=0.5, beat=None, parent=None, name="halo"):
    """Light behind the thing. beat(f): its strength, 1 = as given."""
    l = t.layer(name, parent, pivot=c, s=B(lambda f: (100 * (beat(f) if beat else 1),) * 2, 4))
    glow(l, c, r, colour, o)
    return l
