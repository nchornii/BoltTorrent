"""The program's own trophies (crates/bolttorrent_desktop/assets/trophies, drawn by tools/trophies) inside a film, as vectors with their own keyframes.

In a film:  g.drawImage({ href: "trophy:phoenix_in@4.2" }, x, y, size, size)     how it comes, once, from 4.2 s of the film on
            g.drawImage({ href: "trophy:phoenix@7.2" }, …)                       how it lives, round and round, its frame 0 at 7.2 s
            g.drawImage({ href: "trophy:phoenix" }, …)                           still, its frame 0 (as on the shelf); "trophy:phoenix~222327" in the shade of what is not reached yet, on that ground
rec.js leaves an <image> and its <use>s there; make.svg calls expand(), which puts the drawing in the place of each <use> (a copy made by <use> has a clock of its own, so what lives is written out). The files hold nothing but groups, paths, flat and gradient paints, plain
layers with a parent and one mask at most (tools/trophies/kit.py says so), so each of them becomes a <g>, a <path>, CSS keyframes and, for a changing outline, an <animate>.

  py -3.12 trophy.py check KEY …      the SVG beside rlottie at nine moments (needs rlottie-python), into the temp folder
"""
import gzip, json, math, re, sys
from pathlib import Path
HERE = Path(__file__).resolve().parent; TGS = HERE.parents[1] / "crates/bolttorrent_desktop/assets/trophies"; END = 180
LINEAR = (.167, .167, .833, .833)
def num(v, k=1): s = f"{v:.{k}f}"; s = s.rstrip("0").rstrip(".") if "." in s else s; s = "0" if s in ("-0", "") else s; return s.replace("0.", ".", 1) if s.startswith("0.") else s.replace("-0.", "-.", 1) if s.startswith("-0.") else s
def load(key): return json.loads(gzip.decompress((TGS / f"{key}.tgs").read_bytes()))
# ---- values that change: a list of (frame, value, ease to the next); ease: None straight, "hold", or a bezier -----------------------------------------------
def seq(p, flat=lambda v: v):
    if not isinstance(p, dict): return [(0, flat(p), None)]
    if p.get("a") != 1: return [(0, flat(p["k"]), None)]
    out = []
    for q in p["k"]:
        e = None
        if q.get("h"): e = "hold"
        elif "o" in q:
            one = lambda v: v[0] if isinstance(v, list) else v
            e = (one(q["o"]["x"]), one(q["o"]["y"]), one(q["i"]["x"]), one(q["i"]["y"])); e = None if all(abs(a - b) < .002 for a, b in zip(e, LINEAR)) or abs(e[0] - e[1]) < .001 and abs(e[2] - e[3]) < .001 else tuple(round(v, 3) for v in e)
        out.append((q["t"], flat(q["s"]), e))
    return out
nums = lambda v: list(v) if isinstance(v, (list, tuple)) else [v]
def bez(e, k):
    x1, y1, x2, y2 = e; lo, hi = 0., 1.
    for _ in range(30): m = (lo + hi) / 2; x = 3 * (1 - m) ** 2 * m * x1 + 3 * (1 - m) * m * m * x2 + m ** 3; lo, hi = (m, hi) if x < k else (lo, m)
    m = (lo + hi) / 2; return 3 * (1 - m) ** 2 * m * y1 + 3 * (1 - m) * m * m * y2 + m ** 3
def at(s, t):
    if t <= s[0][0]: return s[0][1]
    for (t0, a, e), (t1, b, _) in zip(s, s[1:]):
        if t < t1: k = 0 if e == "hold" else (t - t0) / (t1 - t0) if e is None else bez(e, (t - t0) / (t1 - t0)); return [x + (y - x) * k for x, y in zip(a, b)]
    return s[-1][1]
def slim(s, tol):
    """What was sampled every few frames keeps only the frames a straight line cannot stand for."""
    if len(s) > 1 and all(abs(x - y) < tol * .5 for q in s for x, y in zip(q[1], s[0][1])): return s[:1]
    out, i = [], 0
    while i < len(s):
        if s[i][2] is not None or i + 1 >= len(s): out.append(s[i]); i += 1; continue
        j = i + 1
        while j + 1 < len(s) and s[j][2] is None and all(abs(a + (b - a) * (s[m][0] - s[i][0]) / (s[j + 1][0] - s[i][0]) - c) <= tol for m in range(i + 1, j + 1) for a, b, c in zip(s[i][1], s[j + 1][1], s[m][1])): j += 1
        out.append(s[i]); i = j
    return out
