"""Everything of the README, one command:  py -3.12 tools/films/readme/folds/all.py [--stories] [--folds] [--no-measure]
1 README.md  2 the distances on the page -> ../plan.js, pass.json  3 the story pictures (../build.py: hero queue watch looks vpn share, both sizes)
4 the folds, install, questions, status bar (build.py: both sizes, both themes)  5 the head's buttons, README.md and its two pages in the temp folder again."""
import subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[2])); from calm import fix
HERE = Path(__file__).resolve().parent; SRC = HERE.parents[1]; py = sys.executable; a = sys.argv[1:]; only = "--stories" in a or "--folds" in a; t0 = time.time()
def run(*c): r = subprocess.run([py, *map(str, c)], cwd=SRC, capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=0x08000000); return "\n".join(l[:150] for l in (r.stdout + (r.stderr[-900:] if r.returncode else "")).splitlines() if "Slow network" not in l)
print(run(HERE / "readme.py"))
if "--no-measure" not in a: print(run(HERE / "page.py", "measure"))
if "--stories" in a or not only:
    def one(j): r = run(HERE.parent / "build.py", *j); return r if " KB" in r and "Error" not in r else run(HERE.parent / "build.py", *j)
    with ThreadPoolExecutor(6) as ex: [print(r, flush=True) for r in ex.map(one, [(n, *s) for n in ("hero", "queue", "watch", "looks", "vpn", "share") for s in ((), ("--s",))])]
    CALM = dict(hero=7.3, watch=3.2, share=6.22)   # still moments at which no digit is in its turn
    [fix(SRC.parents[1] / f"docs/media/readme/{n}{s}.svg", CALM.get(n)) for n in ("hero", "queue", "watch", "looks", "vpn", "share") for s in ("", "-s")]
if "--folds" in a or not only: print(run(HERE / "build.py", "--jobs", 10))
print(run(SRC.parent / "brand/buttons.py")); print(run(HERE / "readme.py")); print(run(HERE / "page.py", "html")); print(f"took {time.time() - t0:.0f} s")
