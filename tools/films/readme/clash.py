"""Are there texts over each other, or words cut in half? Every frame of a film is drawn into the recorder and every text is probed: behind which edges it lies, what covers it, which other text shares its place.
  py -3.12 tools/films/readme/clash.py readme-looks 1.85 2.95      (seconds of the file)      prints each pair and each cut word with its frames; 3 frames of a cut are allowed"""
import sys; from pathlib import Path; sys.path.insert(0, str(Path(__file__).resolve().parents[1])); from make import *
JS = r"""([a, b]) => { const out = []; for (let f = Math.round(a * 60); f <= Math.round(b * 60); f++) {
  const t = (f / 60 + (FILM.from || 0)) % FILM.dur, r = new Rec(); FILM.draw(r, t, t); const texts = [], order = []; let z = 0;
  const walk = (l, clips) => { for (const o of l.ch) { z++; if (o.carry) continue; if (o.clip) { walk(o, o.t === "rect" ? [...clips, o] : clips); continue; } if (o.t === "text" && o.a > .12) { RULER.font = `${o.wt} ${o.size}px ${o.fam}`; RULER.letterSpacing = o.track + "px"; const k = o.M[0], w = RULER.measureText(o.s).width * k, h = o.size * o.M[3]; if (o.s.trim() && w > 1) texts.push({ s: o.s, z, clips, x: o.M[4], y: o.M[5] - .72 * h, w, h: .72 * h, a: o.a }); } if (o.t === "rect" && o.fill && o.a > .9 && o.fill[3] > .9) order.push({ z, clips, x: o.x, y: o.y, w: o.w, h: o.h }); } }; walk(r.root, []);
  const inn = (q, x, y) => x >= q.x && x <= q.x + q.w && y >= q.y && y <= q.y + q.h, seen = (T, x, y) => T.clips.every(c => inn(c, x, y)) && x > 0 && x < FILM.w && !order.some(q => q.z > T.z && inn(q, x, y) && q.clips.every(c => inn(c, x, y)));
  for (const T of texts) { T.p = []; const N = Math.max(5, Math.min(30, Math.round(T.w / 7))); let v = 0; for (let i = 0; i < N; i++) for (let j = 0; j < 3; j++) { const x = T.x + T.w * (i + .5) / N, y = T.y + T.h * (j + .5) / 3; if (seen(T, x, y)) { v++; T.p.push([x, y]); } } T.v = v / (N * 3); }
  const cut = texts.filter(T => T.v > .06 && T.v < .94).map(T => [T.s + " @" + Math.round(T.y / 40), +T.v.toFixed(2)]), over = []; for (let i = 0; i < texts.length; i++) for (let j = i + 1; j < texts.length; j++) { const A = texts[i], B = texts[j]; if (A.s === B.s && Math.abs(A.x - B.x) < 1 && Math.abs(A.y - B.y) < 1) continue; const n = A.p.filter(([x, y]) => inn(B, x, y) && seen(B, x, y)).length; if (n > 1) over.push([A.s, B.s]); } out.push([f / 60, cut, over]); } return out; }"""
def run(n, a, b):
    with Site(film_file(n)) as s, Eye() as e: e.page.goto(f"{s.url}/page.html?rec&theme=dark&lang=en"); e.page.evaluate("ready()"); res = e.page.evaluate(JS, [a, b])
    spans = {}
    for i, (t, cut, over) in enumerate(res):
        for k in [("cut", c[0]) for c in cut] + [("over", " | ".join(o)) for o in over]:
            l = spans.setdefault(k, []); l[-1].append((i, t)) if l and l[-1][-1][0] == i - 1 else l.append([(i, t)])
    bad = 0
    for (k, w), l in sorted(spans.items(), key=lambda q: (q[0][0], q[1][0][0][1])):
        for r in l:
            if k == "over" or len(r) > 3: bad += 1; print(f"  {k:4} {len(r):3} frames  {r[0][1]:.2f}-{r[-1][1]:.2f}  {w}")
    print(f"{n} {a}-{b}: {len(res)} frames, {bad} faults")
if __name__ == "__main__": sys.stdout.reconfigure(encoding="utf-8"); run(sys.argv[1], float(sys.argv[2]), float(sys.argv[3]))
