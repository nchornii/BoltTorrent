"""Films of the README and of the releases. A film is a function of time drawn on a canvas (kit.js: time, springs, drawing; app.js: the program's
own parts; motion.js: the pointer, figures that turn); rec.js records every frame, and here it becomes one animated SVG with its fonts inside.

  py -3.12 make.py svg NAME [--theme light] --out FILE       the animated SVG and what it weighs
  py -3.12 make.py sheet FILE.svg [n] [from] [to]            n moments of a finished SVG on one picture
  py -3.12 make.py still FILE.svg t,t,…                      single moments, large
  py -3.12 make.py check NAME                                the SVG beside the canvas it was made of
  py -3.12 make.py mp4 FILE.svg | webp FILE.svg              filmed: 60 frames a second, or as the program's window shows it (720 px, 30 a second)
--bg "#0d1117" puts a page colour behind a picture without a ground of its own; --engine firefox|webkit looks with another browser.
What is only looked at goes to a folder of its own in the temp folder (BOLT_FILMS names another one). Needs Python 3.12 with Pillow, fontTools,
brotli and playwright, Edge, and ffmpeg for films.
"""
import argparse, base64, http.server, io, json, os, queue, re, subprocess, sys, tempfile, threading, time
from pathlib import Path
from PIL import Image, ImageDraw
HERE = Path(__file__).resolve().parent; ROOT = HERE.parents[1]; ASSETS = ROOT / "crates/bolttorrent_desktop/assets"; TOP = Path(os.environ.get("BOLT_FILMS") or Path(tempfile.gettempdir()) / "bolttorrent-films"); QUIET = 0x08000000 | 0x4000; FPS = 60
for _d in ("films", "look", "out", "page"): (TOP / _d).mkdir(parents=True, exist_ok=True)
def icons(): return json.dumps({("fill/" if f.parent.name == "fill" else "") + f.stem: f.read_text("utf-8") for f in (ASSETS / "icons").rglob("*.svg")}).encode()
def brand():
    d = lambda n: " ".join(re.findall(r'\bd="([^"]+)"', (ASSETS / "brand" / n).read_text("utf-8"))); return json.dumps(dict(name=d("name.svg"), sign=d("name-sign.svg"))).encode()
FACES = {"a4": "Inter-Regular", "a5": "Inter-Medium", "a6": "Inter-SemiBold", "a7": "Inter-Bold", "b4": "InterDisplay-Medium", "b5": "InterDisplay-Medium", "b6": "InterDisplay-SemiBold", "b7": "InterDisplay-Bold"}
def face(k, text):
    from fontTools import subset; from fontTools.ttLib import TTFont
    f = TTFont(ASSETS / "fonts" / (FACES[k] + ".ttf")); o = subset.Options(); o.layout_features = ["kern", "calt", "ccmp", "liga"]; o.hinting = False; o.desubroutinize = True; o.name_IDs = []; o.notdef_outline = False; s = subset.Subsetter(o); s.populate(text=text); s.subset(f); b = io.BytesIO(); f.flavor = "woff2"; f.save(b)
    return f"@font-face{{font-family:{k};src:url(data:font/woff2;base64,{base64.b64encode(b.getvalue()).decode()})}}.{k}{{font-family:{k},Inter,'Segoe UI',sans-serif}}"
class Site:
    def __init__(s, film=None): s.film, s.got, s.extra = film, queue.Queue(), {}
    def __enter__(s):
        me = s
        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"
            def log_message(self, *a): pass
            def do_GET(self):
                p = self.path.split("?")[0]; kind = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".svg": "image/svg+xml", ".ttf": "font/ttf"}.get(Path(p).suffix, "application/json")
                if p in me.extra: b = me.extra[p]
                elif p == "/icons.json": b = icons()
                elif p == "/brand.json": b = brand()
                else: f = ASSETS / "fonts" / Path(p).name if p.startswith("/fonts/") else me.film if p == "/film.js" else HERE / Path(p).name; b = f.read_bytes() if f and f.is_file() else None
                self.send_response(200 if b is not None else 404); b = b or b""; self.send_header("Content-Type", kind); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
        s.srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); threading.Thread(target=s.srv.serve_forever, daemon=True).start(); s.url = f"http://127.0.0.1:{s.srv.server_port}"; return s
    def __exit__(s, *a): s.srv.shutdown()
class Eye:
    """A hidden browser."""
    def __init__(s, engine="edge", w=1440, h=960, scale=1): s.engine, s.size, s.scale = engine, (w, h), scale
    def __enter__(s):
        from playwright.sync_api import sync_playwright
        s.pw = sync_playwright().start(); s.br = s.pw.chromium.launch(channel="msedge", headless=True) if s.engine == "edge" else getattr(s.pw, s.engine).launch(headless=True)
        s.page = s.br.new_page(viewport=dict(width=s.size[0], height=s.size[1]), device_scale_factor=s.scale); s.page.set_default_timeout(0); s.page.on("console", lambda m: print("page:", m.text[:900]) if "404" not in m.text and "favicon" not in m.text else None); s.page.on("pageerror", lambda e: print("page error:", str(e)[:1200])); return s
    def __exit__(s, *a): s.br.close(); s.pw.stop()