class Act:
    """One trophy at one place of a film. mode: "in" (once, from `start`), "live" (round and round) or "still"."""
    def __init__(s, key, mode, start, dur, calm, tag): s.j = load(key); s.mode, s.start, s.dur, s.tag = mode, start, dur, tag; s.css, s.defs, s.names, s.n = [], [], {}, 0; s.calm = 0 if mode == "still" else min(END - .01, max(0, (calm - start) * 60)) if mode == "in" else (calm - start) * 60 % END
    # ---- keyframes: the frames of the drawing as shares of the animation it runs in ----
    def pc(s, f): return (s.start + f / 60) / s.dur if s.mode == "in" else f / END
    def cls(s, rules):   # rules: [(css property name, its list of values, write)]
        ids = []
        for l, write in rules:
            r, last = [], None
            for i, (f, v, e) in enumerate(l):
                p = s.pc(f); r.append(f"{num(min(1, max(0, p)) * 100, 3)}%{{{write(v)}{'' if e is None or i + 1 == len(l) else ';animation-timing-function:step-end' if e == 'hold' else ';animation-timing-function:cubic-bezier(' + ','.join(num(x, 3) for x in e) + ')'}}}")
            if s.pc(l[0][0]) > 1e-6: r.insert(0, f"0%{{{write(l[0][1])}}}")
            if s.pc(l[-1][0]) < 1 - 1e-6: r.append(f"to{{{write(l[-1][1])}}}")
            body = "".join(r); k = s.names.get(body)
            if not k: k = s.names[body] = f"{s.tag}k{len(s.names)}"; s.css.append(f"@keyframes {k}{{{body}}}")
            ids.append(k)
        name = ",".join(ids); c = s.names.get("." + name)
        if not c: c = s.names["." + name] = f"{s.tag}c{len(s.names)}"; s.css.append(f".{c}{{animation-name:{name}}}")
        return c
    def fix(s, l, tol): return [(0, at(l, s.calm), None)] if s.mode == "still" else slim(l, tol)
    def smil(s, attr, l, write):   # an outline, or the ends of a gradient
        f = [(min(1, max(0, s.pc(t))), v, e) for t, v, e in l]
        if f[0][0] > 0: f.insert(0, (0, f[0][1], None))
        if f[-1][0] < 1: f.append((1, f[-1][1], None))
        spl = any(e not in (None, "hold") for _, _, e in f[:-1]); sp = f' calcMode="spline" keySplines="{";".join("0 0 1 1" if e in (None, "hold") else " ".join(num(min(1, max(0, x)), 3) for x in e) for _, _, e in f[:-1])}"' if spl else ""
        live = f'dur="{num(s.dur if s.mode == "in" else 3, 3)}s"' + ("" if s.mode == "in" else f' begin="{num(-((3 - s.start % 3) % 3), 3)}s"')
        return f'<animate attributeName="{attr}" {live} repeatCount="indefinite"{sp} values="{";".join(write(v) for _, v, _ in f)}" keyTimes="{";".join(num(p, 4) for p, _, _ in f)}"/>'
    # ---- the parts ----
    def move(s, tr, body, fade=True):
        """A group with a transform; body is inside it."""
        p, r, z, a, o = (s.fix(seq(tr.get(k, d), nums), tol) for k, d, tol in (("p", [0, 0], .25), ("r", 0, .2), ("s", [100, 100], .3), ("a", [0, 0], .1), ("o", 100, 1.2))); at_, st, rules = [], [], []
        still = all(len(x) == 1 for x in (p, r, z)); an = a[0][1]
        if still:
            q, rr, zz = p[0][1], r[0][1][0], z[0][1]; w = []
            if rr or zz[0] != 100 or zz[1] != 100: w = [f"translate({num(q[0])} {num(q[1])})" if q[0] or q[1] else "", f"rotate({num(rr, 2)})" if rr else "", (f"scale({num(zz[0] / 100, 3)}" + (f" {num(zz[1] / 100, 3)}" if zz[0] != zz[1] else "") + ")") if zz[0] != 100 or zz[1] != 100 else "", f"translate({num(-an[0])} {num(-an[1])})" if an[0] or an[1] else ""]
            elif q[0] - an[0] or q[1] - an[1]: w = [f"translate({num(q[0] - an[0])} {num(q[1] - an[1])})"]
            w = "".join(w); at_ += [f'transform="{w}"'] if w else []
        else:
            for l, name, wr in ((p, "translate", lambda v: f"translate:{num(v[0])}px {num(v[1])}px"), (r, "rotate", lambda v: f"rotate:{num(v[0], 2)}deg"), (z, "scale", lambda v: f"scale:{num(v[0] / 100, 3)} {num(v[1] / 100, 3)}")):
                if len(l) > 1: rules.append((l, wr))
                elif l[0][1] != ([100, 100] if name == "scale" else [0] if name == "rotate" else [0, 0]): st.append(wr(l[0][1]))
            if an[0] or an[1]: at_.append(f'transform="translate({num(-an[0])} {num(-an[1])})"')
        if fade:
            if len(o) > 1: rules.append((o, lambda v: f"opacity:{num(v[0] / 100, 2)}"))
            elif o[0][1][0] < 99.5: at_.append(f'opacity="{num(o[0][1][0] / 100, 2)}"')
            if len(o) == 1 and o[0][1][0] <= .2: return ""
        if rules: at_.insert(0, f'class="{s.cls(rules)}"')
        if st: at_.append(f'style="{";".join(st)}"')
        return f"<g {' '.join(at_)}>{body}</g>" if at_ and body else body
    def outline(s, shapes):
        """The paths of a leaf as one: (its keyframes as flat numbers, how to write them)."""
        ls = [seq(q["ks"], lambda v: v[0] if isinstance(v, list) else v) for q in shapes]; flat = lambda v: [x for a, i, o in zip(v["v"], v["i"], v["o"]) for x in (*a, *i, *o)]; ls = [[(t, flat(v), e) for t, v, e in l] for l in ls]; closed = [(q["ks"]["k"][0]["s"][0] if isinstance(q["ks"]["k"][0]["s"], list) else q["ks"]["k"][0]["s"])["c"] if q["ks"].get("a") == 1 else q["ks"]["k"]["c"] for q in shapes]; cut = [len(l[0][1]) for l in ls]
        moving = [l for l in ls if len(l) > 1]
        if not moving: one = [(0, [x for l in ls for x in l[0][1]], None)]
        elif len(ls) == 1 and not any(e not in (None, "hold") and (e[1] < 0 or e[1] > 1 or e[3] < 0 or e[3] > 1) for _, _, e in ls[0]): one = ls[0]
        else:   # several outlines, or a move past its mark: looked at every other frame
            ts = sorted({t for l in moving for t, _, _ in l} | {t for l in moving for (a, _, e), (b, _, _) in zip(l, l[1:]) if e for t in range(math.ceil(a), math.floor(b) + 1, 2)}); one = [(t, [x for l in ls for x in at(l, t)], None) for t in ts]
        big = max(map(abs, one[0][1]), default=0) > 24; k = 1 if big else 2
        def write(v, curves=False):
            d, at0 = [], 0
            for n, c in zip(cut, closed):
                w = v[at0:at0 + n]; at0 += n; P = [(w[i], w[i + 1], w[i] + w[i + 2], w[i + 1] + w[i + 3], w[i] + w[i + 4], w[i + 1] + w[i + 5]) for i in range(0, n, 6)]
                if not P: continue
                f = lambda *x: "".join((" " if i and q[0] != "-" else "") + q for i, q in enumerate(num(y, k) for y in x)); d.append("M" + f(*P[0][:2])); X, Y = (round(z, k) for z in P[0][:2])
                for a, b in zip(P, P[1:] + (P[:1] if c else [])):
                    line = not curves and abs(a[4] - a[0]) + abs(a[5] - a[1]) + abs(b[2] - b[0]) + abs(b[3] - b[1]) < .02
                    if curves: d.append("C" + f(a[4], a[5], b[2], b[3], b[0], b[1]))
                    elif line: line_end = b is P[0]; d.append("" if line_end and c else "l" + f(b[0] - X, b[1] - Y))
                    else: d.append("c" + f(a[4] - X, a[5] - Y, b[2] - X, b[3] - Y, b[0] - X, b[1] - Y))
                    X, Y = round(X + round(b[0] - X, k), k), round(Y + round(b[1] - Y, k), k)
                if c: d.append("Z")
            return "".join(d)
        return s.fix(one, .45 if big else .1), write
    def paint(s, q):
        """The colour of a paint: an attribute value and what of it changes."""
        if q["ty"] in ("fl", "st"):
            c = s.fix(seq(q["c"], nums), .012); hx = lambda v: "#" + "".join(f"{round(min(1, max(0, x)) * 255):02x}" for x in v[:3]); return hx(c[0][1]), (c, hx) if len(c) > 1 else None
        n, k = q["g"]["p"], seq(q["g"]["k"], nums)[0][1]; col = [(k[i], k[i + 1:i + 4]) for i in range(0, n * 4, 4)]; al = [(k[i], k[i + 1]) for i in range(n * 4, len(k), 2)]
        def mixat(l, o, f=lambda v: v): a = [(p, nums(v)) for p, v in l]; return a[0][1] if o <= a[0][0] else a[-1][1] if o >= a[-1][0] else next([x + (y - x) * ((o - p) / ((r - p) or 1)) for x, y in zip(v, w)] for (p, v), (r, w) in zip(a, a[1:]) if o <= r)
        os_ = sorted({round(o, 4) for o, _ in col} | {round(o, 4) for o, _ in al}); st = "".join(f'<stop offset="{num(o, 3)}" stop-color="#{"".join(f"{round(min(1, max(0, x)) * 255):02x}" for x in mixat(col, o))}"' + (f' stop-opacity="{num(mixat(al, o)[0], 2)}"' if al and mixat(al, o)[0] < .995 else "") + "/>" for o in os_)
        a, b = s.fix(seq(q["s"], nums), .4), s.fix(seq(q["e"], nums), .4); id_ = f"{s.tag}g{s.n}"; s.n += 1; anim = ""; lin = q["t"] == 1
        A = {"x1": lambda t: at(a, t)[0], "y1": lambda t: at(a, t)[1], "x2": lambda t: at(b, t)[0], "y2": lambda t: at(b, t)[1]} if lin else {"cx": lambda t: at(a, t)[0], "cy": lambda t: at(a, t)[1], "r": lambda t: math.hypot(at(b, t)[0] - at(a, t)[0], at(b, t)[1] - at(a, t)[1])}
        ts = sorted({t for l in (a, b) if len(l) > 1 for t, _, _ in l} | {t for l in (a, b) for (x, _, e), (y, _, _) in zip(l, l[1:]) if e for t in range(math.ceil(x), math.floor(y) + 1, 6)})
        if ts:
            for name, fn in A.items():
                l = slim([(t, [fn(t)], None) for t in ts], .4)
                if len(l) > 1: anim += s.smil(name, l, lambda v: num(v[0]))
        T = "linearGradient" if lin else "radialGradient"; s.defs.append(f'<{T} id="{id_}" gradientUnits="userSpaceOnUse" {" ".join(f"""{n}="{num(f(s.calm))}\"""" for n, f in A.items())}>{st}{anim}</{T}>'); return f"url(#{id_})", None
    def leaf(s, it):
        sh = [q for q in it if q["ty"] == "sh"]; tm = next((q for q in it if q["ty"] == "tm"), None); paints = [q for q in it if q["ty"] in ("fl", "st", "gf", "gs")]
        if not sh or not paints: return ""
        l, write = s.outline(sh); mv = len(l) > 1; d = write(at(l, s.calm) if mv else l[0][1]); out = ""; paints = paints[::-1]; i = 0
        while i < len(paints):
            two = [paints[i]]; i += 1
            if two[0]["ty"] in ("fl", "gf") and i < len(paints) and paints[i]["ty"] in ("st", "gs"): two.append(paints[i]); i += 1
            A, rules, gone = [], [], True
            for q in two:
                f = q["ty"] in ("fl", "gf"); n = "fill" if f else "stroke"; c, ch = s.paint(q); o = s.fix(seq(q["o"], nums), 1.2); A.append(f'{n}="{c}"')
                if ch: rules.append((ch[0], lambda v, n=n, h=ch[1]: f"{n}:{h(v)}"))
                if len(o) > 1: rules.append((o, lambda v, n=n: f"{n}-opacity:{num(v[0] / 100, 2)}"))
                elif o[0][1][0] < 99.5: A.append(f'{n}-opacity="{num(o[0][1][0] / 100, 2)}"')
                gone = gone and len(o) == 1 and o[0][1][0] <= .2
                if f and q.get("r") == 2: A.append('fill-rule="evenodd"')
                if not f:
                    w = s.fix(seq(q["w"], nums), .15); A.append(f'stroke-width="{num(w[0][1][0], 2)}"')
                    if len(w) > 1: rules.append((w, lambda v: f"stroke-width:{num(v[0], 2)}px"))
                    A += [f'stroke-linecap="{["", "butt", "round", "square"][q["lc"]]}"'] if q["lc"] != 1 else []; A += [f'stroke-linejoin="{["", "miter", "round", "bevel"][q["lj"]]}"'] if q["lj"] != 1 else []
                    if tm:
                        a, b, z = (seq(tm[k], nums) for k in ("s", "e", "o")); ts = sorted({t for u in (a, b, z) for t, _, _ in u} | {t for u in (a, b, z) for (x, _, e), (y, _, _) in zip(u, u[1:]) if e for t in range(math.ceil(x), math.floor(y) + 1, 3)}); D = s.fix([(t, [max(0, at(b, t)[0] - at(a, t)[0]), at(a, t)[0] + at(z, t)[0] / 3.6], None) for t in ts], .4); wr = lambda v: f"stroke-dasharray:{num(v[0], 2)} 200;stroke-dashoffset:{num(-v[1], 2)}"; A.append('pathLength="100"')
                        if len(D) > 1: rules.append((D, wr))
                        else: A.append(f'style="{wr(D[0][1])}"')
            if gone: continue
            if two[0]["ty"] in ("st", "gs"): A.insert(0, 'fill="none"')
            c = s.cls(rules) if rules else ""; a = " ".join(A); C = lambda *n: (lambda z: f' class="{z}"' if z else "")(" ".join(x for x in (*n, c) if x))
            if not mv: out += f'<path d="{d}" {a}{C()}/>'
            else: w2 = lambda v: write(v, True); out += f'<path d="{d}" {a}{C("tz")}/><path d="{w2(l[0][1])}" {a}{C("tl")}>{s.smil("d", l, w2)}</path>'
        return out
    def group(s, it):
        if any(q["ty"] == "sh" for q in it): body = s.leaf(it)
        else: body = "".join(s.group(q["it"]) for q in reversed(it) if q["ty"] == "gr")
        tr = next((q for q in it if q["ty"] == "tr"), None); return s.move(tr, body) if tr and body else body
    def svg(s):
        by = {L["ind"]: L for L in s.j["layers"]}; out, open_ = "", []
        def ups(L):
            c, p = [], L.get("parent")
            while p is not None: c.insert(0, p); p = by[p].get("parent")
            return c
        items = []
        for L in reversed(s.j["layers"]):
            if L["ty"] != 4 or s.mode == "still" and not L["ip"] <= s.calm < L["op"]: continue
            body = "".join(s.group(q["it"]) for q in reversed(L["shapes"]) if q["ty"] == "gr")
            if not body: continue
            for m in L.get("masksProperties", []):
                l, w = s.outline([dict(ks=m["pt"])]); id_ = f"{s.tag}m{s.n}"; s.n += 1; s.defs.append(f'<clipPath id="{id_}">' + (f'<path d="{w(l[0][1])}"/>' if len(l) == 1 else f'<path class="tz" d="{w(at(l, s.calm))}"/><path class="tl" d="{w(l[0][1], True)}">{s.smil("d", l, lambda v: w(v, True))}</path>') + "</clipPath>"); body = f'<g clip-path="url(#{id_})">{body}</g>'
            seen = []
            if s.mode != "still" and (L["ip"] > 0 or L["op"] < END): seen = [([(0, [0], "hold")] * (L["ip"] > 0) + [(L["ip"], [1], "hold")] + [(L["op"], [0], "hold")] * (L["op"] < END), lambda v: f"opacity:{v[0]}")]   # not visibility: a visible part would show through a hidden trophy
            body = s.move(L["ks"], body); items.append((ups(L), f'<g class="{s.cls(seen)}">{body}</g>' if seen else body))
        def nest(l, depth):   # neighbours that hang on the same thing share its group
            o, i = "", 0
            while i < len(l):
                if len(l[i][0]) == depth: o += l[i][1]; i += 1; continue
                p, j = l[i][0][depth], i
                while j < len(l) and len(l[j][0]) > depth and l[j][0][depth] == p: j += 1
                o += s.move(by[p]["ks"], nest(l[i:j], depth + 1), False); i = j
            return o
        return nest(items, 0)
