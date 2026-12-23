// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Your month as a picture: thirty days, one of them the busiest, and the picture is copied", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const DAYS = [3, 9, 17, 8, 9, 11, 3, 24, 13, 23, 25, 15, 21, 3, 29, 16, 16, 20, 27, 13, 34, 41, 3, 15, 22, 26, 100, 27, 3, 21], GO = 14.5, BACK = 21.5;
  R({ n: "Your month as a picture", sub: "A torrent’s name is on it only if you tick it", subS: "The name only if you tick it", sign: [[0, "image", C.t2], [GO, "copy", C.acc], [GO + 1.1, "check", C.acc], [BACK, "image", C.t2]], pc: "198 GB", right: [["November"], [GO, "copied"], [BACK, "November"]], rc: s => s[0] === "c" ? C.text : C.t2 });
  const y1 = PHONE ? RC + 13.4 : RC + 9, H_ = PHONE ? 13 : 20, st = RB / 30; DAYS.forEach((v, i) => { const q = 1 + .5 * Math.exp(-Math.pow((t - GO - .1 - i * .016) * 9, 2)), h = Math.max(1.4, H_ * v / 100) * (i === 26 ? 1 : q); g.fillStyle = v === 100 ? C.acc : v < 4 ? C.line2 : mix(C.card, C.fill, .5); g.fillRect(RBX + i * st, y1 - h, st - (PHONE ? .6 : 1.2), h); });
} });
