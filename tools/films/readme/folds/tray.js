// The tray next to the clock: here the window goes when it is closed. Everything goes on.
rowFilm({ title: "The tray next to the clock with the icon of BoltTorrent: 7.9 MB/s down, 1.1 MB/s up", dur: 12, calm: 1, draw(g, t) {
  const y = RC, x = UR; string(g, 9); say(g, "16:20", x, y + 4.5, 12.6, C.t2, { al: "right" }); say(g, "ENG", x - 50, y + 4.4, 12, C.t2, { al: "right" }); mark(g, x - 98, y, 19); icon(g, "chevron-up", x - 128, y, 14, C.t2, { lw: 2 });
  val(g, [["↓ 7.9 MB/s"], [4, "↓ 8.4 MB/s"], [9, "↓ 7.9 MB/s"]], t, 1, y + 4.5, 12.6, C.t2);
} });
