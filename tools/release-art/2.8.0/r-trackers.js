// fold
// A line of the page, written by rows.py: change it there.
rowFilm({ title: "Trackers in columns: a click on Seeds, and the rows change places", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const A = PHONE ? [31, 412, 128] : [31, 412, 0, 128], O1 = PHONE ? [2, 0, 1] : [2, 0, 3, 1], GO = 8, BACK = 20, y = PHONE ? RC + 10.2 : RC, p = PHONE ? 5.6 : 9, h = PHONE ? 3.2 : 5;
  R({ n: "Trackers in columns", sub: "Seeds, peers and the next announce", subS: "Seeds, peers, next announce", sign: [[0, "table-2", C.t2], [GO, "table-2", C.acc], [BACK, "table-2", C.t2]], right: [["as they came"], [GO, "by seeds"], [BACK, "as they came"]], rc: s => s[0] === "b" ? C.text : C.t2 });
  A.forEach((v, i) => { const k = spring(t - GO - .05 * O1[i], 1.8, .8) - spring(t - BACK - .05 * i, 1.8, .9), yy = y + (lerp(i, O1[i], k) - (A.length - 1) / 2) * p, W = RB; rr(g, RBX, yy - h / 2, W * .4, h, h / 2, C.track); if (v) rr(g, RBX, yy - h / 2, Math.max(h, W * .4 * Math.sqrt(v / 412)), h, h / 2, i === 1 ? mix(C.fill, C.acc, k) : mix(C.fill, C.t2, k * .7)); [.47, .66, .84].forEach((a, j) => rr(g, RBX + W * a, yy - h / 2, W * [.13, .1, .16][j] * (v || j > 1 ? 1 : .45), h, h / 2, mix(C.track, C.t2, .35))); });
} });
