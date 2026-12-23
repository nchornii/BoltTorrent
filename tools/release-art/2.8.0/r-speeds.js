// fold
// A line of the page, written by rows.py: change it there.
rowFilm({ title: "Your own speeds in the menu: 40 MB/s takes its place between 20 and 50", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 10, BACK = 21, L = PHONE ? ["20", "50"] : ["10", "20", "50", "100"], at = PHONE ? 1 : 2, y = PHONE ? RC + 9.4 : RC, h = PHONE ? 12 : 21, n = L.length + 1, gap = PHONE ? 2.5 : 4, W = (RB - gap * (n - 1)) / n, k = spring(t - GO, 1.7, .74) * (1 - io(t, BACK, BACK + .35)), W0 = (RB - gap * (n - 2)) / (n - 1), w = lerp(W0, W, k), z = PHONE ? 8 : 11.5;
  R({ n: "Your own speeds in the menu", nS: "Your own speeds", sub: "Any value, for one torrent too", sign: [[0, "gauge", C.t2], [GO, "gauge", C.acc], [BACK, "gauge", C.t2]], right: [["MB/s"], [GO + .1, "40 MB/s"], [BACK, "MB/s"]], rc: s => s[0] === "4" ? C.text : C.t2 });
  const chip = (s, x, w, c, ink, yy) => { rr(g, x, yy - h / 2, w, h, h / 3, c); say(g, s, x + w / 2, yy + z * .36, z, ink, { al: "center", w: 600 }); }; let x = RBX; L.forEach((s, i) => { if (i === at) x += (W + gap) * k; const push = i >= at ? 1 : -1; chip(s, x + push * thud(t, GO + .16, Math.abs(i - at + .5) | 0, 1.1), w, C.track, C.t2, y); x += w + gap; });
  if (k > .02) { const d = (1 - Math.min(1, into(t, GO, GO + .26))) * -h * 1.3, X = RBX + at * (w + gap); g.save(); g.globalAlpha *= Math.min(1, k * 2.2); chip("40", X + W / 2 * (1 - k), W * k, C.acc, C.ink, y + d); g.restore(); }
} });
