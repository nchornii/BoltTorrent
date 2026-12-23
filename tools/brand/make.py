"""Writes every file of the BoltTorrent logo from `bolt.py` (the sign) and `letters.json` (the letters).

    py tools/brand/make.py

* `crates/bolttorrent_desktop/icons/icon.ico`: the program's and the installer's icon, 16 to 256 px, the small ones fitted to pixels
* `crates/bolttorrent_desktop/icons/torrent.ico` and `tools/mac/TorrentFile.icns`: the icon of `.torrent` files. The large sizes are
  `torrent-file.png`, a render (`torrent_file.py`, in Blender: only to change it), the small ones are drawn (`torrent_small.py`)
* `crates/bolttorrent_desktop/icons/tray-*.png`: the tray, 16 to 32 px
* `crates/bolttorrent_desktop/icons/menubar.png`: the menu bar of a Mac, the sign alone (macOS gives it the colour)
* `tools/mac/AppIcon.icon/`: the Mac's app icon in layers, for `actool` (a lemon bolt in Dark Mode)
* `tools/linux/pack/icons/`: both for the packages of Linux, in the sizes desktops look for
* `crates/bolttorrent_services/icons/icon.png`: the pictures of notifications
* `crates/bolttorrent_services/src/webui/assets/icon.svg`: the Web UI
* `crates/bolttorrent_desktop/assets/brand/`: the sign and the name for the title bar (one colour each, the window tints them)
* `crates/bolttorrent_setup/assets/brand/`: the bolt of the icon for the installer
* `docs/media/logo-dark.svg`, `logo-light.svg`: the README

Needs Pillow. `letters.json` holds the outlines of «Bolt» and «orrent» cut from the typeface Onest (SIL OFL 1.1) with
our own spacing; the T between them is the sign.
"""
import io
import json
import re
import struct
from pathlib import Path

import bolt
import torrent_small
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
LINUX_SIZES = [16, 24, 32, 48, 64, 128, 256]  # hicolor's; larger ones come from the SVG
FILE_SIZES = [16, 20, 24, 28, 32, 40, 48, 60, 64, 72, 96, 128, 256]  # Explorer's, at every scale of the screen
SS = 8  # each pixel is drawn as SS x SS


def mask(size, shapes):
    im = Image.new("L", (size * SS, size * SS))
    d = ImageDraw.Draw(im)
    for s in shapes:
        d.polygon([(x * SS, y * SS) for x, y in bolt.flat(s, 24)], fill=255)
    return im.resize((size, size), Image.Resampling.BOX)


def icon(size):
    base, shapes = bolt.tile(size)
    im = Image.new("RGB", (size, size), bolt.LEMON)
    im.paste(Image.new("RGB", (size, size), bolt.INK), mask=mask(size, shapes))
    im.putalpha(mask(size, [base]))
    return im


def menubar(size=36):
    """The sign for a Mac's menu bar: black on nothing, 18 points at two pixels each."""
    k = size * .94 / 100
    at = [[((x - 50) * k + size / 2, (y - 50) * k + size / 2, r * k) for x, y, r in s] for s in bolt.sign_small()]
    im = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    im.putalpha(mask(size, at))
    return im


def mac_icon():
    """Icon Composer's format: a lemon ground that macOS cuts to its own shape, and the sign as one layer over it."""
    r, g, b = (int(bolt.LEMON[i:i + 2], 16) / 255 for i in (1, 3, 5))
    ground = f"srgb:{r:.5f},{g:.5f},{b:.5f},1.00000"
    layer = {"image-name": "sign.svg", "name": "sign", "glass": False}
    layer["fill-specializations"] = [{"appearance": "dark", "value": {"solid": ground}}]
    icon = {
        "fill": {"solid": ground},
        "groups": [{"layers": [layer], "shadow": {"kind": "none", "opacity": 0}, "translucency": {"enabled": False, "value": 0}}],
        "supported-platforms": {"squares": ["macOS"]},
    }
    k = 1024 * .62 / 100
    at = [[((x - 50) * k + 512, (y - 50) * k + 512, rr * k) for x, y, rr in s] for s in bolt.sign()]
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
           f'<path fill="{bolt.INK}" d="{bolt.path(at)}"/></svg>\n')
    return json.dumps(icon, indent=2) + "\n", svg


