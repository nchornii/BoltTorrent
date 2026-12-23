"""The story of a version: tools/release-art/<version>/page.md -> docs/releases/<version>.md, with the markup of its pictures.
  py -3.12 tools/films/release_page.py 2.7.0
  {{film NAME | alt}}      in the table: one drawing for everybody.   The rest ({{open …}} … {{shut}}) as in the README: readme/folds/readme.py"""
import re, sys; from pathlib import Path
HERE = Path(__file__).resolve().parent; sys.path.insert(0, str(HERE / "readme/folds")); import readme as R
v = sys.argv[1]; R.At.base, R.At.folder, R.At.name = f"../media/releases/{v}/", R.ROOT / f"docs/media/releases/{v}", "more"; src = R.ROOT / f"tools/release-art/{v}/page.md"; out = R.ROOT / f"docs/releases/{v}.md"
R.write(src, out); x = out.read_text("utf-8")
x = re.sub(r"\{\{film (\w+) \| (.*?)\}\}", lambda m: f'<img src="{R.At.base}{m[1]}.svg" width="100%" alt="{m[2]}">', x); out.write_text(x, "utf-8", newline="\n")
miss = sorted({p for p in re.findall(r'(?:src|srcset)="\.\./(media/[^"]+)"|\]\(\.\./(media/[^)]+)\)', x) for p in p if p and not (R.ROOT / "docs" / p).is_file()}); print("missing:", miss) if miss else None
