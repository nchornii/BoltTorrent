// fold
// A line of the page, written by rows.py: change it there.
rowFilm({ title: "A lighter program: 119 MB become 88", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 6, BACK = 21, k = spring(t - GO, 1.3, .74) - io(t, BACK, BACK + .6);
  R({ n: "A lighter program", sub: "88 MB where it was 119, and less work at rest", subS: "88 MB where it was 119", draw: (g, y) => { const q = t - GO, a = q > 0 ? Math.exp(-1.5 * q) * Math.sin(q * 5.2) : 0; g.save(); g.translate(10, y - 3.4 * Math.max(0, a)); g.rotate(-.42 * a); icon(g, "feather", 0, 0, 18, mix(C.t2, C.acc, Math.min(1, Math.max(0, k)))); g.restore(); }, pc: [["2.7"], [GO, "2.8"], [BACK, "2.7"]], right: [["119 MB"], [GO + .05, "104 MB"], [GO + .22, "92 MB"], [GO + .42, "88 MB"], [BACK, "119 MB"]], rc: () => C.text }); rowBar(g, lerp(1, 88 / 119, k));
} });
