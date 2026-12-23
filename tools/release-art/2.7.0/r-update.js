// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Updates out of your way: the new version comes in the background and is there after a restart", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const A = 2, B = 9, Q = 13.5, N = 14.6, BACK = 22, f = t => seg(t, A, B) * .6 + smooth(seg(t, A, B)) * .4, turnK = io(t, Q, Q + 1);
  R({ n: "Updates out of your way", nS: "Updates, unnoticed", sub: "As you quit, start, or hide the window", subS: "As you quit or start", draw: (g, y) => turned(g, 10, y, turnK * TAU, 1, 1, () => icon(g, "refresh-cw", 0, 0, 16.5, mix(C.t2, C.acc, io(t, B, B + .3) * (1 - io(t, N + 1.5, N + 2.2))))), pc: [["2.6"], [N, "2.7"], [BACK, "2.6"]], right: [["comes by itself"], [B, "2.7 is ready"], [Q, "restarting…"], [N, "up to date"], [BACK, "comes by itself"]], rc: s => s[0] === "2" ? C.text : C.t2 }); rowBar(g, f(t), t > N ? into(t, N, N + .4) : 0, mix(C.fill, C.acc, io(t, B, B + .3)));
} });
