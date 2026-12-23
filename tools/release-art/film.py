"""The films of a release: pages whose every frame is a function of the time (tools/release-art/films, docs/RELEASING.md).

    py -3.12 tools/release-art/film.py 2.7.0 --out docs/media/releases/2.7.0     # every film of that version
    py -3.12 tools/release-art/film.py 2.7.0 --out <dir> --only delete
    py -3.12 tools/release-art/film.py films/delete.html --at 0,1600,2400,4700   # those moments on one sheet, to look at
    py -3.12 tools/release-art/film.py films/delete.html --out <dir> --mp4       # one film, with a 60 fps MP4 beside it
    py -3.12 tools/release-art/film.py wall                                      # the last picture of every film, side by side

A version's films are tools/release-art/<version>/<name>.film.html; each becomes <name>.webp. Edge draws them without a window,
several at once, and the moments inside a frame are averaged as light: that is the motion blur, and why nothing flickers at 30 fps.
Needs Python 3.12 with playwright (it uses the Edge that is installed), Pillow and numpy, and ffmpeg on PATH.
"""
import argparse
import base64
import io
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
FPS, SHUTTER = 30, 0.5          # of a frame, as a film camera has it
SMOOTH = 60                     # of the MP4
QUIET = getattr(subprocess, "CREATE_NO_WINDOW", 0)
TO_LIGHT = ((np.arange(256) / 255.0) ** 2.2).astype(np.float32)
FROM_LIGHT = np.clip((np.arange(4097) / 4096.0) ** (1 / 2.2) * 255 + 0.5, 0, 255).astype(np.uint8)


class Stage:
    def __init__(self, page, scale):
        from playwright.sync_api import sync_playwright
        self.pw = sync_playwright().start()
        self.edge = self.pw.chromium.launch(channel="msedge", headless=True, args=["--allow-file-access-from-files", "--hide-scrollbars", "--force-color-profile=srgb"])
        self.page = self.edge.new_page(viewport={"width": 1200, "height": 800}, device_scale_factor=scale)
        self.errors = []
        self.page.on("pageerror", lambda e: self.errors.append(str(e)))
        self.page.on("console", lambda m: self.errors.append(m.text) if m.type == "error" else None)
        self.page.goto(Path(page).as_uri() + "?render")
        try:
            self.page.wait_for_function("window.READY === true", timeout=20000)
        except Exception:
            self.close()
            sys.exit(f"{page}: the film did not start. {'; '.join(self.errors)}")
        self.cdp = self.page.context.new_cdp_session(self.page)
        self.dur = self.page.evaluate("FILM.dur")

    def at(self, ms):
        self.page.evaluate("(t) => FILM.seek(t)", ms)
        r = self.cdp.send("Page.captureScreenshot", {"format": "png", "optimizeForSpeed": True})
        return np.asarray(Image.open(io.BytesIO(base64.b64decode(r["data"]))).convert("RGB"))

    def frame(self, ms, span):
        """One frame with its blur: as many moments as the movement in it asks for."""
        a, b = self.at(ms), self.at(ms + span)
        d = float(np.abs(a[::4, ::4].astype(np.int16) - b[::4, ::4]).mean())
        if d < 0.02:
            return a
        n = 5 if d < 0.5 else 10 if d < 2 else 18 if d < 6 else 26
        total = TO_LIGHT[a] + TO_LIGHT[b]
        for i in range(1, n - 1):
            total += TO_LIGHT[self.at(ms + span * i / (n - 1))]
        return FROM_LIGHT[(total / n * 4096).astype(np.int32)]

    def close(self):
        self.edge.close()
        self.pw.stop()


def part(job):
    page, scale, fps, frames, folder = job
    s = Stage(page, scale)
    for i in frames:
        Image.fromarray(s.frame(i * 1000 / fps, 1000 / FPS * SHUTTER * 0.98)).save(Path(folder) / f"{i:05d}.png", compress_level=1)
    s.close()
    return s.errors


def ffmpeg(*args):
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *map(str, args)], check=True, creationflags=QUIET)


