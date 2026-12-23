"""What is about to be published, on one page for the owner: the README and the page of a release, each as GitHub shows it, in both themes, on a computer and on a phone.
  py -3.12 tools/films/review.py 2.7.0 [--out FILE.html]
Everything is inside the one file. The release's page comes from tools/release-notes.ps1 as the Release workflow calls it, with the changes and the table of downloads; what stands under
"## Next" in CHANGELOG.md is taken for this version's while it is not released."""
import argparse, base64, datetime, gzip, io, json, re, shutil, subprocess, sys, tempfile
from pathlib import Path
HERE = Path(__file__).resolve().parent; sys.path.insert(0, str(HERE)); import page
from make import ASSETS, QUIET, ROOT, TOP
RAW = "https://github.com/Piwqust/BoltTorrent/raw/v{0}/docs/media/"
def notes(v):
    """The text of the release's page, made in a small copy of the repository: only there the changelog already has the version."""
    with tempfile.TemporaryDirectory(prefix="release-notes-") as t:
        t = Path(t); (t / "tools").mkdir(); shutil.copy(ROOT / "tools/release-notes.ps1", t / "tools"); shutil.copytree(ROOT / "docs/releases", t / "docs/releases"); [shutil.copytree(ROOT / "docs/media" / d, t / "docs/media" / d) for d in (f"releases/{v}", "readme")]
        log = (ROOT / "CHANGELOG.md").read_text("utf-8"); log = log if re.search(rf"(?m)^## {re.escape(v)} ", log) else re.sub(r"(?m)^## Next *$", f"## {v} — {datetime.date.today()}", log, count=1); (t / "CHANGELOG.md").write_text(log, "utf-8")
        r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(t / "tools/release-notes.ps1"), "-Version", v, "-Out", str(t / "notes.md")], capture_output=True, text=True, errors="replace", creationflags=QUIET)
        if r.returncode: raise SystemExit(r.stdout + r.stderr)
        return (t / "notes.md").read_text("utf-8")
def pack(md, prefix, folder, **o):
    """The page in both themes and its pictures, squeezed; and what a visitor's browser fetches at once and with every line open."""
    md = md.replace(prefix, "media/"); h = {t: page.page(md, t, **o) for t in ("dark", "light")}; used = sorted({u for x in h.values() for u in re.findall(r'media/[\w./-]+\.(?:svg|png|webp)', x)}); miss = [u for u in used if not (folder / u).is_file()]
    if miss: raise SystemExit(f"missing: {miss}")
    size = {u: len(gzip.compress((folder / u).read_bytes())) for u in used}; seen = lambda x: sum(size[u] for u in {next(iter(re.findall(r'(?:srcset|src)="(media/[^"]+)"', re.sub(r'<source media="[^"]*max-width[^"]*"[^>]*>', "", p))), None) for p in re.findall(r"<picture>.*?</picture>|<img [^>]*>", x, re.S)} if u)
    x = h["dark"]; closed = re.sub(r"(<details(?![^>]*\bopen)[^>]*>.*?</summary>).*?</details>", r"\1", x, flags=re.S); kb = round(seen(closed) / 1000), round(seen(x) / 1000)
    pics = {u: [{"svg": "image/svg+xml", "png": "image/png", "webp": "image/webp"}[u.rsplit(".", 1)[1]], base64.b64encode((folder / u).read_bytes()).decode() if not u.endswith(".svg") else (folder / u).read_text("utf-8")] for u in used}
    z = gzip.compress(json.dumps({"html": h, "pics": pics}, ensure_ascii=False).encode(), 9); print(f"{len(md.splitlines())} lines, {len(used)} pictures, {kb[0]} KB at once, {kb[1]} KB with every line open, {len(z) / 1e6:.2f} MB packed"); return base64.b64encode(z).decode(), kb
def font(n):
    from fontTools import subset; from fontTools.ttLib import TTFont
    t = TTFont(ASSETS / "fonts" / n); s = subset.Subsetter(); s.populate(unicodes=[*range(32, 127), *range(0x410, 0x450), 0x401, 0x451, 0xab, 0xbb, 0xb7, 0x2014]); s.subset(t); b = io.BytesIO(); t.flavor = "woff2"; t.save(b); return base64.b64encode(b.getvalue()).decode()
