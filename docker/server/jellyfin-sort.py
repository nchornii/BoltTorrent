#!/usr/bin/env python3
"""Puts finished downloads where Jellyfin expects them, and keeps them seeding from there.

    Films  ->  Movies/Title (Year)/Title (Year).mkv
    Shows  ->  Shows/Title (Year)/Season 01/Title-S01E01.mkv

BoltTorrent runs it when a download finishes ("Run program" in the settings). Everything about the
torrent goes through the Web API: the files get their names there, are moved on the disk, and the
torrent is pointed at the new folder, where BoltTorrent checks them before it seeds on.

    jellyfin-sort.py --setup            settings and categories, once
    jellyfin-sort.py --dry-run <hash>   says what it would do
    jellyfin-sort.py <hash>             does it by hand
    jellyfin-sort.py --watch            stays, and sorts what gets its category after it finished

What it cannot place for certain stays where it is, and the log says why. A wrong title or year:
rename the torrent in BoltTorrent, e.g. to "Loki (2021) S02", and run it again by hand.
"""
import errno
import fcntl
import glob
import http.cookiejar
import json
import os
import re
import shutil
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

DOWNLOADS = os.environ.get("DOWNLOAD_DIR") or "/downloads"
LIBRARY = os.environ.get("LIBRARY_DIR") or DOWNLOADS
INCOMPLETE = os.path.join(DOWNLOADS, "incomplete")
FILMS = os.path.join(LIBRARY, "Movies")
SHOWS = os.path.join(LIBRARY, "Shows")
CATEGORIES = {"films": FILMS, "movies": FILMS, "shows": SHOWS, "series": SHOWS, "tv": SHOWS}

CONFIG = os.environ.get("XDG_CONFIG_HOME") or "/config"
LOG = os.path.join(CONFIG, "jellyfin-sort.log")
SEEN = os.path.join(CONFIG, "jellyfin-sort.json")
URL = os.environ.get("BOLTTORRENT_URL") or f"http://127.0.0.1:{os.environ.get('WEBUI_PORT') or 8080}"
API = URL.rstrip("/") + "/api/v2/"
EVERY = 10

VIDEO = {".mkv", ".mp4", ".avi", ".m4v", ".mov", ".ts", ".m2ts", ".wmv", ".webm", ".mpg"}
SUBTITLES = {".srt", ".ass", ".ssa", ".sub", ".idx", ".vtt", ".sup"}
UNFINISHED = ".!qB"
YEAR = r"(?<!\d)(?:19|20)\d\d(?!\d)"
QUALITY = re.compile(
    r"\b(?:\d{3,4}[pi]|4k|uhd|web-?dl(?:rip)?|webrip|blu-?ray|b[dr]rip|bdremux|remux|hdtv(?:rip)?"
    r"|hdrip|dvd(?:rip)?|x26[45]|h\.?26[45]|hevc|avc)\b", re.I)
SEASON = re.compile(r"(?:\bseason|\bсезон)[ ._-]*(\d{1,2})\b|\b(\d{1,2})[ ._-]*сезон|\bS(\d{1,2})(?=\b|E\d)", re.I)
EPISODE = re.compile(
    r"\bS(\d{1,2})[ ._-]?E(\d{1,3})(?:-?E(\d{1,3}))?(?!\d)|(?<!\d)(\d{1,2})x(\d{2,3})(?!\d)", re.I)
EPISODE_ONLY = re.compile(
    r"\b(?:E|EP|Episode|Серія|Серия)[ ._-]*(\d{1,3})\b|^(\d{1,3})(?=[ ._-]|$)|\s-\s(\d{1,3})(?=[ ._\[(]|$)", re.I)


class Skip(Exception):
    """It stays where it is, for this reason."""


# ---- names ------------------------------------------------------------------------------------

def clean(s):
    s = re.sub(r"^\s*(?:\[[^\]]*\]\s*)+", "", s)
    if " " not in s.strip():
        s = s.replace(".", " ")
    s = s.replace("_", " ")
    s = re.sub(r'[\\/:*?"<>|\x00-\x1f]', " ", s)
    return re.sub(r"\s+", " ", s).strip(" .-–([{,")


