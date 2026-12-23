"use strict";
// It need not wait. Beats (seconds of the round; cause -> answer -> settle):
//  0.00 the torrent comes in over the upper edge; 0.30 the list opens a place under its third row, before it is there; 0.84 it lies, last in line, the rows over it feel it
//  0.95 "↓ 31.2 MB/s" gives way to "3rd in line", the sign is a clock, the bar grey                                                      1.30 still
//  1.55 the pointer comes from below, 2.30 it takes the row between bar and words; 2.42 the row hangs from it, the long side lower
//  2.62 up over three rows: each lets it pass and takes a place more, its own place counts 3, 2, 1 in the hand                         3.80 on top
//  3.92 let go: it lies, the list feels it; it starts, but creeps: 0.9 MB/s                                                               4.40 still
//  4.90 the reason opens under it, the rows below give way one after another; it is read for two seconds
//  7.05 Full speed is pressed. 7.11 the button leaves its plate, shrinks and flies into the bar from the right, to its left end (7.79), is squeezed there, and lets go (7.91):
//       the bar leaps, the row is kicked, the speed climbs 6.4, 17.9, 31.2; the empty plate closes under the rows                          8.70 it runs
// 10.80 it is lifted out and falls on with 1.3 GB; the others close up, the first one runs again
{
  const G = PLAN.queue, Y0 = 44, H = Math.round(Y0 * 2 + 4 * RZ), LAST = Y0 + 3 * RZ, F0 = .22, F1 = .69, LAND = landT(LAST), GO = goT(Y0, H, G), GRAB = 2.3, UP = 2.62, TOP = 3.8, DROP = 3.92, WHY = 4.9, HELP = 7.05, OFF = HELP + .06, HIT = OFF + .68, REL = HIT + .12, SHUT = REL + .22;
  const carry = t => { const x = seg(t, UP, TOP); return smooth(1 - Math.pow(1 - x, 1.25)); }, cross = [0, 1, 2].map(i => { let t = UP; while (carry(t) < (2.5 - i) / 3) t += 1 / 240; return t; });
  // the rows of the others: each lets it pass, makes room for the reason, closes up after it, and closes up when it is gone
  const slot = (i, t) => i + give(t, cross[i] - .04, 0, 2.3, .8) + give(t, WHY, i, 1.9, .9) - give(t, SHUT, i, 1.9, .92) - give(t, GO + .3, i, 1.7, .9), push = (i, t) => thud(t, LAND - .03, 2 - i, -2) + thud(t, DROP + .06, i, 2.6) + thud(t, HIT, i, 1.6), tall = t => 3 + give(t, .3, 0, 1.9, .82) - give(t, GO + .42, 0, 1.6, .95);
  const L3 = [{ n: "Big Buck Bunny", sub: "2.1 of 3.4 GB · 18 peers", f: .62, says: [["1st in line"], [GO + .46, "↓ 9.8 MB/s"]], sg: [[0, DOWN, C.fill], [DROP + .04, WAIT], [GO + .46, DOWN, C.fill]] }, { n: "Cosmos Laundromat", sub: "5.2 GB, not started yet", f: 0, says: [["1st in line"], [cross[1], "2nd in line"], [GO + .52, "1st in line"]], sg: [[0, WAIT]] }, { n: "Nature sounds", sub: "922 MB, not started yet", f: 0, says: [["2nd in line"], [cross[2], "3rd in line"], [GO + .58, "2nd in line"]], sg: [[0, WAIT]] }];
  const prog = t => t < DROP ? F0 : t < REL ? F0 + .004 * (t - DROP) : F0 + .012 + (F1 - F0 - .012) * (.36 * out(t, REL, REL + .42) + .64 * seg(t, REL + .15, GO - .1)), BX = PH ? RW - 12 - BW : RW - 12 - 92 - 13 - BW, BY = PH ? 37 : 26, SUB = follow(t => part(prog(t)), REL - .4, GO + .1, .42);
  // the hand holds it right of its middle, so the long side hangs; how much it lags is what it was moved in the last third of a second
  const PXs = PH ? 180 : 367, PX = LX + PXs * Z, PY = 31 * Z, rowY = t => t < LAND ? landing(t, LAST) : t < GO ? lerp(LAST, Y0, carry(t)) : going(t, Y0, H, G), rowX = t => Math.sin(Math.PI * carry(t)) * (PH ? 7 : 30), held = t => io(t, GRAB + .06, GRAB + .34) * (1 - io(t, DROP - .02, DROP + .12)), lean = t => { let s = 0; for (let i = 1; i <= 20; i++) { const q = (i - .5) / 60; s += (rowY(t - (i - 1) / 60) - rowY(t - i / 60)) * Math.exp(-7 * q) * Math.cos(9 * q); } return clamp(s * .00016 * held(t) - .012 * held(t), -.05, .03); };
  const kick = t => { const q = t - HIT; return q <= 0 ? 0 : -17 * Math.exp(-9.5 * q) * Math.cos(21 * q) * io(q, 0, .035); };
  film({ title: "The torrent lands last in line. The pointer takes it by its row and carries it over the three others to the front. It starts, but only at 0.9 MB/s, and the line under it says why: Quiet mode is on, 1 MB/s for all downloads together. A press on Full speed: the button shrinks into the bar and pushes it, the speed climbs to 31.2 MB/s, and the torrent falls on to the next picture.", w: FW, h: H, dur: P, from: FROM, calm: 6.6, draw(g, t) { ground(g, H, () => {
    const y = rowY(t), up = Math.max(airIn(t, LAST), held(t), airOut(t, Y0, H, G)), k = t - DROP, open = give(t, WHY, 0, 1.9, .9) - give(t, SHUT, 0, 1.9, .92), f = prog(t), lit = t >= HIT;
    list(g, Y0, tall(t) * RH, () => { if (open > .01) why(g, t); [2, 1, 0].forEach(i => at(g, slot(i, t) * RH + push(i, t), () => { const r = i || t > .15 && t < DROP + .04 ? L3[i] : { ...L3[0], says: t < 1 ? "↓ 0.9 MB/s" : [["↓ 0.9 MB/s"], [DROP + .04, "1st in line"]] }; line(g, RW, { t, ...(i ? L3[i] : first(t)) }); rule(g, RH); })); });
    traveller(g, y, up, { t, bed: [Y0, tall(t) * RZ], rule: 1, dark: t > .35 && t < GO + .55, dx: rowX(t) + kick(t), tilt: lean(t), pivot: [PX, y + PY], squash: k > 0 ? Math.exp(-9 * k) * Math.sin(k * 22) * 1.3 : 0, f, fc: lit ? LEMON : mix(LEMON, C.dim, io(t, LAND, LAND + .3)), sub: SUB,
      says: [["↓ 31.2 MB/s"], [LAND + .1, "3rd in line"], [cross[2] + .03, "2nd in line"], [cross[1] + .03, "1st in line"], [DROP + .14, "↓ 0.9 MB/s"], [REL - .08, "↓ 6.4 MB/s"], [REL + .3, "↓ 17.9 MB/s"], [REL + .68, "↓ 31.2 MB/s"]], sg: [[0, DOWN, LEMON], [LAND + .08, WAIT, C.t2], [DROP + .12, DOWN, C.fill], [HIT + .02, DOWN, LEMON]], over: g => bulge(g, t, f) });
    slug(g, t);
    // the pointer
    const S0 = [[1.55, PX + 190, H + 90], [GRAB, PX, LAST + PY, .75, .1]], S1 = [[DROP, PX, Y0 + PY], [DROP + .85, LX + (PH ? 184 : 228) * Z, Y0 + 2 * RZ + 34 * Z, .7, -.12], [HELP - .1, LX + (RW - 23) * Z, Y0 + RZ + 28 * Z, .62, .1], [HELP + .95, FW + 60, Y0 + 2.2 * RZ, .6, -.12]];
    ptr(g, t, null, { s: Z, at: q => q < GRAB ? path2(S0, q) : q < DROP ? [PX + rowX(q), rowY(q) + PY] : path2(S1, q), press: [[GRAB + .02, DROP], HELP], show: q => q > 1.5 && q < HELP + 1 });
  }); } });
  function first(t) { const r = L3[0]; return { ...r, says: t < .15 ? "↓ 9.8 MB/s" : t < DROP + .8 ? [["↓ 0.9 MB/s"], [DROP + .04, "1st in line"]] : r.says, sg: r.sg }; }
  // the reason as the program has it: a plate with its sign, the sentence and the button that helps; the rows below lie over it until they give way
  function why(g, t) { at(g, RH, () => { g.fillStyle = C.hov; g.fillRect(0, 0, RW, RH); rr(g, 8, 1, RW - 16, 44, 10, C.up); rr(g, 8.5, 1.5, RW - 17, 43, 9.5, null, { line: C.line2, lw: 1 }); icon(g, "gauge", 23, 23, 17, C.text, { lw: 1.9 }); say(g, "Quiet mode is on: 1 MB/s", TX, 19.6, 12.8, C.text, { w: 600 }); say(g, "for all downloads together", TX, 36.4, 12, C.t2, { w: 400 }); }); if (t < OFF) inZ(g, 0, 0, 1, () => plug(g, t, RW - 12 - 47, RH + 23, 92, 30, 9)); }
  function plug(g, t, x, y, w, h, r) { const p = press(t, HELP), hot = io(t, HELP - .4, HELP - .2) * (1 - io(t, OFF + .2, HIT)), s = 1 - .07 * p, z = h / 30; turned(g, x, y, 0, s, s, () => clip(g, -w / 2, -h / 2, w, h, r, () => { g.fillStyle = mix(LEMON, "#f3fb7a", hot * .6); g.fillRect(-w / 2, -h / 2, w, h); if (h > 10 && t < HIT) turned(g, 0, 0, 0, z, z, () => say(g, "Full speed", 0, 4.7, 13, C.ink, { w: 600, al: "center" })); })); }
  // the button in flight, on a curve; long while it is quick, short and high when the end of the bar stops it
  function slug(g, t) {
    if (t < OFF || t >= REL) return; const x = seg(t, OFF, HIT), p = .25 * x + .75 * Math.pow(x, 2.3), A = [RW - 59, RH + 23], B = [BX + BW + 34, BY - 1], E = [BX + 13, BY], q = 1 - p, sm = smooth(clamp(x * 1.5)), sq = out(t, HIT, HIT + .09), w = lerp(lerp(92, 26, sm) + 9 * io(t, HIT - .3, HIT), 12, sq), h = lerp(lerp(30, 6, sm), 12, sq), cx = q * q * A[0] + 2 * p * q * B[0] + p * p * E[0], cy = q * q * A[1] + 2 * p * q * B[1] + p * p * E[1];
    inZ(g, LX + kick(t), Y0, Z, () => plug(g, t, sq > 0 ? BX + w / 2 : Math.max(cx, BX + w / 2), cy, w, h, Math.min(9, h / 2)));
  }
  // the bar after the push: high for a moment, a wave of it runs to the front
  function bulge(g, t, f) { const q = t - REL; if (q < 0 || q > .55) return; const h = 6 + 5 * Math.exp(-6.5 * q) * Math.abs(Math.cos(12 * q)); rr(g, BX, BY - h / 2, BW * f, h, h / 2, LEMON); }
}
