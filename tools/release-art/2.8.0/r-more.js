// fold
// A line of the page, written by rows.py: change it there.
rowFilm({ title: "More peers for a slow download: at 0.6 MB/s it stays under its share, it looks for peers, and comes up to the line at 3 MB/s", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 7, T = [[GO + 1.4, 1.1], [GO + 2.3, 1.6], [GO + 3.4, 2.5], [GO + 4.6, 3]], BACK = 20.5, v = () => { let a = .6; for (const [q, b] of T) a = lerp(a, b, spring(t - q, 1.5, .8)); return lerp(a, .6, io(t, BACK, BACK + 1.1)); }, M = 4, y = PHONE ? RC + 10.6 : RC, x = RBX + RB * 3 / M, met = io(t, T[3][0] + .1, T[3][0] + .4) * (1 - io(t, BACK, BACK + .3));
  R({ n: "More peers for a slow download", nS: "More peers when slow", sub: "It looks for them by itself", sign: [[0, DOWN, C.fill], [GO, "user-search", C.text], [T[3][0] + .4, DOWN, C.fill]], pc: [["1 peer"], ...T.map(([q], i) => [q, [2, 3, 5, 6][i] + " peers"]), [BACK, "1 peer"]], right: [["↓ 0.6 MB/s"], ...T.map(([q, s]) => [q, `↓ ${s.toFixed(1)} MB/s`]), [BACK + .5, "↓ 0.6 MB/s"]] });
  rowBar(g, v() / M, 0, mix(mix(C.fill, C.dim, .45), C.fill, met)); g.fillStyle = mix(C.t2, C.acc, met); const h = 15 + 4 * thud(t, T[3][0] + .16, 0, .5); rr(g, x - .9, y - h / 2, 1.8, h, .9, g.fillStyle);
} });