SHADE = '<filter id="tshade{3}" color-interpolation-filters="sRGB"><feColorMatrix values=".3 0 0 0 {0} 0 .3 0 0 {1} 0 0 .3 0 {2} 0 0 0 1 0"/></filter>'
def expand(x, dur, calm):
    """x: a finished SVG in which trophies are only named."""
    made, css, defs, n = {}, [], [], [0]
    def one(m):
        a = dict(re.findall(r'([\w-]+)="([^"]*)"', m[1])); key, shade, start = re.match(r"trophy:(\w+?)(?:~([0-9a-f]{6}))?(?:@([\d.]+))?$", a.pop("href")).groups(); w = float(a.pop("width")); a.pop("height"); mode = "still" if start is None else "in" if key.endswith("_in") else "live"; k = (key, mode, start)
        if k not in made:
            t = Act(key, mode, float(start or 0), dur, calm, f"t{n[0]}"); n[0] += 1; body = t.svg(); defs.append("".join(t.defs)); css.append("".join(t.css) + (f".{t.tag} *{{animation-duration:3s;animation-delay:{num(-((3 - t.start % 3) % 3), 3)}s}}" if mode == "live" else "")); made[k] = (t.tag, f'<g class="{t.tag}">{body}</g>'); defs.append(f'<g id="{t.tag}">{body}</g>' if mode == "still" else "")
        tag, body = made[k]; inner = f'<use href="#{tag}"/>' if mode == "still" else body; rest = "".join(f' {q}="{v}"' for q, v in a.items()); return f'<g{rest}><g transform="scale({num(w / 512, 4)})"' + (f' filter="url(#tshade{shade})"' if shade else "") + f">{inner}</g></g>"
    pics = {m[1]: m[2] for m in re.finditer(r'<image id="(p\d+)" ([^>]*href="trophy:[^>]*?)/>', x)}
    if not pics: return x
    y = re.sub(r'<image id="p\d+" [^>]*href="trophy:[^>]*?/>', "", x); y = re.sub(r'<use href="#(p\d+)"([^>]*?)/>', lambda m: one({1: m[2] + " " + pics[m[1]].replace('preserveAspectRatio="none" ', "")}) if m[1] in pics else m[0], y)
    css.append(".tz{display:none}@media(prefers-reduced-motion:reduce){.tz{display:inline}.tl{display:none}}")
    for c in sorted(set(re.findall(r"url\(#tshade(\w{6})\)", y))): defs.append(SHADE.format(*(num(int(c[i:i + 2], 16) / 255 * .7, 3) for i in (0, 2, 4)), c))
    return y.replace("</style>", "".join(css) + "</style>", 1).replace("</defs>", "".join(defs) + "</defs>", 1)
