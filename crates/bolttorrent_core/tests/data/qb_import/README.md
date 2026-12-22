# Resume data written by libtorrent

`qb_import`'s tests read these as qBittorrent's `BT_backup` would hold them. `make.py` wrote them
with libtorrent 2.1.3 (`pip install libtorrent`): no user's torrent is in them.

* `show.torrent`: a folder `Show` with `a.bin` (200 000 bytes) and `b.txt` (10 000 bytes),
  pieces of 16 KiB, 13 of them.
* `complete.fastresume`: libtorrent checked all of it. `file-version` 2, `pieces` = `ff f8`.
* `partial.fastresume`: pieces 4 and 9 damaged, `b.txt` missing. `pieces` = `f7 b0`
  (0-3, 5-8, 10 and 11).

Libtorrent 2 writes the map packed, a bit a piece, the most significant first: the layout of a
`.bitv`. The save path in them is `D:/Torrents`; the tests put their own folder there.
