"""Packs BoltTorrent.app into the disk image people open: the drawn window of `draw.py`, the program on its left, the
Applications folder on its right, an icon for the volume.

    python tools/mac/dmg/make.py <BoltTorrent.app> <out.dmg> [--lang en|ru] [--volume <name>]

`tools/mac/build.sh --dmg` runs it, with the two packages of `requirements.txt`. The window is described in the `.DS_Store` of
the volume, written here directly: no Finder is opened or scripted, so it works over ssh and on a build machine.

How Finder finds the picture (read from its code on macOS 27.3): the bookmark in `pBBk`, or, only when there is none, the
alias in `icvp`. If the one it takes leads nowhere there is no second try and the window has no picture. An alias knows its
volume by the name, so while another image called «BoltTorrent» was open (the version before, say) the new one stood as
«BoltTorrent 1» and its alias led nowhere. A bookmark made by macOS itself knows the volume by its UUID and finds it under
any name; one put together by `mac_alias` does not do on macOS 26.2 (dmgbuild's issue 273). So: the version in the
volume's name, for a person as well, a bookmark as Finder writes it, and the alias for whoever reads nothing else.
"""
import argparse
import os
import plistlib
import shutil
import subprocess
import tempfile
from pathlib import Path

from ds_store import DSStore, store
from mac_alias import Alias

from layout import APP, BELOW, ICON, LINK, TEXT, TITLE, VIEW, WIDTH

HERE = Path(__file__).resolve().parent
# Where the window opens: near the middle of a 13 to 16 inch display.
CORNER = (380, 170)
# Finder never shows a name that begins with «._», not even to those who have hidden files shown.
PICTURE = "._background.tiff"
# Finder cuts a longer bookmark in pieces (`pBBk`, `pBB0`, `pBB1`). Ours stays whole: nobody knows which older Finder can put
# them together. That takes a short path while the image is packed: the bookmark tells of both, picture and image file.
WHOLE = 1500
SHORT = "/private/tmp"
store.codecs.pop(b"pBBk", None)     # `ds_store` would take it apart and put it together its own way


def run(*args, **more):
    return subprocess.run([str(a) for a in args], check=True, stdout=subprocess.PIPE, **more).stdout


def volume_icon(out, work):
    """volume.png in the sizes of an .icns."""
    folder = work / "volume.iconset"
    folder.mkdir()
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
            run("sips", "-z", size * scale, size * scale, HERE / "volume.png", "--out", folder / name)
    run("iconutil", "-c", "icns", folder, "-o", out)


def bookmark(file, work):
    """The bookmark of `file` as macOS makes it, without the pass for sandboxed apps it adds by itself (1 << 29): Finder's own
    have none, and it is a third of the length."""
    out = work / "bookmark"
    run("osascript", "-l", "JavaScript", "-e", """function run(a) {
        ObjC.import("Foundation")
        const why = Ref(), none = $(), url = $.NSURL.fileURLWithPath(a[0])
        const data = url.bookmarkDataWithOptionsIncludingResourceValuesForKeysRelativeToURLError(1 << 29, none, none, why)
        if (data.isNil()) throw new Error(why[0].localizedDescription.js)
        if (!data.writeToFileAtomically(a[1], true)) throw new Error("not written")
    }""", file, out)
    data = out.read_bytes()
    if data[:4] != b"book" or len(data) > WHOLE:
        raise SystemExit(f"make.py: a bookmark of {len(data)} bytes, whole it may have {WHOLE}")
    return data


def window(root, app, mark):
    """How Finder shows the volume. `mark`: the bookmark of its picture."""
    with DSStore.open(str(root / ".DS_Store"), "w+") as d:
        d["."]["vSrn"] = ("long", 1)
        d["."]["bwsp"] = {
            "WindowBounds": f"{{{{{CORNER[0]}, {CORNER[1]}}}, {{{WIDTH}, {VIEW + TITLE}}}}}",
            "ContainerShowSidebar": False, "ShowSidebar": False, "SidebarWidth": 180, "PreviewPaneVisibility": False,
            "ShowPathbar": False, "ShowStatusBar": False, "ShowTabView": False, "ShowToolbar": False,
        }
        d["."]["icvl"] = ("type", b"icnv")
        d["."]["icvp"] = {
            "viewOptionsVersion": 1, "arrangeBy": "none",
            "backgroundType": 2, "backgroundImageAlias": Alias.for_file(str(root / PICTURE)).to_bytes(),
            "backgroundColorRed": 1.0, "backgroundColorGreen": 1.0, "backgroundColorBlue": 1.0,
            "gridOffsetX": 0.0, "gridOffsetY": 0.0, "gridSpacing": 100.0,
            "iconSize": float(ICON), "textSize": float(TEXT), "labelOnBottom": True,
            "showIconPreview": True, "showItemInfo": False, "scrollPositionX": 0.0, "scrollPositionY": 0.0,
        }
        d["."]["pBBk"] = ("blob", mark)
        d[app]["Iloc"] = APP
        d["Applications"]["Iloc"] = LINK
        # This one is shown to them: it stands below what the window shows.
        d[".VolumeIcon.icns"]["Iloc"] = BELOW


