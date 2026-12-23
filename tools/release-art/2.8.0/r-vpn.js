// fold
// A line of the page, written by rows.py: change it there.
rowFilm({ title: "The right VPN on Linux: tun0 is another VPN now, seeding stops and asks, and goes on after a yes", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const ASK = 11, OK = 16.5, w = PHONE ? "another VPN?" : "tun0 is another VPN";
  R({ n: "The right VPN on Linux", sub: "It asks before it seeds through another", subS: "It asks about another one", sign: [[0, "shield-check", C.acc], [ASK, "shield-half", C.amber], [OK, "shield-check", C.acc]], right: [["↑ 6.1 MB/s"], [ASK, w], [OK, "↑ 1.8 MB/s"], [OK + 1.3, "↑ 4.4 MB/s"], [OK + 2.6, "↑ 6.1 MB/s"]], rc: s => s === w ? C.amber : C.text });
  const d = PHONE ? 6 : 9.375, y = PHONE ? RC + 10.6 : RC, run = Math.min(t, ASK) + Math.max(0, t - OK), v = d * 56 / (24 - OK + ASK), stop = io(t, ASK, ASK + .25) * (1 - io(t, OK, OK + .3)); clip(g, RBX, y - 3, RB, 6, 3, () => { for (let x = RBX - d + (run * v) % d; x < RBX + RB; x += d) rr(g, x, y - 1.5, d * .5, 3, 1.5, mix(C.fill, C.track, stop)); });
} });