def title_year(name):
    """The title and the year of a release's name; either may be empty."""
    stem, ext = os.path.splitext(name)
    if ext.lower() in VIDEO:
        name = stem
    # "Назва / Title (2023)": the last of them is the original one
    name = re.split(r"\s+/\s+", name)[-1]
    ends = [m.start() for m in (QUALITY.search(name), SEASON.search(name), EPISODE.search(name)) if m and m.start()]
    head = name[:min(ends)] if ends else name
    before = QUALITY.search(name)
    years = [m for m in re.finditer(YEAR, name[:before.start()] if before else name) if clean(name[:m.start()])]
    year = years[-1] if years else None
    if year:
        head = head[:year.start()]
    return clean(head), year.group() if year else ""


def season_of(text):
    m = SEASON.search(text)
    return int(next(g for g in m.groups() if g)) if m else None


def episode_of(rel, torrent):
    """(season, "E05" or "E05-E06") of a file, or None."""
    stem = os.path.splitext(rel[-1])[0]
    if m := EPISODE.search(stem):
        season, first, last = m[1] or m[4], m[2] or m[5], m[3]
        return int(season), f"E{int(first):02}" + (f"-E{int(last):02}" if last else "")
    season = next((s for s in map(season_of, [stem, *reversed(rel[:-1]), torrent]) if s is not None), None)
    m = EPISODE_ONLY.search(stem)
    if season is None or not m:
        return None
    return season, f"E{int(next(g for g in m.groups() if g)):02}"


def show_year(name, year, season):
    """The year when it is the show's: "Loki (2021) S02". In "Loki - Season 2 (2023)" it is the
    season's, and Jellyfin would look for another show by it."""
    mark = SEASON.search(name)
    return year if season <= 1 or (mark and year in name[:mark.start()]) else ""


def show_folder(title, year):
    """The show's folder: the one that is there already, else a new one."""
    there = []
    if os.path.isdir(SHOWS):
        for d in sorted(os.listdir(SHOWS)):
            m = re.fullmatch(r"(.*?)(?: \((\d{4})\))?", d)
            if m[1].casefold() == title.casefold() and os.path.isdir(os.path.join(SHOWS, d)):
                there.append((d, m[2] or ""))
    for d, y in there:
        if not year or not y or y == year:
            return d
    return f"{title} ({year})" if year else title


# ---- the plan ---------------------------------------------------------------------------------

def is_video(f):
    return (f["wanted"] and os.path.splitext(f["rel"][-1])[1].lower() in VIDEO
            and not any(re.search(r"\b(?:sample|trailer)\b", p, re.I) for p in f["rel"]))


