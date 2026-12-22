"""Writes the resume data of qb_import's tests with libtorrent itself (pip install libtorrent;
2.1.3 made the files here). A two-file torrent of 13 pieces, a number that is not a multiple of
8, is checked by libtorrent once with all of its data and once with pieces 4 and 9 damaged and
b.txt missing; the resume data of each is written as qBittorrent writes it (without the info
dictionary), with a neutral save path.

    python -I make.py <folder>   ->  show.torrent, complete.fastresume, partial.fastresume
"""
import os
import sys
import time

import libtorrent as lt

PIECE = 16384


def data(seed, n):
    return bytes((i * 31 + seed * 7 + (i >> 9)) & 0xFF for i in range(n))


def lay(folder, partial):
    show = os.path.join(folder, "Show")
    os.makedirs(show, exist_ok=True)
    a = bytearray(data(1, 200_000))
    if partial:
        a[4 * PIECE + 100] ^= 0xFF
        a[9 * PIECE + 5] ^= 0xFF
    with open(os.path.join(show, "a.bin"), "wb") as f:
        f.write(a)
    if not partial:
        with open(os.path.join(show, "b.txt"), "wb") as f:
            f.write(data(2, 10_000))


def make_torrent(folder):
    fs = lt.file_storage()
    lt.add_files(fs, os.path.join(folder, "Show"))
    ct = lt.create_torrent(fs, PIECE, flags=lt.create_torrent.v1_only)
    ct.set_creator("libtorrent test fixture")
    lt.set_piece_hashes(ct, folder)
    e = ct.generate()
    e.pop(b"creation date", None)
    return lt.bencode(e)


def resume(torrent, folder):
    s = lt.session(
        {
            "listen_interfaces": "127.0.0.1:0",
            "enable_dht": False,
            "enable_lsd": False,
            "enable_upnp": False,
            "enable_natpmp": False,
            "alert_mask": lt.alert.category_t.all_categories,
        }
    )
    p = lt.add_torrent_params()
    p.ti = lt.torrent_info(lt.bdecode(torrent))
    p.save_path = folder
    p.flags &= ~lt.torrent_flags.auto_managed
    p.flags |= lt.torrent_flags.paused
    h = s.add_torrent(p)
    h.force_recheck()
    h.resume()
    for _ in range(200):
        if h.status().state not in (
            lt.torrent_status.checking_files,
            lt.torrent_status.checking_resume_data,
        ):
            break
        time.sleep(0.05)
    time.sleep(0.5)
    h.pause()
    h.save_resume_data(lt.save_resume_flags_t.flush_disk_cache)
    for _ in range(200):
        for a in s.pop_alerts():
            if isinstance(a, lt.save_resume_data_alert):
                d = lt.bdecode(lt.write_resume_data_buf(a.params))
                d[b"save_path"] = b"D:/Torrents"
                return lt.bencode(d)
            if isinstance(a, lt.save_resume_data_failed_alert):
                raise SystemExit(a.message())
        time.sleep(0.05)
    raise SystemExit("no resume data")


out = os.path.abspath(sys.argv[1])
work = os.path.join(out, "work")
lay(os.path.join(work, "source"), False)
torrent = make_torrent(os.path.join(work, "source"))
with open(os.path.join(out, "show.torrent"), "wb") as f:
    f.write(torrent)
for name, partial in (("complete", False), ("partial", True)):
    folder = os.path.join(work, name)
    lay(folder, partial)
    with open(os.path.join(out, f"{name}.fastresume"), "wb") as f:
        f.write(resume(torrent, folder))
