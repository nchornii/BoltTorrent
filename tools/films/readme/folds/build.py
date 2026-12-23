"""The folds of the README: rows of the list and the films inside them, install, questions, status bar.
  py -3.12 tools/films/readme/folds/build.py [name …] [--only dark|light] [--size wide|phone] [--sheet n [from to]] [--jobs 10]
NAME.js -> docs/media/readme/NAME[-s]-dark|light.svg. PASS comes from pass.json (page.py measures it).
"""
import argparse, json, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[2])); from calm import still
HERE = Path(__file__).resolve().parent; SRC = HERE.parents[1]; OUT = SRC.parents[1] / "docs/media/readme"; sys.path.insert(0, str(SRC)); from make import film_file
def main():
    p = argparse.ArgumentParser(); p.add_argument("names", nargs="*"); p.add_argument("--only"); p.add_argument("--size"); p.add_argument("--jobs", type=int, default=10); p.add_argument("--sheet", nargs="*"); a = p.parse_args()
    kit = (HERE / "kit.js").read_text("utf-8").replace('"use strict";\n', "", 1); jobs = []; pas = json.loads((HERE / "pass.json").read_text("utf-8")) if (HERE / "pass.json").is_file() else {}
    for f in sorted(HERE.glob("*.js")):
        if f.stem == "kit" or a.names and f.stem not in a.names: continue
        body = f.read_text("utf-8")
        for s in (["wide"] if "// wide only" in body[:200] else ["wide", "phone"]):
            n = f.stem + ("" if s == "wide" else "-s"); film_file(f"fold-{n}").write_text(f'"use strict";\n{{\nconst PHONE = {"true" if s == "phone" else "false"}, PASS = {json.dumps(pas.get(f.stem, {}).get(s, []))};\n{kit}\n{body}\n}}\n', "utf-8", newline="\n")
            if a.size and a.size != s: continue
            for th in ("dark", "light"):
                if not a.only or a.only == th: jobs.append((n, th))
    def run(j, again=False):
        n, th = j; f = OUT / f"{n}-{th}.svg"; r = subprocess.run([sys.executable, str(SRC / "make.py"), "svg", f"fold-{n}", "--theme", th, "--out", str(f)], capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=SRC, creationflags=0x08000000)
        if r.returncode and not again: return run(j, True)   # a browser that did not come up under load
        if f.is_file():   # a picture fills its box to the edge, also when the box is a fraction of a pixel wider
            x = still(f.read_text("utf-8")); f.write_text(x.replace(' role="img">', ' preserveAspectRatio="none" role="img">', 1) if "preserveAspectRatio" not in x[:300] else x, "utf-8", newline="\n")
        o = "\n".join(l for l in (r.stdout + r.stderr[-1500:]).splitlines() if "Slow network" not in l)
        if r.returncode: return f"{n} {th} FAILED: " + (re.search(r"page error:.*", r.stdout) or re.search(r".*Error.*", r.stderr) or [r.stderr[-200:]])[0][:300]
        if a.sheet is not None: subprocess.run([sys.executable, str(SRC / "make.py"), "sheet", str(f), *a.sheet, "--bg", "#0d1117" if th == "dark" else "#ffffff"], cwd=SRC, creationflags=0x08000000, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return o.strip()
    with ThreadPoolExecutor(a.jobs) as ex:
        for r in ex.map(run, jobs): print(r, flush=True)
main()
