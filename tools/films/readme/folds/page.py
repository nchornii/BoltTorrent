"""The README in motion, and the distances on it (../../page.py shows it still).
  py -3.12 tools/films/readme/folds/page.py html           README.md as two pages in the temp folder
  … measure                                                 the distances between the pictures -> ../plan.js (gap) and pass.json (when the torrent is at a row)
  … tick NAME [n from to] [--skew 120] [--phone]             n moments around the fall out of a story picture, look/tick.jpg; --skew: every picture late by up to so many ms, as over a network
  … film [--sec 25] [--theme light] [--phone] [--skew ms]    the page scrolled slowly, out/scroll.mp4"""
import argparse, io, json, random, re, subprocess, sys
from pathlib import Path
HERE = Path(__file__).resolve().parent; SRC = HERE.parents[1]; sys.path.insert(0, str(SRC)); import page, make
from make import Eye, ROOT, TOP
from PIL import Image, ImageDraw
D = TOP / "page"; M = ROOT / "docs/media/readme"; P = 12; STORY = ["hero", "queue", "watch", "looks", "vpn", "share", "install"]
READY = "Promise.all([...document.images].map(i => i.decode().catch(() => 0)))"
def measure():
    """gap in seconds, as f/kit.js wants it: (distance - height of the row) / speed; and for every row between two pictures the moment of the round at which the torrent's upper edge meets its upper edge."""
    page.build(); pas, plan = {}, {}
    for size, w, fw, rz in (("wide", 1300, 1440, 52 * 2.8), ("phone", 372, 760, 52 * 2.3)):
        with Eye("edge", w, 1000) as e:
            e.page.goto((D / "readme-dark.html").as_uri()); e.page.evaluate(READY); e.page.wait_for_timeout(300)
            r = e.page.evaluate("""() => [...document.images].map(i => { const b = i.getBoundingClientRect(), s = (i.currentSrc || i.src).split('/').pop(); return [s, b.top + scrollY, b.bottom + scrollY, b.width, b.height]; }).filter(x => x[4] > 0)""")
        kind = lambda s: re.match(r"(hero|queue|watch|looks|vpn|share)(?:-s)?\.svg", s) or re.match(r"(i-top)", s)
        pics = [(kind(x[0])[1].replace("i-top", "install"), *x[1:]) for x in r if kind(x[0])]; u = pics[0][3] / fw
        for a, b in zip(pics, pics[1:]):
            gap = ((b[1] - a[2]) / u - rz) / 1500; plan.setdefault(a[0], {})[size] = round(gap, 3)
            for x in r:
                m = re.match(r"(r-[a-z]+)(?:-s)?-dark", x[0])
                if m and a[2] <= x[1] and x[2] <= b[1]: pas.setdefault(m[1], {})[size] = [round(P - gap + (x[1] - a[2]) / u / 1500, 3)]
            print(size, a[0], "->", b[0], f"{b[1] - a[2]:.0f} px, gap {gap:.3f} s")
    (HERE / "pass.json").write_text(json.dumps(pas, indent=1), "utf-8"); return plan
JS = """async () => { await Promise.all([...document.images].map(i => i.decode().catch(() => 0))); window.FR = [];
 for (const i of [...document.images]) { const s = i.currentSrc || i.src, b = i.getBoundingClientRect(); if (!/media\\/readme\\/[\\w-]+\\.svg/.test(s) || /\\/(logo|btn)-/.test(s) || !b.height) continue; const f = document.createElement('iframe'), al = i.getAttribute('align'); f.style.cssText = `border:0;display:inline-block;vertical-align:${al === 'absmiddle' ? 'middle' : 'top'};width:${b.width}px;height:${b.height}px;background:transparent;color-scheme:light`; const p = i.closest('picture') || i; await new Promise(r => { f.onload = r; f.src = s; p.replaceWith(f); }); const r = f.contentDocument.documentElement; r.setAttribute('width', b.width); r.setAttribute('height', b.height); f.late = SKEW * Math.random(); FR.push(f); } return FR.length; }"""
SEEK = """([y, t]) => { scrollTo({ top: y, behavior: 'instant' }); for (const f of FR) { const b = f.getBoundingClientRect(); if (b.bottom < -50 || b.top > innerHeight + 50) continue; const q = t + 24 - f.late; for (const a of f.contentDocument.getAnimations()) { a.pause(); a.currentTime = q * 1000; } } return new Promise(q => requestAnimationFrame(() => requestAnimationFrame(q))); }"""
FROM = 1.2   # the pictures begin 1.2 s after the tick
class Live:
    def __init__(s, theme="dark", w=960, h=900, skew=0): s.theme, s.w, s.h, s.skew = theme, w, h, skew
    def __enter__(s):
        page.build(); s.site = make.Site().__enter__(); s.site.extra["/p.html"] = re.sub(r"<base [^>]*>", "", (D / f"readme-{s.theme}.html").read_text("utf-8")).encode()
        for f in M.glob("*.svg"): s.site.extra[f"/docs/media/readme/{f.name}"] = f.read_bytes()
        s.eye = Eye("edge", s.w, s.h).__enter__(); s.eye.page.goto(s.site.url + "/p.html"); s.eye.page.evaluate("document.querySelector('main').style.cssText += ';max-width:896px'"); s.eye.page.evaluate(f"window.SKEW = {s.skew / 1000}"); s.eye.page.evaluate(JS); s.full = s.eye.page.evaluate("document.documentElement.scrollHeight"); return s
    def __exit__(s, *a): s.eye.__exit__(); s.site.__exit__()
    def at(s, y, t): s.eye.page.evaluate(SEEK, [y, t]); return s.eye.page.screenshot(type="jpeg", quality=94)   # t: seconds since the pictures began
