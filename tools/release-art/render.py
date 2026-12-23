"""The pictures of a release from its page of cards (tools/release-media.ps1 calls this).

    py -3.12 tools/release-art/render.py <version> --work <dir> --out <dir> [--only cover,stats]

<version>/cards.html is drawn card by card in Edge, without a window. A card that stands still becomes <id>.png, a card
with a film (data-film) or trophies (data-trophy) <id>.webp, moving: GitHub shows WebP, which has every colour and weighs a
third of a GIF. data-quality, data-fps and data-px (its width) on a card: where it is still too heavy.
<work> holds what the window was photographed into: <name>.png, and films in films/<name>/f<ms>.png.
Needs Pillow, numpy, ffmpeg on PATH; trophies need rlottie-python.
"""
import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import media as rm  # noqa: E402

EDGE = next((p for p in (Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
                         Path(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe")) if p.exists()), None)
WIDE, HALF = 1600, 1000         # px across, for a card 1200 and 600 CSS px wide
FPS = 20


def edge(profile, url, *flags):
    r = subprocess.run([str(EDGE), "--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run",
                        "--disable-extensions", "--allow-file-access-from-files", f"--user-data-dir={profile}",
                        "--virtual-time-budget=4000", *flags, url],
                       capture_output=True, timeout=120, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    return r.stdout.decode("utf-8", "replace")


def shoot(profile, url, size, px):
    """The card as a picture `px` wide. The window is asked for higher than the card: Edge keeps some of it for itself."""
    w, h = size
    k = px / w
    out = Path(profile) / "shot.png"
    out.unlink(missing_ok=True)
    edge(profile, url, f"--force-device-scale-factor={k}", f"--window-size={round(w)},{round(h) + 200}", f"--screenshot={out}")
    if not out.exists():
        sys.exit(f"Edge drew nothing for {url}")
    return Image.open(out).convert("RGB").crop((0, 0, px, round(h * k)))


def film_frames(work, f, acts, fps=FPS):
    """The film's frames at `fps`, cut to the box, with the pointer drawn in."""
    d = work / "films" / f["film"]
    files = sorted(d.glob("f*.png"), key=lambda p: int(p.stem[1:]))
    if not files:
        sys.exit(f"no film in {d}")
    times = [int(p.stem[1:]) for p in files]
    first = Image.open(files[0])
    k = first.width / f["of"]                       # the display's scale: the frames' pixels for one of the window's
    x, y, w, h = (float(v) for v in f["box"].split(","))
    size = round(f["rect"][2]), round(f["rect"][3])
    path = rm.parse_pointer(acts.get("pointer", ""))
    step, out, j, t = 1000 / fps, [], 0, times[0]
    cache = {}
    while t <= times[-1]:
        while j + 1 < len(times) and times[j + 1] <= t:
            j += 1
        if j not in cache:
            cache = {j: Image.open(files[j]).convert("RGB").resize(
                size, Image.Resampling.LANCZOS, box=(x * k, y * k, (x + w) * k, (y + h) * k))}
        out.append((t, cache[j]))
        t += step
    frames = rm.crossfade_cuts([im for _, im in out], max(1, round(160 / step)), cut_level=acts.get("cut", 9.0))
    if path:
        z = size[0] / w
        for i, (t, _) in enumerate(out):
            px, py, since = rm.pointer_at(path, t)
            frames[i] = rm.draw_pointer(frames[i], (px - x) * z, (py - y) * z, since, scale=1.9, ring=acts.get("ring", (228, 242, 26)))
    return [frames[0]] * round(acts.get("hold", 300) / step) + frames


def trophy_frames(keys, n, sizes):
    """n pictures of each trophy's loop (RGBA, as rlottie gives them: the colours multiplied by the alpha)."""
    sys.path.insert(0, str(HERE.parent / "trophies"))
    import art
    from rlottie_python import LottieAnimation
    out = []
    for key, size in zip(keys, sizes):
        tr = art.build(key)
        a = LottieAnimation.from_data(tr.data().decode())
        out.append([a.render_pillow_frame(frame_num=(tr.poster + round(180 * i / n)) % 180, width=size, height=size)
                    .convert("RGBA").copy() for i in range(n)])
    return out


def paste_premultiplied(base, im, at):
    import numpy as np
    x, y = at
    w, h = im.size
    a = np.asarray(im, dtype=np.float32)
    under = np.asarray(base.crop((x, y, x + w, y + h)), dtype=np.float32)
    mixed = a[..., :3] + under * (1 - a[..., 3:] / 255)
    base.paste(Image.fromarray(np.clip(mixed + 0.5, 0, 255).astype(np.uint8), "RGB"), (x, y))


def webp(frames, out, quality, fps=FPS):
    with tempfile.TemporaryDirectory() as tmp:
        for i, im in enumerate(frames):
            im.save(Path(tmp) / f"c{i:05d}.png", compress_level=1)
        subprocess.run([rm.ffmpeg(), "-y", "-loglevel", "error", "-framerate", str(fps), "-i", str(Path(tmp) / "c%05d.png"),
                        "-c:v", "libwebp_anim", "-lossless", "0", "-q:v", str(quality), "-compression_level", "6",
                        "-preset", "picture", "-loop", "0", str(out)], check=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("version")
    ap.add_argument("--work", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--only", default="")
    a = ap.parse_args()
    if not EDGE:
        sys.exit("Microsoft Edge is not installed: the cards are drawn with it")
    page = HERE / a.version / "cards.html"
    html = page.read_text("utf-8")
    cards = re.findall(r'<section class="card[^"]*" id="([\w-]+)"([^>]*)>', html)
    films = json.loads((a.work / "films.json").read_text("utf-8-sig")) if (a.work / "films.json").exists() else {}
    only = [s for s in a.only.split(",") if s]
    a.out.mkdir(parents=True, exist_ok=True)
    total = 0
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        for name, attrs in cards:
            if only and name not in only:
                continue
            url = f"{page.as_uri()}?card={name}&shots={a.work.resolve().as_uri()}"
            dom = edge(profile, url, "--window-size=1200,1400", "--dump-dom")
            found = re.search(r'<script type="application/json" id="places">(.*?)</script>', dom, re.S)
            if not found:
                sys.exit(f"{name}: the page did not finish ({len(dom)} characters)")
            at = json.loads(found.group(1))
            px = int((re.search(r'data-px="(\d+)"', attrs) or [0, WIDE if at["size"][0] > 600 else HALF])[1])
            zoom = px / at["size"][0]
            quality = int((re.search(r'data-quality="(\d+)"', attrs) or [0, 84])[1])
            if not at["films"] and not at["trophies"]:
                out = a.out / f"{name}.png"
                rm.save_png(shoot(profile, url, at["size"], px), out, "data-full" in attrs)
            else:
                out = a.out / f"{name}.webp"
                base = shoot(profile, url, at["size"], px)
                fps = int((re.search(r'data-fps="(\d+)"', attrs) or [0, FPS])[1])
                for part in at["films"] + at["trophies"]:
                    part["rect"] = [v * zoom for v in part["rect"]]
                if at["films"]:
                    # several parts of one film on a card play together, each in its own place
                    parts = []
                    for f in at["films"]:
                        laid = film_frames(a.work, f, films.get(f["film"], {}), fps)
                        spot = round(f["rect"][0]), round(f["rect"][1])
                        parts.append((laid, spot, rm.rounded_mask(laid[0].size, f["radius"] * zoom)))
                    frames = []
                    for i in range(min(len(laid) for laid, _, _ in parts)):
                        b = base.copy()
                        for laid, spot, mask in parts:
                            b.paste(laid[i], spot, mask)
                        frames.append(b)
                else:
                    n = 3 * fps                     # a trophy's loop is three seconds
                    moving = trophy_frames([t["key"] for t in at["trophies"]], n, [round(t["rect"][2]) for t in at["trophies"]])
                    frames = []
                    for i in range(n):
                        b = base.copy()
                        for t, ims in zip(at["trophies"], moving):
                            paste_premultiplied(b, ims[0 if t["still"] else i], (round(t["rect"][0]), round(t["rect"][1])))
                        frames.append(b)
                webp(frames, out, quality, fps)
                frames[min(len(frames) - 1, len(frames) // 2)].save(a.work / f"{name}-still.png")
            total += out.stat().st_size
            print(f"{out.name}: {out.stat().st_size / 1e3:.0f} KB", flush=True)
    print(f"together: {total / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