def film_file(name): return TOP / "films" / f"{name}.film.js"   # put together by readme/build.py, readme/folds/build.py and release.py
def svg_file(name, theme): return TOP / "out" / (f"{name}.svg" if theme == "dark" else f"{name}-{theme}.svg")
def svg(name, theme="dark", lang="en", out=None, title=None):
    t0 = time.time()
    with Site(film_file(name)) as s, Eye() as e:
        e.page.goto(f"{s.url}/page.html?rec&theme={theme}&lang={lang}"); e.page.evaluate("ready()"); r = e.page.evaluate("record()"); title = title or e.page.evaluate("FILM.title || ''")
    d = r["dur"]; fonts = "".join(face(k, "".join(sorted(t))) for k, t in sorted(r["chars"].items()))
    css = fonts + f"*{{animation-duration:{d:g}s;animation-timing-function:linear;animation-iteration-count:infinite}}" + r["sheet"] + f"@media(prefers-reduced-motion:reduce){{*{{animation-play-state:paused!important;animation-delay:-{r['calm']:g}s!important}}.ptr{{display:none}}}}"
    x = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {r["w"]:g} {r["h"]:g}" width="{r["w"]:g}" height="{r["h"]:g}" role="img">' + (f"<title>{title}</title>" if title else "") + f"<style>{css}</style><defs>{r['defs']}</defs>{r['body']}</svg>\n"
    if 'href="trophy:' in x: from trophy import expand; x = expand(x, d, r["calm"])   # the program's trophies with their own motion
    out = Path(out) if out else svg_file(name, theme); out.parent.mkdir(parents=True, exist_ok=True); out.write_text(x, "utf-8", newline="\n"); import gzip
    print(f"{out.name}: {d:g} s, {len(x.encode()) / 1e3:.0f} KB ({len(gzip.compress(x.encode())) / 1e3:.0f} KB on the way, fonts {len(fonts) / 1e3:.0f}), {r['stats']}, took {time.time() - t0:.0f} s", flush=True); return out
SEEK = "t => { const r = document.documentElement; for (const a of document.getAnimations()) { a.pause(); a.currentTime = t * 1000; } if (r.pauseAnimations) { r.pauseAnimations(); r.setCurrentTime(t); } return new Promise(q => requestAnimationFrame(() => requestAnimationFrame(q))); }"
def size(f): m = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', f.read_text("utf-8")[:400]); return float(m[1]), float(m[2])
def dur(f): return float(re.search(r"animation-duration:([\d.]+)s", f.read_text("utf-8"))[1])
class Film:
    def __init__(s, f, width=1440, bg=None, engine="edge"): s.f = Path(f); w, h = size(s.f); s.k = width / w; s.w, s.h = round(width), round(h * width / w); s.bg = bg; s.engine = engine; s.dur = dur(s.f)
    def __enter__(s):
        s.site = Site().__enter__(); x = s.f.read_text("utf-8"); x = re.sub(r'(<svg [^>]*?)width="[\d.]+" height="[\d.]+"', rf'\1width="{s.w}" height="{s.h}"' + (f' style="background:{s.bg}"' if s.bg else ""), x, count=1); s.site.extra["/a.svg"] = x.encode(); s.eye = Eye(s.engine, s.w, s.h).__enter__(); s.eye.page.goto(s.site.url + "/a.svg"); s.eye.page.wait_for_timeout(200); return s
    def __exit__(s, *a): s.eye.__exit__(); s.site.__exit__()
    def at(s, t, kind="png"): s.eye.page.evaluate(SEEK, t); return s.eye.page.screenshot(type=kind, **({"quality": 95} if kind == "jpeg" else {}), clip=dict(x=0, y=0, width=s.w, height=s.h))
    def pic(s, t): return Image.open(io.BytesIO(s.at(t))).convert("RGB")