if __name__ == "__main__":
    import io; import make; from PIL import Image; from rlottie_python import LottieAnimation; import numpy as np
    for key in sys.argv[2:]:
        x = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512"><style>*{{animation-duration:3s;animation-timing-function:linear;animation-iteration-count:infinite}}@media(prefers-reduced-motion:reduce){{*{{animation-delay:-1s!important}}}}</style><defs></defs><image href="trophy:{key}@0" width="512" height="512"/></svg>\n'; f = make.TOP / f"out/trophy-{key}.svg"; f.write_text(expand(x, 3, 1), "utf-8"); a = LottieAnimation.from_data(gzip.decompress((TGS / f"{key}.tgs").read_bytes()).decode()); T = [0, 20, 40, 60, 80, 100, 125, 150, 175]; o = Image.new("RGB", (len(T) * 212, 424), "#222327"); worst = 0
        with make.Film(f, 210, bg="#222327") as v:
            for i, t in enumerate(T):
                p = v.pic(t / 60 + 1e-4); im = np.asarray(a.render_pillow_frame(frame_num=t, width=210, height=210).convert("RGBA"), dtype=np.float32); al = im[..., 3:] / 255; r = Image.fromarray(np.clip(im[..., :3] + np.array([0x22, 0x23, 0x27]) * (1 - al), 0, 255).astype(np.uint8)); o.paste(p, (i * 212, 0)); o.paste(r, (i * 212, 212)); e = float(np.abs(np.asarray(p, dtype=np.float32) - np.asarray(r, dtype=np.float32)).mean()); worst = max(worst, e)
        o.save(make.TOP / f"look/trophy-{key}.png"); print(key, f"{f.stat().st_size / 1e3:.0f} KB, {len(gzip.compress(f.read_bytes())) / 1e3:.0f} on the way (tgs {(TGS / f'{key}.tgs').stat().st_size / 1e3:.0f}), farthest from rlottie {worst:.2f} of 255", make.TOP / f"look/trophy-{key}.png")