def check(image, work):
    """Opens the finished image somewhere else and asks macOS where its bookmark leads, as Finder does."""
    seen = work / "seen"
    seen.mkdir()
    run("hdiutil", "attach", "-quiet", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint", seen, image)
    try:
        shutil.copyfile(seen / ".DS_Store", work / "store")
        with DSStore.open(str(work / "store"), "r") as d:
            (work / "bookmark").write_bytes(b"".join(bytes(e.value) for e in d if e.filename == "." and e.code == b"pBBk"))
        found = run("osascript", "-l", "JavaScript", "-e", """function run(a) {
            ObjC.import("Foundation")
            const data = $.NSData.dataWithContentsOfFile(a[0]), none = $(), quiet = (1 << 8) | (1 << 9)
            const url = $.NSURL.URLByResolvingBookmarkDataOptionsRelativeToURLBookmarkDataIsStaleError(data, quiet, none, Ref(), Ref())
            return url.isNil() ? "" : url.path.js
        }""", work / "bookmark", text=True).strip()
    finally:
        run("hdiutil", "detach", "-quiet", "-force", seen)
    if found != str(seen / PICTURE):
        raise SystemExit(f"make.py: Finder would not find the picture of the window (it is looked for at {found or 'no place'})")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("app", type=Path)
    a.add_argument("out", type=Path)
    a.add_argument("--lang", default="en", choices=["en", "ru"])
    a.add_argument("--volume", help="the name of the volume and of its window (default: BoltTorrent and the version)")
    a = a.parse_args()
    # The version in the name tells two open images apart, for a person too.
    with open(a.app / "Contents/Info.plist", "rb") as f:
        volume = a.volume or f"BoltTorrent {plistlib.load(f)['CFBundleShortVersionString']}"
    # The real path, with no link in it (/tmp and /var are links): the alias must say where on the volume the picture is, not
    # how to get there from the link.
    work = Path(tempfile.mkdtemp(prefix="bt", dir=SHORT))
    root = work / "mount"
    root.mkdir()
    attached = False
    try:
        size = sum(f.lstat().st_size for f in a.app.rglob("*")) // 1_000_000
        run("hdiutil", "create", "-quiet", "-size", f"{size * 12 // 10 + 30}m", "-fs", "HFS+", "-volname", volume,
            "-type", "UDIF", "-layout", "SPUD", work / "draft.dmg")
        run("hdiutil", "attach", "-quiet", "-nobrowse", "-noautoopen", "-owners", "off", "-mountpoint", root, work / "draft.dmg")
        attached = True
        run("ditto", a.app, root / a.app.name)
        os.symlink("/Applications", root / "Applications")
        # one file with the picture for ordinary displays and for Retina ones
        run("tiffutil", "-cathidpicheck", HERE / f"{a.lang}.png", HERE / f"{a.lang}@2x.png", "-out", root / PICTURE,
            stderr=subprocess.DEVNULL)
        volume_icon(root / ".VolumeIcon.icns", work)
        run("SetFile", "-a", "C", root)  # the volume has an icon of its own
        window(root, a.app.name, bookmark(root / PICTURE, work))
        shutil.rmtree(root / ".fseventsd", ignore_errors=True)
        os.sync()
        run("hdiutil", "detach", "-quiet", root)
        attached = False
        a.out.unlink(missing_ok=True)
        run("hdiutil", "convert", "-quiet", work / "draft.dmg", "-format", "ULMO", "-o", a.out)
        check(a.out, work)
    finally:
        if attached:
            subprocess.run(["hdiutil", "detach", "-quiet", "-force", str(root)], check=False)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
