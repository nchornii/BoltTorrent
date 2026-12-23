// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Ask in your own words: at night leads to Speed, bigger text to Appearance, port closed to Network", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const Q = [["“at night”", "Speed"], ["“bigger text”", "Appearance"], ["“port closed”", "Network"]], T = [1, 9, 17], list = j => [[Q[2][j]], ...T.map((q, i) => [q + j * .7, Q[i][j]])];
  R({ n: "Ask in your own words", nS: "Ask in your words", sub: list(0), sign: [[0, "search", C.t2]], right: list(1), rc: () => C.text });
  if (!PHONE) T.forEach(q => { const k = io(t, q + .3, q + .75), e = io(t, q + .55, q + 1.05); if (k > 0 && e < 1) { const a = 33 + wd(g, "“port closed”", 12, 400) + 12, b = UR - 92; g.fillStyle = C.acc; g.fillRect(lerp(a, b, e), RC + 9.6, (b - a) * Math.max(0, k - e), 1.6); } });
} });