def way(sec, top, wait=2.6):
    def f(t): a, b = wait, sec - 1.4; k = min(1, max(0, (t - a) / (b - a))); e = .08; v = 1 / (1 - e); return top * (v * k * k / (2 * e) if k < e else 1 - v * (1 - k) ** 2 / (2 * e) if k > 1 - e else v * (k - e / 2))
    return f
def encode(out, frames, fps=60):
    ff = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "image2pipe", "-c:v", "mjpeg", "-r", str(fps), "-i", "-", "-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=in_range=pc:in_color_matrix=bt601:out_color_matrix=bt709:out_range=tv", "-c:v", "libx264", "-crf", "19", "-preset", "slow", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", str(out)], stdin=subprocess.PIPE, creationflags=make.QUIET)
    for f in frames: ff.stdin.write(f)
    ff.stdin.close(); ff.wait(); print(out, f"{Path(out).stat().st_size / 1e6:.1f} MB")
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("what"); p.add_argument("rest", nargs="*"); p.add_argument("--theme", default="dark"); p.add_argument("--width", type=int, default=830); p.add_argument("--at", type=float, default=3); p.add_argument("--open", action="store_true"); p.add_argument("--engine", default="edge"); p.add_argument("--dpr", type=float); p.add_argument("--out"); p.add_argument("--sec", type=float, default=25); p.add_argument("--phone", action="store_true"); p.add_argument("--skew", type=float, default=0); p.add_argument("--part"); a = p.parse_args()
    if a.what == "html": page.build()
    if a.what == "measure":
        plan = measure(); one = lambda z: ", ".join(f"{n}: {plan.get(n, {}).get(z, .3)}" for n in STORY[:-1])
        (HERE.parent / "plan.js").write_text(f"const PLAN = {{ {one('wide')} }};   // seconds from leaving a picture to the tick in the next one; folds/page.py measures them on the finished page\nPLAN.s = {{ {one('phone')} }};   // the same on a phone: build.py --s takes these\n", "utf-8", newline="\n"); print((HERE.parent / "plan.js").read_text("utf-8"))
    if a.what == "film" and not a.part:   # eight browsers take every eighth frame each
        import shutil, tempfile; t = Path(tempfile.mkdtemp(prefix="scroll-")); n = 8; page.build()
        jobs = [subprocess.Popen([sys.executable, __file__, "film", "--part", f"{k}/{n}", "--out", str(t), "--sec", str(a.sec), "--theme", a.theme, *(["--phone"] if a.phone else [])], cwd=SRC, creationflags=make.QUIET) for k in range(n)]
        bad = [j.wait() for j in jobs]; got = sorted(t.glob("*.jpg")); print(len(got), "frames", bad); encode(a.out or TOP / "out/scroll.mp4", (f.read_bytes() for f in got)); shutil.rmtree(t)
    if a.what == "tick" or a.part:
        with Live(a.theme, 372 if a.phone else 960, 780 if a.phone else 900, a.skew) as v:
            if a.what == "tick":
                name, n, t0, t1 = (a.rest + ["hero", "24", "-.45", ".35"][len(a.rest):]); n = int(n); t0, t1 = float(t0), float(t1); y = v.eye.page.evaluate("n => { const f = FR.find(f => new RegExp(`/${n}(-s)?\\\\.svg`).test(f.src)).getBoundingClientRect(); return f.bottom + scrollY - innerHeight * .3; }", name)
                ims = [Image.open(io.BytesIO(v.at(y, t0 + (t1 - t0) * i / (n - 1) - FROM))).convert("RGB") for i in range(n)]; c = 6 if n > 12 else 4; W = 330; H = round(W * ims[0].height / ims[0].width); im = Image.new("RGB", (c * (W + 6), -(-n // c) * (H + 6)), "#777"); d = ImageDraw.Draw(im)
                for i, x in enumerate(ims): X, Y = i % c * (W + 6), i // c * (H + 6); im.paste(x.resize((W, H), Image.LANCZOS), (X, Y)); d.text((X + 6, Y + 4), f"{t0 + (t1 - t0) * i / (n - 1):.2f}", fill="#fff")
                im.save(a.out or TOP / "look/tick.jpg", quality=90); print("tick", name, "at", round(y))
            elif a.part: k, n = map(int, a.part.split("/")); f = way(a.sec, v.full - v.h); [(Path(a.out) / f"{i:05}.jpg").write_bytes(v.at(f(i / 60), i / 60)) for i in range(k, round(a.sec * 60), n)]
