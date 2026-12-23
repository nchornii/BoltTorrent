"""Takes the parts of the Web UI's page out of the program, so that they are the same as in its window: the fonts (cut
to the letters its languages have), the icons, the logo and the colours of every theme.

    py -3.12 -X utf8 tools/webui/make_parts.py

Run it after a change of theme.rs, of an icon the page has or of the logo. It needs fonttools and brotli. It writes
icons.js, themes.css and fonts/ in crates/bolttorrent_services/src/webui/assets: never edit those by hand.
"""
import re, subprocess, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "crates/bolttorrent_services/src/webui/assets"
APP = ROOT / "crates/bolttorrent_desktop"
FONTS = {"Inter-Regular": "inter-400", "Inter-Medium": "inter-500", "Inter-SemiBold": "inter-600", "InterDisplay-SemiBold": "display-600"}
LINE = "plus search settings gauge x check chevron-down chevron-left chevron-right ellipsis list-filter tag trash folder folder-open file-plus copy link eye eye-off log-out refresh-cw file-check radar pencil arrow-down arrow-up clock circle-pause scan-search hourglass circle-check triangle-alert inbox users download arrow-up-down key-round wifi-off list-checks circle-alert layers circle-arrow-down circle-arrow-up server files circle-dashed layout-dashboard play list info folder-sync".split()
FILL = "pause play circle-arrow-down circle-arrow-up triangle-alert layers info users files server scan-search".split()
for src, name in FONTS.items():
    subprocess.run([sys.executable, "-m", "fontTools.subset", str(APP / f"assets/fonts/{src}.ttf"), f"--output-file={OUT}/fonts/{name}.woff2", "--flavor=woff2",
        "--unicodes=U+0020-007E,U+00A0-017F,U+0218-021B,U+0400-045F,U+0490-0491,U+2010-2015,U+2018-201E,U+2022,U+2026,U+2190-2193,U+2212,U+221E,U+00D7,U+202F",
        "--layout-features=kern,liga,calt,tnum,case,ccmp,locl,mark,mkmk"], check=True)
def body(p):
    return re.search(r"<svg[^>]*>(.*)</svg>", p.read_text(encoding="utf-8"), re.S)[1].strip()
rows = [f'  "{n}": {body(APP / f"assets/icons/{n}.svg")!r},' for n in LINE] + [f'  "{n}-fill": {body(APP / f"assets/icons/fill/{n}.svg")!r},' for n in FILL]
rows += [f'  "bolt": {body(APP / "assets/brand/tile-sign.svg")!r},']
name = (ROOT / "docs/media/logo-dark.svg").read_text(encoding="utf-8")
paths = re.findall(r'<path[^>]*fill="([^"]+)"[^>]*d="([^"]+)"', name)
logo = "".join(f'<path class="{"ink" if f.upper() == "#F4F4F5" else "sign"}" d="{d}"/>' for f, d in paths)
view = re.search(r'viewBox="([^"]+)"', name)[1]
(OUT / "icons.js").write_text("// Made by tools/webui/make_parts.py from the program's own files.\nconst ICONS = {\n" + "\n".join(rows) + f"\n}};\nconst LOGO = {{ view: {view!r}, body: {logo!r} }};\n", encoding="utf-8")
rs = (APP / "src/theme.rs").read_text(encoding="utf-8")
css = ["/* Made by tools/webui/make_parts.py from theme.rs: the colours of the program's themes. */"]
for key, const in {"night": "DARK", "graphite": "GRAPHITE", "midnight": "MIDNIGHT", "contrast": "TABLO_CONTRAST", "paper": "LIGHT", "sand": "SAND", "chalk": "CHALK", "classic-dark": "CLASSIC_DARK", "classic-light": "CLASSIC_LIGHT", "fjord": "FJORD", "oled": "OLED", "classic-contrast": "CLASSIC_CONTRAST", "frost": "FROST", "parchment": "PARCHMENT"}.items():
    block = re.search(rf"const {const}: Tokens = Tokens \{{(.*?)\n\}};", rs, re.S)[1]
    v = dict(re.findall(r"(\w+): 0x([0-9a-f]{8})", block))
    light = key in ("paper", "sand", "chalk", "classic-light", "frost", "parchment")
    for n in ("shadow", "shadow_sm"):
        c, y, b = re.search(rf"{n}: \(0x([0-9a-f]{{8}}), ([\d.]+), ([\d.]+)\)", block).groups(); v[n] = f"{c}|0 {float(y):g}px {float(b):g}px "
    css.append(f':root[data-palette="{key}"] {{ color-scheme: {"light" if light else "dark"}; ' + " ".join(f"--{k.replace('_', '-')}: " + (f"{c.split('|')[1]}#{c.split('|')[0]};" if "|" in c else f"#{c if not c.endswith('ff') else c[:6]};") for k, c in v.items()) + " }")
(OUT / "themes.css").write_text("\n".join(css) + "\n", encoding="utf-8")
print(paths and len(paths), "logo parts;", len(rows), "icons;", {p.name: p.stat().st_size for p in (OUT / "fonts").iterdir()})