PAGE = '''<!doctype html><html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>BoltTorrent @V: проверка перед выпуском</title>
<style>
@font-face{font-family:I;font-weight:500;src:url(data:font/woff2;base64,@F5)}@font-face{font-family:I;font-weight:600;src:url(data:font/woff2;base64,@F6)}
*{box-sizing:border-box}html,body{height:100%;margin:0}body{display:flex;flex-direction:column;background:#1b1c1f;color:#f0f0f2;font:500 14px/1.45 I,"Segoe UI",sans-serif}
header{display:flex;flex-wrap:wrap;gap:8px 20px;align-items:center;padding:10px 16px 8px}nav,.sw{display:flex;gap:4px;flex-wrap:wrap}
button{font:inherit;color:#9fa0a7;background:none;border:0;border-radius:10px;padding:8px 14px;cursor:pointer}button:hover{color:#f0f0f2}button:active{transform:scale(.97)}button:focus-visible{outline:2px solid #e4f21a;outline-offset:1px}
nav button{font-weight:600}nav [aria-pressed=true]{background:#e4f21a;color:#151600}.sw{background:#2c2d33;border-radius:12px;padding:3px}.sw button{padding:5px 11px;border-radius:9px}.sw [aria-pressed=true]{background:#45464c;color:#fff}.right{margin-left:auto;display:flex;gap:8px;flex-wrap:wrap}
p{margin:0;padding:0 30px 12px;color:#c9cad0}p i{font-style:normal;color:#85868d;margin-left:10px}
main{flex:1;min-height:0;display:flex;justify-content:center;background:#0d1117}main.light{background:#fff}iframe{border:0;width:100%;height:100%}main.phone{background:#101113;padding:16px}main.phone iframe{width:390px;border-radius:26px;outline:1px solid #45464c}
</style><header><nav><button data-v="readme">README</button><button data-v="release">Выпуск @V</button></nav><div class="right"><button id="all">Раскрыть всё</button><div class="sw" data-k="theme"><button data-x="dark">Тёмная</button><button data-x="light">Светлая</button></div><div class="sw" data-k="size"><button data-x="wide">Компьютер</button><button data-x="phone">Телефон</button></div></div></header><p id="say"></p><main><iframe title="Страница"></iframe></main>
<script>const T=@T,P=@P,S={v:"readme",theme:"dark",size:"wide"},K={},f=document.querySelector("iframe"),m=document.querySelector("main"),$=q=>document.querySelectorAll(q);
const bytes=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0));
async function open_(v){if(!K[v]){const o=JSON.parse(await new Response(new Blob([bytes(P[v])]).stream().pipeThrough(new DecompressionStream("gzip"))).text());for(const k in o.pics){const[t,b]=o.pics[k];o.pics[k]=URL.createObjectURL(new Blob([t==="image/svg+xml"?b:bytes(b)],{type:t}))}K[v]=o}return K[v]}
async function show(){const v=S.v;$("nav button").forEach(b=>b.setAttribute("aria-pressed",b.dataset.v===v));$(".sw").forEach(w=>w.querySelectorAll("button").forEach(b=>b.setAttribute("aria-pressed",b.dataset.x===S[w.dataset.k])));document.getElementById("say").innerHTML=T[v][0]+"<i>"+T[v][1]+" КБ сразу, "+T[v][2]+" КБ, если раскрыть всё</i>";m.className=S.theme+" "+S.size;const o=await open_(v);if(S.v===v)f.srcdoc=o.html[S.theme].replace(/media\\/[\\w.\\/-]+/g,k=>o.pics[k]||k)}
f.addEventListener("load",()=>{const d=f.contentDocument;if(!d)return;d.addEventListener("click",e=>{const a=e.target.closest("a");if(!a)return;const h=a.getAttribute("href")||"";e.preventDefault();if(h[0]==="#"){const t=d.getElementById(decodeURIComponent(h.slice(1)));if(t)t.scrollIntoView({behavior:"smooth"})}else if(h.startsWith("http"))window.open(h,"_blank","noopener")})});
document.querySelector("header").addEventListener("click",e=>{const b=e.target.closest("button");if(!b)return;if(b.id==="all"){f.contentDocument.querySelectorAll("details").forEach(d=>{d.removeAttribute("name");d.open=true});return}if(b.dataset.v)S.v=b.dataset.v;else S[b.parentElement.dataset.k]=b.dataset.x;show()});addEventListener("keydown",e=>{const v=["readme","release"][+e.key-1];if(v){S.v=v;show()}});show();</script></html>'''
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("version"); p.add_argument("--out"); a = p.parse_args(); v = a.version; docs = ROOT / "docs"
    print("README:", end=" "); r = pack((ROOT / "README.md").read_text("utf-8"), "docs/media/", docs); print("release:", end=" "); n = pack(notes(v), RAW.format(v), docs, release=True)
    say = {"readme": ["Главная страница на GitHub. Строки под картинками раскрываются.", *r[1]], "release": ["Страница выпуска. Шесть фильмов в таблице, остальное в строках; в конце все изменения и установка.", *n[1]]}
    h = PAGE.replace("@V", v.removesuffix(".0")).replace("@F5", font("Inter-Medium.ttf")).replace("@F6", font("Inter-SemiBold.ttf")).replace("@T", json.dumps(say, ensure_ascii=False)).replace("@P", json.dumps({"readme": r[0], "release": n[0]})); out = Path(a.out) if a.out else TOP / f"review-{v}.html"; out.write_text(h, "utf-8", newline="\n"); print(f"{out}: {len(h.encode()) / 1e6:.1f} MB")