def plan(name, category, files):
    """(new folder of the torrent's files, {old folder inside it: new name}, {file index: new name})"""
    base = CATEGORIES.get(category.casefold())
    if base is None:
        raise Skip(f"category {category!r} is not sorted")
    title, year = title_year(name)
    if not title:
        raise Skip("no title in the torrent's name")
    videos = [f for f in files if is_video(f)]
    if not videos:
        raise Skip("no video in it")
    depth = {len(f["rel"]) for f in videos}
    if depth - {1} and depth - {2}:
        raise Skip("its videos lie in folders of different depth, or too deep")
    inside = depth == {2}
    dirs, names = {}, {}
    if base == FILMS:
        if any(EPISODE.search(f["rel"][-1]) for f in videos):
            raise Skip(f"it looks like a show, but its category is {category!r}")
        if len(videos) > 1:
            raise Skip(f"{len(videos)} videos in one film's torrent")
        full = f"{title} ({year})" if year else title
        folder = os.path.join(base, full)
        if inside:
            if any(len(f["rel"]) == 1 and f["there"] for f in files):
                raise Skip("the film lies in a folder beside other files")
            folder, dirs = base, {videos[0]["rel"][0]: full}
        names[videos[0]["index"]] = full
    else:
        found = {f["index"]: episode_of(f["rel"], name) for f in videos}
        if len(videos) == 1 and not found[videos[0]["index"]]:
            # Named as a film before its category was put right: the torrent's name still says it.
            found[videos[0]["index"]] = episode_of([name], name)
        if unknown := [f["rel"][-1] for f in videos if not found[f["index"]]]:
            raise Skip(f"no season and episode in {unknown[0]!r}")
        seasons = {s for s, _ in found.values()}
        show = show_folder(title, show_year(name, year, min(seasons)))
        folder = os.path.join(base, show)
        if inside:
            for f in videos:
                new = f"Season {found[f['index']][0]:02}"
                if dirs.setdefault(f["rel"][0], new) != new:
                    raise Skip("a folder of it holds several seasons")
            if len(set(dirs.values())) < len(dirs):
                raise Skip("a season of it is in several folders")
        elif len(seasons) > 1:
            raise Skip("several seasons in one folder")
        else:
            folder = os.path.join(folder, f"Season {min(seasons):02}")
        for f in videos:
            season, episode = found[f["index"]]
            names[f["index"]] = f"{title}-S{season:02}{episode}"
    # The endings, and the subtitles named after a video.
    out = {}
    for v in videos:
        stem, ext = os.path.splitext(v["rel"][-1])
        out[v["index"]] = names[v["index"]] + ext
        for f in files:
            leaf = f["rel"][-1]
            if (f["wanted"] and f["rel"][:-1] == v["rel"][:-1] and leaf.startswith(stem + ".")
                    and os.path.splitext(leaf)[1].lower() in SUBTITLES):
                out[f["index"]] = names[v["index"]] + leaf[len(stem):]
    if len({(tuple(f["rel"][:-1]), out[f["index"]].casefold()) for f in files if f["index"] in out}) < len(out):
        raise Skip("two of its files would get one name")
    return folder, dirs, out


# ---- BoltTorrent ------------------------------------------------------------------------------

class Bolt:
    def __init__(self):
        self.web = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        password = os.environ.get("WEBUI_PASSWORD")
        # Without one: "Bypass authentication for clients on localhost" in the settings.
        if password:
            self.post("auth/login", username=os.environ.get("WEBUI_USERNAME") or "admin", password=password)

    def call(self, path, data=None):
        try:
            # A large film is read whole before this answers.
            with self.web.open(API + path, data, timeout=6 * 3600) as r:
                return r.read().decode()
        except urllib.error.HTTPError as e:
            why = e.read().decode(errors="replace").strip()
            if e.code in (401, 403) and not os.environ.get("WEBUI_PASSWORD"):
                why += " (set WEBUI_PASSWORD, or let localhost in without a password)"
            raise RuntimeError(f"{path.split('?')[0]}: {e.code} {why}") from None

    def get(self, path, /, **args):
        return json.loads(self.call(f"{path}?{urllib.parse.urlencode(args)}"))

    def post(self, path, /, **args):
        return self.call(path, urllib.parse.urlencode(args).encode())


def say(text):
    line = f"{time.strftime('%Y-%m-%d %H:%M:%S')} {text}"
    print(line, flush=True)
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def setup(bolt):
    os.makedirs(INCOMPLETE, exist_ok=True)
    bolt.post("app/setPreferences", json=json.dumps({
        "temp_path_enabled": True, "temp_path": INCOMPLETE, "incomplete_files_ext": True,
        "autorun_enabled": True, "autorun_program": f'"{os.path.abspath(__file__)}"'}))
    there = {c.casefold() for c in bolt.get("torrents/categories")}
    for name in ("Films", "Shows"):
        if name.casefold() not in there:
            bolt.post("torrents/createCategory", category=name)
    p = bolt.get("app/preferences")
    say(f"Set up: unfinished in {p['temp_path']}, on completion {p['autorun_program']}")


def move(old, new):
    try:
        os.rename(old, new)
    except OSError as e:
        if e.errno != errno.EXDEV:
            raise
        # Another disk: under its name only once it is whole.
        part = new + ".moving"
        try:
            shutil.copy2(old, part)
            os.rename(part, new)
        except BaseException:
            if os.path.exists(part):
                os.remove(part)
            raise
        os.remove(old)


def remove_empty(folder):
    for d, _, _ in os.walk(folder, topdown=False):
        try:
            os.rmdir(d)
        except OSError:
            pass


