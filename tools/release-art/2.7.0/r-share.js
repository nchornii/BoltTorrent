// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Share a folder by link: the link is ready, it is copied, and the folder goes out", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const L = 6, GO = 8.6, B = 17.5, BACK = 21, f = t => seg(t, GO + .3, B) * .6 + smooth(seg(t, GO + .3, B)) * .4;
  R({ n: "Share a folder by link", sub: "Drop it on the window, press Enter, send the link", subS: "Drop it, Enter, send the link", sign: [[0, "folder", C.t2], [L, "link", C.acc], [GO, UPL, C.fill], [B, DONE, C.t2], [BACK, "folder", C.t2]], pc: [[""], [GO + .3, "0%"], ...[2, 4, 6, 7.6].map(d => [GO + d, Math.round(f(GO + d) * 100) + "%"]), [B, "100%"], [BACK, ""]], right: [["23.4 GB"], [L, "link copied"], [GO, "↑ 18.4 MB/s"], [B, "sent"], [BACK, "23.4 GB"]], rc: s => s[0] === "l" || s[0] === "↑" ? C.text : C.t2 }); rowBar(g, t < BACK + .5 ? f(t) : 0, into(t, BACK, BACK + .4));
} });
