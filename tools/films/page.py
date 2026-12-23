"""A README or a release's page as GitHub shows it: its stylesheet, its column, and only the HTML it lets through.

  py -3.12 page.py html [FILE.md] [--name N]                                        the page in both themes, into the temp folder
  py -3.12 page.py shot [FILE.md] [--theme light] [--width 830|372] [--at 3] [--open] [--engine firefox|webkit] [--out FILE]
--at: how many seconds the pictures have played; --open opens every <details>.
"""
import argparse, re, sys, html as H
from pathlib import Path
from markdown_it import MarkdownIt
from make import Eye, ROOT, TOP
CSS = Path(__file__).resolve().parent / "github"
GOOD = {"a": "href name id", "img": "src alt width height align hspace", "picture": "", "source": "media srcset width height", "details": "open name", "summary": "", "table": "align width", "tr": "align valign", "td": "align valign width colspan rowspan", "th": "align valign width colspan rowspan", "div": "align", "p": "align", "br": "", "sub": "", "sup": "", "kbd": "", "b": "", "i": "", "strong": "", "em": "", "code": "", "h1": "align", "h2": "align", "h3": "align", "h4": "align", "hr": "", "ul": "", "ol": "", "li": "", "blockquote": "", "pre": "", "thead": "", "tbody": "", "span": "", "s": "", "samp": "", "center": ""}
def clean(x):
    lost = set()
    def tag(m):
        end, n, at = m[1], m[2].lower(), m[3]
        if n not in GOOD: lost.add(f"<{n}>"); return ""
        if end: return f"</{n}>"
        keep = []
        for k, v in re.findall(r'([\w-]+)(?:\s*=\s*"([^"]*)")?', at):
            if k.lower() in GOOD[n].split(): keep.append(f'{k}="{v}"' if v or k in ("alt",) else k)
            else: lost.add(f"{n} {k}=")
        return f"<{n}{' ' if keep else ''}{' '.join(keep)}>"
    x = re.sub(r"<!--.*?-->", "", x, flags=re.S); x = re.sub(r"<(/?)([a-zA-Z][\w-]*)((?:\s+[\w-]+(?:\s*=\s*\"[^\"]*\")?)*)\s*/?>", tag, x)
    if lost: print("GitHub would drop:", ", ".join(sorted(lost)))
    return x
def slug(s): s = re.sub(r"<[^>]+>", "", H.unescape(s)).strip().lower(); return re.sub(r"[^\w\- ]", "", s).replace(" ", "-")
def wrap(x):
    """An <img> that is in no link and no <picture> becomes a link to itself, also in a <summary>, where it then swallows the click."""
    out, deep = [], 0
    for part in re.split(r"(<[^>]+>)", x):
        if re.match(r"<(a|picture)\b", part): deep += 1
        if re.match(r"</(a|picture)>", part): deep -= 1
        out.append(f'<a target="_blank" href="{re.search(chr(115) + "rc=" + chr(34) + "([^" + chr(34) + "]*)", part)[1]}">{part}</a>' if part.startswith("<img") and deep == 0 else part)
    return "".join(out)
def body(md, release=False):   # the page of a release, unlike a file, breaks the line at each line end
    x = clean(MarkdownIt("commonmark", {"html": True, "breaks": release}).enable(["table", "strikethrough"]).render(md)); x = wrap(x); return re.sub(r"<(h[1-6])([^>]*)>(.*?)</\1>", lambda m: f'<{m[1]}{m[2]} id="{slug(m[3])}">{m[3]}</{m[1]}>', x, flags=re.S)
def themed(x, theme):
    """The reader's theme is known, so what is left of a source is only its condition on the width. (GitHub keeps width and height of a <source>: asked its /markdown.)"""
    def one(m):
        keep = []
        for s in re.findall(r"<source[^>]*>", m[0]):
            med = re.search(r'media="([^"]*)"', s)[1]; c = re.search(r"prefers-color-scheme:\s*(\w+)", med)
            if c and c[1] != theme: continue
            keep.append(s.replace(med, " and ".join(p for p in (q.strip() for q in med.split(" and ")) if "prefers-color-scheme" not in p) or "all"))
        return f"<picture>{''.join(keep)}{re.search(r'<img[^>]*>', m[0])[0]}</picture>"
    return re.sub(r"<picture>.*?</picture>", one, x, flags=re.S)
def page(md, theme, base="", release=False):
    bg = {"dark": "#0d1117", "light": "#ffffff"}[theme]; line = {"dark": "#3d444d", "light": "#d1d9e0"}[theme]
    return f'<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">{base}<style>{(CSS / f"github-markdown-{theme}.css").read_text("utf-8")}\nhtml{{background:{bg};scroll-behavior:smooth}}body{{margin:0;padding:16px;background:{bg}}}main{{max-width:{966 if release else 896}px;margin:0 auto;border:1px solid {line};border-radius:6px;box-sizing:border-box}}article{{padding:32px;box-sizing:border-box}}@media(max-width:700px){{body{{padding:0}}main{{border:0}}article{{padding:16px}}}}</style><main><article class="markdown-body">{themed(body(md, release), theme)}</article></main>'
def pictures(md): return set(re.findall(r'(?:src|srcset)="(?!http)([^"]+)"', md))
def build(md=ROOT / "README.md", name="readme"):
    """TOP/page/NAME-dark.html and -light.html; the pictures stay where the markdown file has them."""
    md = Path(md).resolve(); x = md.read_text("utf-8")
    for t in ("dark", "light"): (TOP / "page" / f"{name}-{t}.html").write_text(page(x, t, f'<base href="{md.parent.as_uri()}/">'), "utf-8", newline="\n")
    miss = [s for s in pictures(x) if not (md.parent / s).is_file()]; print(f"{md.name}: {len(x.splitlines())} lines", *(["missing:", *sorted(miss)] if miss else [])); return TOP / "page"
def shot(md, name, theme="dark", width=830, at=3., opened=False, engine="edge", dpr=None, out=None):
    d = build(md, name)
    with Eye(engine, 1300 if width > 700 else width, 1000, dpr or (1 if width > 700 else 2)) as e:
        e.page.goto((d / f"{name}-{theme}.html").as_uri())
        if opened: e.page.evaluate("document.querySelectorAll('details').forEach(d => { d.removeAttribute('name'); d.open = true; })")
        # a picture that is painted for the first time by the camera has no letters yet: everything has to be in sight for a while
        e.page.evaluate("Promise.all([...document.images].map(i => i.decode().catch(() => 0)))"); e.page.wait_for_timeout(300); e.page.set_viewport_size(dict(width=e.size[0], height=e.page.evaluate("document.documentElement.scrollHeight"))); e.page.wait_for_timeout(int(at * 1000)); out = Path(out or TOP / "look" / f"page-{name}-{theme}-{width}.png"); e.page.screenshot(path=str(out), full_page=True); print(out)
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("what"); p.add_argument("md", nargs="?", default=str(ROOT / "README.md")); p.add_argument("--name"); p.add_argument("--theme", default="dark"); p.add_argument("--width", type=int, default=830); p.add_argument("--at", type=float, default=3); p.add_argument("--open", action="store_true"); p.add_argument("--engine", default="edge"); p.add_argument("--out"); a = p.parse_args(); n = a.name or Path(a.md).stem.lower()
    build(a.md, n) if a.what == "html" else shot(a.md, n, a.theme, a.width, a.at, a.open, a.engine, None, a.out)