def png(im):
    out = io.BytesIO()
    im.save(out, "PNG", optimize=True)
    return out.getvalue()


def torrent(size):
    """The icon of a .torrent file."""
    if size in torrent_small.SHAPES:
        return torrent_small.draw(size)
    im = Image.open(HERE / "torrent-file.png")
    if size == im.width:
        return im
    im = im.convert("RGBa").resize((size, size), Image.Resampling.LANCZOS).convert("RGBA")
    if size > 128:
        return im
    sharp = im.convert("RGB").filter(ImageFilter.UnsharpMask(.6, 60, 0))
    sharp.putalpha(im.getchannel("A"))
    return sharp


def icns():
    """The same for the Mac."""
    out = io.BytesIO()
    sizes = [torrent(s) for s in (32, 64, 128, 256)]
    torrent(512).save(out, "ICNS", append_images=sizes)
    return out.getvalue()


def ico(path, sizes, picture):
    """PNG entries, as Windows takes them since Vista; `picture` makes each size."""
    data = [(s, png(picture(s))) for s in sizes]
    at = 6 + 16 * len(data)
    head, body = struct.pack("<HHH", 0, 1, len(data)), b""
    for s, b in data:
        head += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), at + len(body))
        body += b
    path.write_bytes(head + body)


def icon_svg():
    base, shapes = bolt.tile(512)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><path fill="{bolt.LEMON}" d="{bolt.path([base])}"/>'
            f'<path fill="{bolt.INK}" d="{bolt.path(shapes)}"/></svg>\n')


def letters_at(which):
    return json.loads((HERE / "letters.json").read_text(encoding="utf-8"))[which]


def in_word(shapes, w):
    """The sign moved to its place between the letters."""
    left, top, k = bolt.in_word(shapes)
    return [[((x - left) * k + w["sign"], (y - top) * k, r * k) for x, y, r in s] for s in shapes]


def word(small=False):
    """The name, capitals 100 high: (letters' path, sign's path, width)."""
    w = letters_at("small" if small else "large")
    return w["letters"], bolt.path(in_word(bolt.sign_small() if small else bolt.sign(), w)), w["width"]


def word_svg(color, sign, small=False, part="both", pad=3):
    letters, mark, width = word(small)
    body = (f'<path fill="{color}" d="{letters}"/>' if part != "sign" else "") + (f'<path fill="{sign}" d="{mark}"/>' if part != "letters" else "")
    w, h = bolt.num(width + 2 * pad), 100 + 2 * pad
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{-pad} {-pad} {w} {h}" width="{w}" height="{h}">{body}</svg>\n'


def contours(d, steps=16):
    """The closed outlines of an SVG path made of M, L, H, V, Q and Z with absolute coordinates."""
    out, pts, x, y = [], [], 0.0, 0.0
    for cmd, args in re.findall(r"([MLHVQZ])([^MLHVQZ]*)", d):
        n = [float(v) for v in re.findall(r"-?\d*\.?\d+", args)]
        if cmd == "Z":
            out.append(pts)
            pts = []
        elif cmd in "ML":
            for x, y in zip(n[::2], n[1::2]):
                pts.append((x, y))
        elif cmd == "H":
            for x in n:
                pts.append((x, y))
        elif cmd == "V":
            for y in n:
                pts.append((x, y))
        else:
            for cx, cy, ex, ey in zip(n[::4], n[1::4], n[2::4], n[3::4]):
                for i in range(1, steps + 1):
                    t = i / steps
                    u = 1 - t
                    pts.append((u * u * x + 2 * u * t * cx + t * t * ex, u * u * y + 2 * u * t * cy + t * t * ey))
                x, y = ex, ey
    return out


