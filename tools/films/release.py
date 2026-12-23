"""The films of a release: tools/release-art/<version>/NAME.js -> docs/media/releases/<version>/NAME*.svg

  py -3.12 tools/films/release.py 2.7.0 [NAME …] [--sheet n [from to]] [--webp] [--cover]

The first line of a film says how it is made:
  // story            on lemon, one drawing for both themes of GitHub: 1440 x 960 for the table of the page (with readme/kit.js)
  // story phone      the same with a second drawing for phones, NAME-s.svg
  // fold             opens under a row of the list: on the page's own ground, dark and light, wide and phone (with readme/folds/kit.js)
--webp: also NAME.webp for the window «What's new» of the program, 720 px wide, for the films in the table of docs/releases/<version>.md
--cover: cover.png from cover.js at its calm moment (the program and the changelog show it)
"""
import argparse, io, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
HERE = Path(__file__).resolve().parent; sys.path.insert(0, str(HERE)); import make; from calm import fix
def jobs(version, names):
    art = make.ROOT / "tools/release-art" / version; out = make.ROOT / "docs/media/releases" / version; story = (HERE / "readme/kit.js").read_text("utf-8").replace('"use strict";\n', ""); plan = (HERE / "readme/plan.js").read_text("utf-8"); fold = (HERE / "readme/folds/kit.js").read_text("utf-8").replace('"use strict";\n', "", 1); own = art / "kit.js"; own = own.read_text("utf-8") + "\n" if own.is_file() else ""; l = []
    for f in sorted(art.glob("*.js")):
        head = f.read_text("utf-8").split("\n", 1)[0]
        if f.stem == "kit" or f.name.count(".") > 1 or names and f.stem not in names or not re.match(r"// (story|fold)", head): continue
        body = f.read_text("utf-8").replace('"use strict";\n', "")
        for small in ([False, True] if "phone" in head or "fold" in head else [False]):
            n = f"{version}-{f.stem}{'-s' if small else ''}"; pre = plan + story.replace("const PH = false;", f"const PH = {str(small).lower()};") if "story" in head else f"const PHONE = {str(small).lower()}, PASS = [];\n{fold}"
            make.film_file(n).write_text(f'"use strict";\n{{\n{pre}\n{own}{body}\n}}\n', "utf-8", newline="\n")
            for th in ("dark", "light") if "fold" in head else ("dark",): l.append((n, th, out / (f.stem + ("-s" if small else "") + (f"-{th}" if "fold" in head else "") + ".svg")))
    return l
def one(j, again=False):
    n, th, f = j; r = subprocess.run([sys.executable, str(HERE / "make.py"), "svg", n, "--theme", th, "--out", str(f)], capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=0x08000000)
    if r.returncode and not again: return one(j, True)   # a browser that did not come up under load
    if r.returncode: return f"{f.name} FAILED: " + (re.search(r"page error:.*", r.stdout) or re.search(r".*Error.*", r.stderr) or [r.stderr[-300:]])[0][:400]
    fix(f); return "\n".join(x[:170] for x in r.stdout.splitlines() if "Slow network" not in x)
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("version"); p.add_argument("names", nargs="*"); p.add_argument("--sheet", nargs="*"); p.add_argument("--webp", action="store_true"); p.add_argument("--cover", action="store_true"); p.add_argument("--jobs", type=int, default=8); p.add_argument("--no-svg", action="store_true", help="only what --webp and --cover make, of the pictures that are there"); a = p.parse_args(); l = [] if a.no_svg else jobs(a.version, a.names)
    if a.names and not a.no_svg and not l: sys.exit(f"no film is called {' or '.join(a.names)}")
    with ThreadPoolExecutor(a.jobs) as ex: [print(r, flush=True) for r in ex.map(one, l)]
    if a.sheet is not None: [make.sheet(f, int(a.sheet[0]) if a.sheet else 20, *(float(v) for v in a.sheet[1:]), bg={"dark": "#0d1117", "light": "#ffffff"}[th]) for n, th, f in l]
    out = make.ROOT / "docs/media/releases" / a.version
    if a.webp:
        md = (make.ROOT / f"docs/releases/{a.version}.md").read_text("utf-8"); main = re.findall(r'<td[^>]*>\s*<img src="[^"]*/([\w-]+)\.svg"', md)
        with ThreadPoolExecutor(3) as ex: list(ex.map(lambda n: make.webp(out / f"{n}.svg", out / f"{n}.webp"), [n for n in main if not a.names or n in a.names]))
    if a.cover:
        f = out / "cover.svg"; t = float(re.search(r"animation-delay:-([\d.]+)s", f.read_text("utf-8"))[1])
        with make.Film(f, 1600, bg="#e4f21a") as v: v.pic(t).save(out / "cover.png", optimize=True); print("cover.png", v.w, v.h)