def on_disk(path, endings):
    """The file under its own name or with the ending of an unfinished one: (path, ending)."""
    return next(((path + e, e) for e in ("", *endings) if os.path.isfile(path + e)), (None, ""))


def sort(bolt, hash_, dry=False, quiet=False):
    # The program starts a moment before the list says 100 %.
    for wait in range(1 if dry else 20):
        time.sleep(min(wait, 1))
        found = bolt.get("torrents/info", hashes=hash_)
        if not found:
            raise Skip("no such torrent")
        t = found[0]
        if t["progress"] >= 1:
            break
    else:
        raise Skip("it is not finished")
    root = os.path.basename(t["root_path"]) if t["root_path"] else None
    old = t["root_path"] or t["save_path"]
    # The parts BoltTorrent keeps of files deleted from the disk have a place only it knows.
    if any(glob.glob(os.path.join(glob.escape(d), ".bolttorrent", f"{t['hash'][:16]}-*"))
           for d in {old, t["save_path"]}):
        raise Skip("some of its files were deleted from the disk; move it in BoltTorrent itself")
    # Another ending can be chosen in the settings, and older downloads may still have theirs.
    chosen = bolt.get("app/preferences").get("bolttorrent_incomplete_files_ext") or UNFINISHED
    endings = list(dict.fromkeys((chosen, UNFINISHED)))
    files = []
    for f in bolt.get("torrents/files", hash=hash_):
        rel = f["name"].split("/")[1 if root else 0:]
        path = os.path.join(old, *rel)
        there, ending = on_disk(path, endings)
        files.append({"index": f["index"], "rel": rel, "wanted": f["priority"] > 0,
                      "whole": f["progress"] >= 1, "there": there, "ending": ending or chosen})
    if gone := [f["rel"][-1] for f in files if f["wanted"] and not f["there"]]:
        raise Skip(f"{gone[0]!r} is not in {old}")
    folder, dirs, names = plan(t["name"], t["category"], files)
    stays = os.path.normpath(folder) == os.path.normpath(old)

    # What is on the disk, and where it goes. A piece of a file that was not chosen goes along, as
    # the check needs it; under its unfinished name, so Jellyfin does not take it for a video.
    moves, partial = [], False
    for f in files:
        rel = [dirs.get(f["rel"][0], f["rel"][0]), *f["rel"][1:]] if len(f["rel"]) > 1 else list(f["rel"])
        rel[-1] = names.get(f["index"], rel[-1])
        f["new"] = rel
        if f["there"]:
            partial |= not f["whole"]
            new = os.path.join(folder, *rel) + ("" if f["whole"] else f["ending"])
            if new != f["there"]:
                if os.path.lexists(new):
                    raise Skip(f"{new} exists already")
                moves.append((f, new))
    if quiet and not moves:
        return
    say(f"{t['name']!r}: {old} -> {folder}")
    for f, new in moves:
        say(f"    {'/'.join(f['rel'])} -> {os.path.relpath(new, folder)}")
    if dry:
        return
    if not moves:
        say("    in place already")
        return

    if partial and not bolt.get("app/preferences").get("incomplete_files_ext"):
        bolt.post("app/setPreferences", json=json.dumps({"incomplete_files_ext": True}))
    was_stopped = t["state"].startswith(("stopped", "paused"))
    bolt.post("torrents/stop", hashes=hash_)
    done, made = [], []
    try:
        prefix = [root] if root else []
        for f in files:
            if f["new"][-1] != f["rel"][-1]:
                bolt.post("torrents/renameFile", hash=hash_, oldPath="/".join(prefix + f["rel"]),
                          newPath="/".join(prefix + f["rel"][:-1] + f["new"][-1:]))
        for a, b in dirs.items():
            if a != b:
                bolt.post("torrents/renameFolder", hash=hash_, oldPath="/".join(prefix + [a]),
                          newPath="/".join(prefix + [b]))
        if not stays:
            for f, new in moves:
                path = os.path.join(old, *f["new"])
                now, _ = on_disk(path, endings)
                d, missing = os.path.dirname(new), []
                while not os.path.isdir(d):
                    missing.append(d)
                    d = os.path.dirname(d)
                for d in reversed(missing):
                    os.mkdir(d)
                    made.append(d)
                move(now, new)
                done.append((now, new))
            r = json.loads(bolt.post("torrents/setContentPath", hash=hash_, path=folder))
            say(f"    checked: {json.dumps(r, ensure_ascii=False)}")
    except BaseException:
        for now, new in reversed(done):
            os.makedirs(os.path.dirname(now), exist_ok=True)
            move(new, now)
        for d in reversed(made):
            try:
                os.rmdir(d)
            except OSError:
                pass
        if not was_stopped:
            bolt.post("torrents/start", hashes=hash_)
        raise
    library = [os.path.normpath(d) for d in (FILMS, SHOWS)]
    sorted_before = any(os.path.normpath(old).startswith(d + os.sep) for d in library)
    if not stays and (root or sorted_before) and os.path.normpath(old) not in library:
        remove_empty(old)
        above = os.path.dirname(os.path.normpath(old))
        if sorted_before and above not in library and not os.listdir(above):
            os.rmdir(above)
    bolt.post("torrents/stop" if was_stopped else "torrents/start", hashes=hash_)
    t = bolt.get("torrents/info", hashes=hash_)[0]
    say(f"    done: {t['state']}, {t['progress']:.0%}, {t['content_path']}")


