// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "New trophies: the rocket lives, and 25 of 64 become 26", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 7.5, BACK = 22.6;
  R({ n: "New trophies", sub: "They come alive, each in its own way", subS: "They come alive", draw: (g, y) => { const p = 1 + .16 * Math.exp(-5 * Math.max(0, t - GO)) * (t > GO ? Math.sin((t - GO) * 13) : 0); g.save(); g.translate(12, y); g.scale(.25 * p, .25 * p); g.drawImage({ href: "trophy:up_1t@0" }, -50, -50, 100, 100); g.restore(); }, right: [["25 of 64"], [GO, "26 of 64"], [BACK, "25 of 64"]], rc: () => C.text }); rowBar(g, lerp(25, 26, spring(t - GO, 1.6, .9) - io(t, BACK, BACK + .5)) / 64, 0, mix(C.fill, C.acc, io(t, GO, GO + .2) * (1 - io(t, GO + 1.4, GO + 2.2))));
} });
