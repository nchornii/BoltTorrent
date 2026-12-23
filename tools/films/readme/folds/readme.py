"""Writes README.md. The words and the order stand in page.md, the markup of the pictures is made here.
  {{story NAME | alt}}                       a story picture: one drawing for both themes, another one for phones
  {{pic NAME | alt | width | phone}}         a picture of mine: dark and light, wide and phone; widths in percent (default 100)
  {{row NAME | alt}}                         a row of the list, for a <summary>
  {{open NAME | row's alt | film's alt}} … {{shut}}     a whole fold
The page of a release is written with the same words (../../release_page.py): there NAME may be readme/NAME, a picture of the README.
"""
import re, sys; from pathlib import Path
HERE = Path(__file__).resolve().parent; ROOT = HERE.parents[3]; DL = ("dark", "light")
class At: base, folder, name = "docs/media/readme/", ROOT / "docs/media/readme", "line"   # how the page reaches its pictures, where they lie, and the name its folds share
def url(file): return At.base + file if not file.startswith("readme/") else "../media/" + file
def there(file): return ((ROOT / "docs/media" / file) if file.startswith("readme/") else At.folder / file).is_file()
def src(media, file, width=""): return f'<source media="{media}" srcset="{url(file)}"' + (f' width="{width}%"' if width else "") + ">"
def story(name, alt):
    f, s = f"{name}.svg", f"{name}-s.svg"
    return f'<picture>{src("(max-width: 600px)", s)}<img src="{url(f)}" width="100%" alt="{alt}"></picture>'
def pic(name, alt, wide="100", phone=None):
    s = there(f"{name}-s-dark.svg"); l = [src(f"(max-width: 600px) and (prefers-color-scheme: {t})", f"{name}{'-s' if s else ''}-{t}.svg", phone) for t in DL] if s or phone else []
    return f'<picture>{"".join(l)}{src("(prefers-color-scheme: dark)", f"{name}-dark.svg")}<img src="{url(name + chr(45) + "light.svg")}" width="{wide}%" align="top" alt="{alt}"></picture>'
# a triangle takes 14 to 20 px in front of a row. GitHub's column: 830 px from 1280 on, 545 to 812 from 1012 on (list of files at its side), 365 to 608 from 768 on
TIERS = [("(max-width: 600px)", "92", "-s"), ("(min-width: 1280px)", "97", ""), ("(min-width: 1012px)", "96", "")]
def row(name, alt): return "<sup><picture>" + "".join(src(f"{m} and (prefers-color-scheme: {t})", f"{name}{s}-{t}.svg", w) for m, w, s in TIERS for t in DL) + src("(prefers-color-scheme: dark)", f"{name}-dark.svg", "94") + f'<img src="{url(name + chr(45) + "light.svg")}" width="94%" align="absmiddle" alt="{alt}"></picture></sup>'
def fold(name, ralt, falt, *o): return f'<details name="{At.name}"{" open" if "open" in o else ""}><summary>{row("r-" + name.split("/")[-1], ralt)}</summary><div align="left">\n\n{pic(name, falt)}\n'
def one(m): a = [x.strip() for x in m[2].split("|")]; return {"story": story, "pic": pic, "row": row, "open": fold}[m[1]](*a)
def write(source, out):
    x = source.read_text("utf-8"); x = re.sub(r"<!-- of the source.*?-->\n?", "", x, flags=re.S); x = x.replace("{{shut}}", "</div></details>").replace("<div align=\"right\">\n\n", "<div align=\"right\">\n").replace("</details>\n\n</div>", "</details>\n</div>"); x = re.sub(r"\{\{(story|pic|row|open) (.*?)\}\}", one, x); out.write_text(x, "utf-8", newline="\n"); print(f"{out.name}: {len(x.splitlines())} lines, {len(x) // 1000} KB")
if __name__ == "__main__": write(HERE / "page.md", ROOT / "README.md")