def attempt(bolt, hash_, dry=False, quiet=False):
    """One at a time: two episodes may finish together. True unless it failed."""
    with open(os.path.join(CONFIG, ".jellyfin-sort.lock"), "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            sort(bolt, hash_, dry, quiet)
        except Skip as e:
            say(f"{hash_}: left where it is: {e}")
        except Exception as e:
            say(f"{hash_}: FAILED, left where it was: {type(e).__name__}: {e}")
            return False
    return True


def look(bolt, seen):
    """Sorts the finished torrents whose category is not the one seen last. `seen` is None at the
    very first look: what is there already is only written down."""
    now = {}
    for t in bolt.get("torrents/info"):
        h, category = t["hash"], t["category"]
        busy = t["state"] == "moving" or t["state"].startswith("checking") or t.get("download_path")
        if t["progress"] < 1 or busy:
            if seen and h in seen:
                now[h] = seen[h]
            continue
        now[h] = category
        if seen is not None and seen.get(h) != category and category.casefold() in CATEGORIES:
            attempt(bolt, h, quiet=True)
    if now != seen:
        with open(SEEN + ".new", "w", encoding="utf-8") as f:
            json.dump(now, f)
        os.replace(SEEN + ".new", SEEN)
    return now


def watch():
    try:
        with open(SEEN, encoding="utf-8") as f:
            seen = json.load(f)
    except (OSError, ValueError):
        seen = None
    say("Watching the categories")
    bolt, told = None, None
    while True:
        wait = EVERY
        try:
            bolt = bolt or Bolt()
            seen = look(bolt, seen)
            told = None
        except Exception as e:
            # BoltTorrent is starting, or the session is over: signs in again, without hurry, as
            # wrong passwords get the address banned.
            if bolt is None or told:
                wait = 60 if "auth/login" in str(e) else EVERY
                if str(e) != told:
                    say(f"No answer from BoltTorrent, trying on: {e}")
                    told = str(e)
            bolt = None
        time.sleep(wait)


def main():
    args = sys.argv[1:]
    if "--help" in args or "-h" in args:
        print(__doc__)
        return 0
    dry = "--dry-run" in args
    hashes = [a for a in args if not a.startswith("-")] or [os.environ.get("BOLTTORRENT_HASH", "")]
    if not {"--setup", "--watch"} & set(args) and not all(hashes):
        print(__doc__)
        return 2
    if "--watch" in args:
        return watch()
    try:
        bolt = Bolt()
        if "--setup" in args:
            setup(bolt)
            return 0
    except Exception as e:
        say(f"FAILED: {e}")
        return 1
    return 0 if all([attempt(bolt, h, dry) for h in hashes]) else 1


if __name__ == "__main__":
    sys.exit(main())
