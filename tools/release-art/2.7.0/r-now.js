// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Answers at once: pausing, paused, starting, and it downloads again", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const P1 = 13, P2 = 14.6, S1 = 18, S2 = 19.4, run = t => Math.min(t, P1) + Math.max(0, t - S2), f = t => .12 + .7 * run(t) / (P1 + 24 - S2), back = into(t, 23.2, 23.6);
  R({ n: "Answers at once", sub: "Pause, start and check, also while a big list loads", subS: "Pause, start and check", sign: [[0, DOWN, C.fill], [P1, "hourglass", C.t2], [P2, "circle-pause", C.t2], [S1, "hourglass", C.t2], [S2, DOWN, C.fill]], pc: [["12%"], ...[2.4, 5, 7.6, 10.2, 12.6, 21].map(T => [T, Math.round(f(T) * 100) + "%"]), [23.3, "12%"]], right: [["↓ 9.8 MB/s"], [P1, "pausing…"], [P2, "paused"], [S1, "starting…"], [S2, "↓ 9.8 MB/s"]] }); rowBar(g, back < 1 ? f(t) : .12 * out(t, 23.6, 23.98), back < 1 ? back : 0, mix(C.fill, C.dim, io(t, P1, P1 + .2) * (1 - io(t, S2, S2 + .2))));
} });