def sheet(f, n=20, a=0., b=None, out=None, cols=None, width=None, **o):
    with Film(f, width or 720, **o) as v: b = b or v.dur; ts = [a + (b - a) * i / n for i in range(n)]; ims = [v.pic(t) for t in ts]
    cols = cols or (4 if v.w / v.h < 2 else 3 if v.w / v.h < 3.5 else 2); W = round(1900 / cols); H = round(W * v.h / v.w); im = Image.new("RGB", (cols * (W + 4), -(-n // cols) * (H + 4)), "#777"); d = ImageDraw.Draw(im)
    for i, (t, p) in enumerate(zip(ts, ims)): x, y = i % cols * (W + 4), i // cols * (H + 4); im.paste(p.resize((W, H), Image.LANCZOS), (x, y)); d.rectangle((x, y, x + 34, y + 12), fill="#000"); d.text((x + 3, y), f"{t:.2f}", fill="#fff")
    out = out or TOP / "look" / (Path(f).stem + ".jpg"); im.save(out, quality=88); print(out)
def mp4(f, width=1440, out=None, **o):
    t0 = time.time(); out = Path(out or TOP / "out" / (Path(f).stem + ".mp4"))
    with Film(f, width, **o) as v:
        ff = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "image2pipe", "-c:v", "mjpeg", "-r", str(FPS), "-i", "-", "-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=in_range=pc:in_color_matrix=bt601:out_color_matrix=bt709:out_range=tv", "-c:v", "libx264", "-crf", "17", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", str(out)], stdin=subprocess.PIPE, creationflags=QUIET)
        for i in range(round(v.dur * FPS)): ff.stdin.write(v.at(i / FPS, "jpeg"))
        ff.stdin.close(); ff.wait()
    print(f"{out}: {out.stat().st_size / 1e6:.2f} MB, took {time.time() - t0:.0f} s", flush=True)
def webp(f, out=None, width=720, fps=30, q=82):
    """As the window «What's new» shows it: no page behind it, so the round corners get the film's own lemon."""
    t0 = time.time(); out = Path(out or TOP / "out" / (Path(f).stem + ".webp"))
    with Film(f, width, bg="#e4f21a") as v: n = round(v.dur * fps); fr = [Image.open(io.BytesIO(v.at(i / fps, "png"))).convert("RGB") for i in range(n)]
    ms = [round((i + 1) * 1000 / fps) - round(i * 1000 / fps) for i in range(n)]; fr[0].save(out, save_all=True, append_images=fr[1:], duration=ms, loop=0, quality=q, method=3, kmin=29, kmax=30, allow_mixed=True)
    print(f"{out.name}: {v.w} x {v.h}, {n} frames, {out.stat().st_size / 1e6:.2f} MB, took {time.time() - t0:.0f} s", flush=True)
def check(name, theme="dark", lang="en", n=40):
    """The SVG beside the canvas it was made of: how far apart they are, and the three worst moments on one picture."""
    f = svg_file(name, theme); W = 720
    with Film(f, W, bg="#808080") as v, Site(film_file(name)) as s:
        pg = v.eye.br.new_page(); pg.goto(f"{s.url}/page.html?theme={theme}&lang={lang}&grey"); pg.evaluate("ready()"); res = []
        for i in range(n):
            t = round(v.dur * FPS * (i + .37) / n) / FPS; a = v.pic(t); u = pg.evaluate("([t,w,h]) => { const c = document.createElement('canvas'); c.width = w; c.height = h; const g = c.getContext('2d'); g.fillStyle = '#808080'; g.fillRect(0, 0, w, h); const k = w / (FILM.w || W); g.setTransform(k, 0, 0, k, 0, 0); const T = (t + (FILM.from || 0)) % FILM.dur; FILM.draw(g, T, T); return c.toDataURL('image/png'); }", [t, v.w, v.h])
            b = Image.open(io.BytesIO(base64.b64decode(u.split(",")[1]))).convert("RGB"); from PIL import ImageChops, ImageStat; d = ImageChops.difference(a, b); big = d.convert("L").resize((v.w // 6, v.h // 6), Image.BOX); res.append((big.getextrema()[1], sum(ImageStat.Stat(d).mean) / 3, t, a, b, d))
    res.sort(key=lambda r: -r[0]); print(f"{f.name}: worst spots {[(round(r[2], 2), r[0]) for r in res[:5]]}, mean {sum(r[1] for r in res) / n:.2f}")
    im = Image.new("RGB", (v.w * 3 + 8, (v.h + 4) * 3)); [im.paste(x if k < 2 else x.point(lambda q: min(255, q * 3)), (k * (v.w + 4), i * (v.h + 4))) for i, r in enumerate(res[:3]) for k, x in enumerate(r[3:])]; im.save(TOP / "look" / f"{f.stem}-check.jpg", quality=88)
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("what"); p.add_argument("name"); p.add_argument("rest", nargs="*"); p.add_argument("--theme", default="dark"); p.add_argument("--lang", default="en"); p.add_argument("--out"); p.add_argument("--bg"); p.add_argument("--engine", default="edge"); p.add_argument("--width", type=int); a = p.parse_args(); o = dict(bg=a.bg, engine=a.engine)
    f = Path(a.name) if a.name.endswith(".svg") else svg_file(a.name, a.theme)
    if a.what == "svg": svg(a.name, a.theme, a.lang, a.out)
    if a.what == "sheet": sheet(f, int(a.rest[0]) if a.rest else 20, *(float(x) for x in a.rest[1:]), out=a.out, width=a.width, **o)
    if a.what == "check": check(a.name, a.theme, a.lang)
    if a.what == "still":
        with Film(f, a.width or 1440, **o) as v: [v.pic(float(t)).save(TOP / "look" / f"{f.stem}-{t}.png") for t in a.rest[0].split(",")]
    if a.what == "mp4": mp4(f, a.width or 1440, a.out, **o)
    if a.what == "webp": webp(f, a.out, a.width or 720)
