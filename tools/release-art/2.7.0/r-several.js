// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Several at once: files and links gather, five of them, and one button downloads them all", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const A = [3, 3.5, 4, 5.2, 5.7], GO = 8, B = 15.5, BACK = 19.5, f = t => t < GO + .3 || t > BACK + .5 ? 0 : seg(t, GO + .3, B) * .6 + smooth(seg(t, GO + .3, B)) * .4;
  R({ n: "Several at once", sub: "Dropped files and pasted links in one window", subS: "Files and links, one window", sign: [[0, "list-plus", C.t2], [GO, DOWN, C.fill], [B, DONE, C.t2], [BACK, "list-plus", C.t2]], pc: [[""], [GO + .3, "0%"], ...[1.4, 2.8, 4.2, 5.6].map(d => [GO + d, Math.round(f(GO + d) * 100) + "%"]), [B, "100%"], [BACK, ""]], right: [["none yet"], ...A.map((T, i) => [T, i ? `${i + 1} torrents` : "1 torrent"]), [GO, "↓ 38.4 MB/s"], [GO + 1.6, "↓ 84.2 MB/s"], [B, "done"], [BACK, "none yet"]] }); rowBar(g, f(Math.min(t, BACK)) || (t > B ? 1 : 0), t > BACK && t < BACK + .5 ? into(t, BACK, BACK + .4) : 0);
} });