def word_image(cap, color, sign, pad=3):
    """The name as a picture on nothing, capitals `cap` px high."""
    width = round((word()[2] + 2 * pad) * cap / 100)
    height = round((100 + 2 * pad) * cap / 100)
    letters, _, _ = word()
    k = cap / 100 * SS

    def at(points):
        return [((x + pad) * k, (y + pad) * k) for x, y in points]

    def area(points):
        return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1]))

    rings = contours(letters)
    solid = max(rings, key=lambda r: abs(area(r)))  # the outside of a letter turns this way, a hole the other
    glyphs = Image.new("L", (width * SS, height * SS))
    d = ImageDraw.Draw(glyphs)
    for hole in (False, True):
        for r in rings:
            if (area(r) * area(solid) < 0) == hole:
                d.polygon(at(r), fill=0 if hole else 255)
    bolts = Image.new("L", glyphs.size)
    d = ImageDraw.Draw(bolts)
    for shape in in_word(bolt.sign(), letters_at("large")):
        d.polygon(at(bolt.flat(shape, 24)), fill=255)
    im = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    for m, c in ((glyphs, color), (bolts, sign)):
        m = m.resize((width, height), Image.Resampling.BOX)
        im.alpha_composite(Image.merge("RGBA", [*Image.new("RGB", im.size, c).split(), m]))
    return im


def put(path, text):
    path = ROOT / path
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(text, bytes):
        path.write_bytes(text)
    else:
        path.write_text(text, encoding="utf-8", newline="\n")
    print(f"{path.relative_to(ROOT).as_posix()}  {path.stat().st_size / 1024:.1f} KB")


def main():
    for name, sizes, picture in (("icon", ICO_SIZES, icon), ("torrent", FILE_SIZES, torrent)):
        ico(ROOT / f"crates/bolttorrent_desktop/icons/{name}.ico", sizes, picture)
        print(f"crates/bolttorrent_desktop/icons/{name}.ico", sizes)
    put("tools/mac/TorrentFile.icns", icns())
    linux = "tools/linux/pack/icons"
    for s in LINUX_SIZES:
        put(f"{linux}/{s}/bolttorrent.png", png(icon(s)))
        put(f"{linux}/{s}/bolttorrent-file.png", png(torrent(s)))
    put(f"{linux}/bolttorrent.svg", icon_svg())
    put("crates/bolttorrent_services/icons/icon.png", png(icon(256)))
    for s in (16, 20, 24, 32):
        put(f"crates/bolttorrent_desktop/icons/tray-{s}.png", png(icon(s)))
    put("crates/bolttorrent_desktop/icons/menubar.png", png(menubar()))
    layers, sign = mac_icon()
    put("tools/mac/AppIcon.icon/icon.json", layers)
    put("tools/mac/AppIcon.icon/Assets/sign.svg", sign)
    put("crates/bolttorrent_services/src/webui/assets/icon.svg", icon_svg())
    sign = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><path d="{bolt.path(bolt.sign_small())}"/></svg>\n'
    tile = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><path d="{bolt.path(bolt.tile(100, .72)[1])}"/></svg>\n'
    window = "crates/bolttorrent_desktop/assets/brand"
    put(f"{window}/sign.svg", sign)
    put(f"{window}/tile-sign.svg", tile)
    put("crates/bolttorrent_setup/assets/brand/tile-sign.svg", tile)
    put(f"{window}/name.svg", word_svg("#000", "#000", True, "letters"))
    put(f"{window}/name-sign.svg", word_svg("#000", "#000", True, "sign"))
    put("docs/media/logo-dark.svg", word_svg(bolt.CHALK, bolt.LEMON))
    put("docs/media/logo-light.svg", word_svg(bolt.INK, bolt.INK))
    print("name: width / height =", round((word(True)[2] + 6) / 106, 4))


if __name__ == "__main__":
    main()