def film(page, out, name, px, quality, workers, mp4):
    s = Stage(page, 1)
    dur = s.dur
    s.close()
    fps, began = SMOOTH if mp4 else FPS, time.time()
    n = round(dur * fps / 1000)
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        # short runs handed out in turn, so the heavy moments do not all fall to one browser
        runs = [list(range(k, min(n, k + 6))) for k in range(0, n, 6)]
        jobs = [(page, px * 1.2 / 1200 if not mp4 else 1.2, fps, sum(runs[w::workers], []), tmp) for w in range(min(workers, len(runs)))]
        with ProcessPoolExecutor(len(jobs)) as pool:
            errors = sum(pool.map(part, jobs), [])
        for e in dict.fromkeys(errors):
            print("page:", e)
        if mp4:
            ffmpeg("-framerate", fps, "-i", Path(tmp) / "%05d.png", "-c:v", "libx264", "-preset", "slow", "-crf", 17, "-pix_fmt", "yuv420p", "-color_primaries", "bt709",
                   "-color_trc", "bt709", "-colorspace", "bt709", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2:out_color_matrix=bt709", "-movflags", "+faststart", out / f"{name}.mp4")
        small = Path(tmp) / "small"
        small.mkdir()
        for k, i in enumerate(range(0, n, fps // FPS)):
            im = Image.open(Path(tmp) / f"{i:05d}.png")
            im.resize((px, round(im.height * px / im.width)), Image.Resampling.LANCZOS).save(small / f"{k:05d}.png", compress_level=1)
        webp = out / f"{name}.webp"
        ffmpeg("-framerate", FPS, "-i", small / "%05d.png", "-c:v", "libwebp_anim", "-lossless", 0, "-q:v", quality, "-compression_level", 6, "-preset", "picture", "-loop", 0, webp)
    print(f"{webp.name}: {dur / 1000:.1f} s, {webp.stat().st_size / 1e6:.2f} MB, drawn in {time.time() - began:.0f} s", flush=True)
    return webp.stat().st_size


def sheet(page, times, out, cols=4, width=600):
    s = Stage(page, 1)
    times = times or [s.dur * i / 16 for i in range(16)]
    h = width * 2 // 3
    big = Image.new("RGB", (cols * (width + 6), -(-len(times) // cols) * (h + 6)), (255, 0, 255))
    d = ImageDraw.Draw(big)
    for i, t in enumerate(times):
        x, y = i % cols * (width + 6), i // cols * (h + 6)
        big.paste(Image.fromarray(s.at(t)).resize((width, h), Image.Resampling.LANCZOS), (x, y))
        d.rectangle((x, y, x + 46, y + 14), fill=(0, 0, 0))
        d.text((x + 3, y + 2), f"{t:.0f}", fill=(255, 255, 255))
    out.parent.mkdir(parents=True, exist_ok=True)
    big.save(out)
    # the loop: the last moment has to be the first one
    a, b = s.at(0).astype(np.int16), s.at(s.dur - 0.01)
    print(f"the end is {np.abs(a - b).mean():.2f} of 255 away from the beginning{'' if np.abs(a - b).mean() < 0.5 else ': the loop will jump'}")
    for e in dict.fromkeys(s.errors):
        print("page:", e)
    s.close()
    print(out)


def wall(out, cols=3, width=800):
    """The last picture of every film there is, side by side: a new one must not be taken for its neighbour."""
    pages = sorted((HERE / "films").glob("*.html")) + sorted(HERE.glob("*/*.film.html"))
    h = width * 2 // 3
    big = Image.new("RGB", (cols * (width + 12), -(-len(pages) // cols) * (h + 40)), (255, 255, 255))
    d = ImageDraw.Draw(big)
    for i, p in enumerate(pages):
        s = Stage(p, 1)
        x, y = i % cols * (width + 12), i // cols * (h + 40)
        big.paste(Image.fromarray(s.at(s.page.evaluate("FILM.still ?? FILM.dur * 0.75"))).resize((width, h), Image.Resampling.LANCZOS), (x, y + 28))
        d.text((x + 4, y + 8), f"{p.parent.name}/{p.name}", fill=(0, 0, 0))
        s.close()
    big.save(out)
    print(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", help="a version, the page of one film, or wall: every film so far on one picture")
    ap.add_argument("--out", type=Path, help="the folder for <name>.webp")
    ap.add_argument("--only", default="", help="names, with commas between")
    ap.add_argument("--at", nargs="?", const="", help="moments in ms, with commas between (none: sixteen of them): a sheet instead of a film")
    ap.add_argument("--sheet", type=Path, help="where that sheet goes")
    ap.add_argument("--mp4", action="store_true", help="also <name>.mp4, 60 fps")
    ap.add_argument("--px", type=int, default=800)
    ap.add_argument("--quality", type=int, default=40)
    ap.add_argument("--workers", type=int, default=max(2, min(10, (os.cpu_count() or 4) // 2)))
    a = ap.parse_args()
    if a.what == "wall":
        return wall(a.sheet or Path(tempfile.gettempdir()) / "film-wall.png")
    one = next((p.resolve() for p in (Path(a.what), HERE / a.what) if p.is_file()), None)
    pages = [one] if one else sorted((HERE / a.what).glob("*.film.html"))
    only = [s for s in a.only.split(",") if s]
    named = [(p.name.removesuffix(".html").removesuffix(".film"), p) for p in pages]
    named = [(n, p) for n, p in named if not only or n in only]
    if a.at is not None:
        for n, p in named:
            sheet(p, [float(v) for v in a.at.split(",") if v], a.sheet or Path(tempfile.gettempdir()) / f"film-{n}.png")
        return
    if not a.out:
        ap.error("--out says where the films go")
    total = sum(film(p, a.out, n, a.px, a.quality, a.workers, a.mp4) for n, p in named)
    if len(named) > 1:
        print(f"films together: {total / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
