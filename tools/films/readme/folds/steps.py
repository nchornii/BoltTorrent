"""Every frame of a move, at 60 a second, on one sheet: steps.py NAME[-s] theme from to [cols] [stride] -> look/steps-NAME.jpg"""
import sys; from pathlib import Path; sys.path.insert(0, str(Path(__file__).resolve().parents[2])); import make; from PIL import Image, ImageDraw
n, th, a, b = sys.argv[1], sys.argv[2], float(sys.argv[3]), float(sys.argv[4]); c = int(sys.argv[5]) if len(sys.argv) > 5 else 4; st = int(sys.argv[6]) if len(sys.argv) > 6 else 1
f = make.ROOT / f"docs/media/readme/{n}-{th}.svg"; f = next((x for x in (f, make.ROOT / f"docs/media/readme/{n}.svg", *(v / f"{n}{e}.svg" for v in sorted((make.ROOT / "docs/media/releases").iterdir(), reverse=True) if v.is_dir() for e in (f"-{th}", ""))) if x.is_file()), f)
with make.Film(f, 1900 // c - 4, bg="#0d1117" if th == "dark" else "#ffffff") as v: ims = [(i / 60, v.pic(i / 60)) for i in range(round(a * 60), round(b * 60) + 1, st)]
W, H = ims[0][1].size; im = Image.new("RGB", (c * (W + 4), -(-len(ims) // c) * (H + 4)), "#777"); d = ImageDraw.Draw(im)
for i, (t, p) in enumerate(ims): x, y = i % c * (W + 4), i // c * (H + 4); im.paste(p, (x, y)); d.rectangle((x, y, x + 34, y + 11), fill="#000"); d.text((x + 3, y), f"{t:.2f}", fill="#fff")
im.save(make.TOP / f"look/steps-{n}.jpg", quality=88); print(im.size)
