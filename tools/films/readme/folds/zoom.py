"""Close steps of a row while the torrent goes by: look/f-zoom.jpg.  zoom.py NAME theme t0 t1 n"""
import sys; from pathlib import Path; sys.path.insert(0, str(Path(__file__).resolve().parents[2])); import make; from PIL import Image
n, th, a, b, k = sys.argv[1], sys.argv[2], float(sys.argv[3]), float(sys.argv[4]), int(sys.argv[5])
with make.Film(make.ROOT / f"docs/media/readme/{n}-{th}.svg", 805 if "-s" not in n else 640, bg="#0d1117" if th == "dark" else "#ffffff") as v: ims = [v.pic(a + (b - a) * i / (k - 1)) for i in range(k)]
c = 2; im = Image.new("RGB", (c * (ims[0].width + 8), -(-k // c) * (ims[0].height + 8)), "#777"); [im.paste(p, (i % c * (p.width + 8), i // c * (p.height + 8))) for i, p in enumerate(ims)]; im.save(make.TOP / "look/f-zoom.jpg", quality=92); print(im.size)
