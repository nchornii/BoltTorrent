// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Check only the files you choose: three files are read and are whole", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 11.5, B = 16.5, BACK = 21.5, f = t => seg(t, GO + .5, B) * .5 + smooth(seg(t, GO + .5, B)) * .5;
  R({ n: "Check only the files you choose", nS: "Check chosen files", sub: "One film out of a huge torrent, and it stays paused", subS: "One film, not all 148 files", sign: [[0, "circle-pause", C.t2], [GO, "scan-search", C.text], [B, DONE, C.t2], [BACK, "circle-pause", C.t2]], pc: [["148 files"], [GO, "3 files"], [BACK, "148 files"]], right: [["paused"], [GO + .1, "0%"], ...[1.2, 2.2, 3.2, 4.2].map(d => [GO + d, Math.round(f(GO + d) * 100) + "%"]), [B, "whole"], [BACK, "paused"]], rc: s => s === "paused" ? C.t2 : C.text }); rowBar(g, t < GO + .5 ? .61 : t < BACK + .5 ? f(t) : .61 * out(t, BACK + .5, BACK + 1), t < GO + .5 ? into(t, GO, GO + .4) : t < BACK + .5 ? into(t, BACK, BACK + .4) : 0, t < GO + .5 || t > BACK + .5 ? C.dim : C.fill);
} });
