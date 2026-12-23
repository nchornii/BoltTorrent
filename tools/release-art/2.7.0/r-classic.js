// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "A denser Classic: thirteen rows become twenty", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 9, BACK = 19, k = spring(t - GO, 1.7, .9) - spring(t - BACK, 1.9, .95);
  R({ n: "A denser Classic", sub: "View, Rows, Compact: 20 where 13 stood", subS: "View, Rows, Compact", draw: (g, y) => { g.save(); g.translate(1, y - 9); rr(g, .7, .7, 16.6, 16.6, 3.5, null, { line: C.t2, lw: 1.5 }); clip(g, 1.4, 1.4, 15.2, 15.2, 2.6, () => { g.fillStyle = C.t2; for (let i = 1; i < 7; i++) g.fillRect(1, lerp(i * 5.4 + .2, i * 3.1 + .2, k), 16, 1.3); }); g.restore(); }, pc: [[""], [GO, "Compact"], [BACK, ""]], right: [["13 rows"], [GO + .05, "16 rows"], [GO + .28, "20 rows"], [BACK, "13 rows"]], rc: () => C.text }); rowBar(g, .65 + .35 * k);
} });
