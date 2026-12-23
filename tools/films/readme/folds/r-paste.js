// Paste and go: it downloads, is done, and the next one goes.
{
  const D = 24, B = 15.4, NEXT = 18.2, S = NEXT + .5 - D, way = t => seg(t, S, B) * .85 + smooth(seg(t, S, B)) * .15, f = t => t > NEXT + .5 ? way(t - D) : way(t), pc = t => Math.round(f(t) * 100) + "%";
  rowFilm({ title: "Paste and go: a download fills up and is done", dur: D, calm: 5.8, draw(g, t) {
    prow(g, t, { n: "Paste and go", sub: "A magnet, a .torrent or a plain link to a file", subS: "Magnet, .torrent or a link", sign: [[0, DOWN, C.fill], [B, DONE, C.t2], [NEXT + .35, DOWN, C.fill]], pc: [[pc(0)], ...[1, 2.9, 4.8, 6.7, 8.6, 10.5, 12.4, 14.1].map(T => [T, pc(T)]), [B, "100%"], [NEXT + .35, "0%"], ...[20.4, 22.2, 23.4].map(T => [T, pc(T)])], right: [["↓ 14.3 MB/s"], [7.4, "↓ 15.1 MB/s"], [B, "done"], [NEXT + .35, "↓ 9.6 MB/s"], [20.8, "↓ 14.3 MB/s"]] }); rowBar(g, f(t), t < NEXT + .5 ? into(t, NEXT, NEXT + .4) : 0, C.fill);
  } });
}
