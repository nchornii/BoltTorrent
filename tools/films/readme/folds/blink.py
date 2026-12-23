"""Does a text blink? For every quarter of a frame: which texts of a finished picture are seen. One that is gone for less than 60 ms and then stands at the same place again is a hole
between two elements that take turns.  blink.py NAME[-s][-theme] …"""
import sys; from pathlib import Path; sys.path.insert(0, str(Path(__file__).resolve().parents[2])); import make
from concurrent.futures import ProcessPoolExecutor
JS = """async dur => { const T = [...document.querySelectorAll('text')], A = document.getAnimations(), V = [], N = Math.round(dur * 240);
 for (const a of A) a.pause(); const seen = new Map();
 for (let i = 0; i < N; i++) { const t = (i + .5) / 240 * 1000; for (const a of A) a.currentTime = t; const now = new Map();
  for (const e of T) { if (getComputedStyle(e).visibility !== 'visible') continue; const b = e.getBoundingClientRect(), k = e.textContent + '|' + getComputedStyle(e).fontFamily; (now.get(k) || now.set(k, []).get(k)).push([b.x, b.y]); }
  V.push(now); }
 const out = [], near = (l, p, r) => l && l.some(q => Math.hypot(q[0] - p[0], q[1] - p[1]) < r);
 for (let i = 0; i < N; i++) for (const [k, l] of V[i]) for (const p of l) { const n = V[(i + 1) % N], r = k.indexOf('|') < 3 ? 5 : 14; if (near(n.get(k), p, r) || !near(V[(i - 1 + N) % N].get(k), p, .8)) continue; for (let j = 2; j <= 9; j++) if (near(V[(i + j) % N].get(k), p, r)) { out.push([+((i + 1) / 240).toFixed(3), j - 1, k.split('|')[0]]); break; } }
 return out; }"""
def one(n):
    f = make.ROOT / f"docs/media/readme/{n}.svg"
    with make.Film(f, 1000) as v: return n, v.eye.page.evaluate(JS, v.dur)
if __name__ == "__main__":
    with ProcessPoolExecutor(7) as ex:
        for n, o in ex.map(one, sys.argv[1:]): print(n, [f"{t} s, {q} quarter frames: {k}" for t, q, k in o] or "nothing blinks", flush=True)
