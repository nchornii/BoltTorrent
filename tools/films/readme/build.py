"""The story pictures of the README: plan.js, kit.js and NAME.js become one film (and one more, the drawing for phones), then an SVG in docs/media/readme.
  py -3.12 tools/films/readme/build.py hero queue ... [--s] [--sheet n [from to]] [--check]     --s: only the phone's drawing, --both: both
  py -3.12 tools/films/readme/build.py --social     docs/media/social-preview.png, the card a link to the repository shows"""
import argparse, sys
from pathlib import Path
HERE = Path(__file__).resolve().parent; sys.path.insert(0, str(HERE.parent)); import make
MEDIA = make.ROOT / "docs/media/readme"; ALL = [f.stem for f in sorted(HERE.glob("*.js")) if f.stem not in ("kit", "plan", "social") and "fold" not in f.stem]
def film(n, small):
    kit = (HERE / "plan.js").read_text("utf-8") + ("Object.assign(PLAN, PLAN.s);\n" if small else "") + (HERE / "kit.js").read_text("utf-8").replace("const PH = false;", f"const PH = {'true' if small else 'false'};"); x = (HERE / f"{n}.js").read_text("utf-8").replace('"use strict";\n', "")
    # the hero's window is tablo() of app.js with one thing more: the unit behind a rolling figure walks with it instead of jumping
    if "tablo2(" in x: a = (make.HERE / "app.js").read_text("utf-8"); t = a[a.index("function tablo("):a.index("// a window anywhere")].replace("function tablo(", "function tablo2("); old = "const k = wide(g, now, s, 600, \"InterDisplay\", -.012);"; assert old in t; x += t.replace(old, "const k = behind(g, l, t, s);")
    name = f"{n}{'-s' if small else ''}"; make.film_file("readme-" + name).write_text('"use strict";\n{\n' + kit.replace('"use strict";\n', "") + x + "}\n", "utf-8", newline="\n"); return name
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("names", nargs="*"); p.add_argument("--s", action="store_true"); p.add_argument("--both", action="store_true"); p.add_argument("--sheet", nargs="*"); p.add_argument("--check", action="store_true"); p.add_argument("--still"); p.add_argument("--social", action="store_true"); a = p.parse_args()
    if a.social:
        with make.Film(make.svg("readme-" + film("social", False), out=make.TOP / "out/social.svg"), 1280) as v: v.pic(0).save(make.ROOT / "docs/media/social-preview.png", optimize=True)
        print("docs/media/social-preview.png"); sys.exit()
    for n in a.names or ALL:
        for small in ([False, True] if a.both else [a.s]):
            name = film(n, small); f = make.svg("readme-" + name, out=MEDIA / f"{name}.svg")
            if a.sheet is not None: make.sheet(f, int(a.sheet[0]) if a.sheet else 20, *(float(v) for v in a.sheet[1:]))
            if a.still:
                with make.Film(f, 360 if small else 830) as v: [v.pic(float(t)).save(make.TOP / "look" / f"{f.stem}-{t}.png") for t in a.still.split(",")]
            if a.check: (make.TOP / "out" / f"readme-{name}.svg").write_bytes(f.read_bytes()); make.check("readme-" + name)
