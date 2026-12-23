"use strict";
// 6. Send it on. One lemon thing runs through it: the bar of the row, the button, the link, three copies of it, and at last the link alone.
//   0.00  the row falls into an empty list and lies down (0.66)
//   1.50  the pointer comes to the bar; the bar opens into the button "Copy the link". 2.10 press: "Copied"
//   2.60  ONE: the button runs out to the left over the row. What it runs over turns from the row into its link: the name goes to its place in the address, the rest is swallowed. 3.30 the link lies there. Still
//   3.90  TWO: three copies slide out from under it, 0.42 s apart, the farthest first, each to a friend's list, where nothing was yet; there each drains into the mark of a new row, and it begins to load
//   4.84  the upload in the sender's list climbs with each of them, digit by digit: 4.2, 14.6, 25.3, 36.1. The friends' bars fill in ticks, bar and figure at once, to 9.64, each ends with its sign; the upload comes down again
//  10.3   the three rows drop out, one after the other, and last of all the link: whoever gets it needs the program too (below stands Install)
{
  const G = PLAN.share, Y0 = PH ? 34 : 44, LAND = landT(Y0), OPEN = 1.52, COPY = 2.1, RUN = 2.6, RT = .66, ZF = PH ? 2.1 : 2.25, FG = PH ? 0 : 24, FWU = PH ? LW : (LW - 2 * FG) / 3, F = PH ? { w: FWU / ZF, h: 52, sx: 22, sy: 26, nx: 42, ny: 22, ny0: 30.8, bx: FWU / ZF - 12 - 84, by: 37, bw: 84, lx: 42, ly: 40.6, px: FWU / ZF - 12, py: 22.4 } : { w: FWU / ZF, h: 71, sx: 21, sy: 23, nx: 37, ny: 27.8, ny0: 27.8, bx: 13, by: 43.5, bw: FWU / ZF - 26, lx: 13, ly: 61, px: FWU / ZF - 13, py: 61 };
  const FH_ = F.h * ZF, LB = PH ? 52 : 78, FY = i => Y0 + RZ + LB + (PH ? i * (FH_ + 54) : 0) + 12, FX = i => LX + (PH ? 0 : i * (FWU + FG)), H = Math.round(FY(2) + FH_ + (PH ? 40 : 58)), WHO = ["Anna's computer", "Ben's computer", "Mia's computer"];
  // the shapes in the row, in the program's pixels: the bar, the button, the link
  const BARB = PH ? [RW - 12 - BW, 34, BW, 6, 3] : [RW - 12 - 92 - 13 - BW, 23, BW, 6, 3], BTN = PH ? [RW - 12 - 108, 3.5, 108, 29, 8] : [RW - 112 - 128, 10, 128, 32, 9], LNK = PH ? [7, 5, RW - 14, 27, 8] : [8, 8, RW - 8 - 97, 36, 10], P1 = "magnet:?dn=", P2 = PH ? "&xt=urn:btih:9f3c…" : "&xt=urn:btih:9f3c61d07ab8";
  let S = 0, NX1 = 0;   // the size at which the whole address fits into the link, and where the name begins in it
  const fit = g => { if (S) return; const all = z => wd(g, P1, z) + wd(g, W1, z, 600) + wd(g, "+", z, 600) + wd(g, W2_, z, 600) + wd(g, P2, z); S = (LNK[2] - 26) / all(10) * 10; NX1 = 12.5 + wd(g, P1, S); };
  const SEND = i => 3.9 + (2 - i) * .42, FLY = .6, THERE = i => SEND(i) + FLY, FROM_ = i => THERE(i) + .34, FULL = i => 8.8 + (2 - i) * .42, DROP = i => 10.3 + (2 - i) * .07, GO = goT(Y0 + LNK[1] * Z, H, G), VAL = [[0, 7, 24, 43, 61, 82, 100], [0, 5, 21, 38, 60, 79, 100], [0, 9, 26, 47, 66, 85, 100]], tickT = (i, k) => lerp(FROM_(i) - .1, FULL(i) - .1, k / 6), prog = (i, t) => VAL[i].reduce((a, v, k) => k ? a + (v - VAL[i][k - 1]) / 100 * io(t, tickT(i, k), tickT(i, k) + .42) : 0, 0), INK2 = "#151600", soft = "#5b6012";
  const SPEED = [["↑ 4.2 MB/s"], [FROM_(2), "↑ 14.6 MB/s"], [FROM_(1), "↑ 25.3 MB/s"], [FROM_(0), "↑ 36.1 MB/s"], [FULL(2), "↑ 25.3 MB/s"], [FULL(1), "↑ 14.6 MB/s"], [FULL(0), "↑ 4.2 MB/s"]], SUB = `sent 1.4 of ${SIZE} GB${PEER(3)}`;
  const pc = VAL.map((l, i) => l.map((v, k) => k ? [tickT(i, k), v + "%"] : [v + "%"])), gbs = [0, 1, 2].map(i => [[`${SIZE} GB`], [FULL(i), `downloaded · ${SIZE} GB`]]);
  // what stands in the link: the name between the two halves of the address. x: where the name begins, in pixels of the box; lead: its left edge for the text
  function address(g, x, base, sz, w, h, lead, tail, plus) { const z = sz / S, a = wd(g, P1, S) * z, n1 = wd(g, W1, 13.5, 600) * sz / 13.5, n2 = wd(g, W2_, 13.5, 600) * sz / 13.5, pw = wd(g, "+", 13.5, 600) * sz / 13.5, sp = wd(g, " ", 13.5, 600) * sz / 13.5; if (x > lead + 1) clip(g, lead, 0, x - lead, h, 0, () => say(g, P1, x - a, base, S * z, soft)); const nx = x + n1 + lerp(sp, pw, plus); if (tail > .01) clip(g, nx + n2 + .5, 0, Math.max(0, Math.min(w - nx - n2 - 2, wd(g, P2, S) * z * tail + 1)), h, 0, () => say(g, P2, nx + n2 + 1, base, S * z, soft)); return () => { say(g, W1, x, base, sz, INK2, { w: 600 }); if (plus > .02) turned(g, x + n1 + pw / 2, base - sz * .34, Math.PI / 2 * (1 - plus), plus, plus, () => say(g, "+", 0, sz * .34, sz, soft, { al: "center", w: 600 })); say(g, W2_, nx, base, sz, INK2, { w: 600 }); }; }
  // a shadow of a few thin sheets: it moves and changes, so it has to be cheap
  const sheets = (g, w, h, r, s, dy, a) => { if (a < .01) return; for (let i = 0; i < 4; i++) { const q = 1 - (i + .5) / 2; rr(g, -s * q, -s * q + dy, w + 2 * s * q, h + 2 * s * q, r + s * Math.max(q, -.4), `rgba(40,43,0,${a * [.2, .32, .4, .3][i]})`); } };
  // ---- the row and what becomes of it, 0,0 is the row's corner
  function thing(g, t) {
    const open = spring(t - OPEN, 2.5, .82) * (t < RUN ? 1 : 1), run = io(t, RUN, RUN + RT), o = clamp(open), p = presses([COPY], t), B = [0, 1, 2, 3, 4].map(i => lerp(lerp(BARB[i], BTN[i], i === 2 || i === 3 ? Math.max(0, open) : o), LNK[i], run)), [bx, by, bw, bh, br] = B, shutd = seg(t, RUN + .02, RUN + .2), ground_ = 1 - io(t, RUN + .3, RUN + RT + .1), lying = t > RUN + RT;
    // the row, as far as the button has not run over it
    if (!lying) { rr(g, 0, 0, RW, RH, 0, mix(C.list, C.hov, ground_)); const m = ground_; if (m > .02) rr(g, 0, 26 - 14 * m, 3, 28 * m, 1.5, LEMON); const edge = run > 0 ? bx : RW; clip(g, 3.5, 0, Math.max(0, edge - 3.5), RH, 0, () => { icon(g, UPL, 23, 26, 18, LEMON); nums(g, SUB, TX, 40.6, 12, C.t2, { w: 400 }); const nx = lerp(TX, bx + NX1 - 0, io(t, RUN + .26, RUN + RT)); say(g, NAME, nx, lerp(22, LNK[1] + LNK[3] / 2 + 4.6, io(t, RUN + .26, RUN + RT)), 13.5, C.text, { w: 600 }); }); }
    // the speed keeps its place; on a phone it leaves for the button and comes again under it
    if (!PH) fig(g, SPEED, t, RW - 12, 30.4, 12.6, C.text, { al: "right" });
    else { const a = into(t, OPEN - .16, OPEN - .03), b = out(t, OPEN + .14, OPEN + .4); if (a < 1) say(g, SPEED[0][0], RW - 12, 22.4 - 9 * a, 12.6, C.text, { al: "right", a: 1 - a }); else if (b > 0) { g.save(); g.globalAlpha *= b; fig(g, SPEED, t, RW - 12, 46.6 + 7 * (1 - b), 12.6, C.text, { al: "right" }); g.restore(); } }
    const tr = o < .98 ? mix(C.line2, LEMON, seg(o, .1, .7)) : LEMON; turned(g, bx + bw / 2, by + bh / 2, 0, 1 - .05 * p, 1 - .05 * p, () => { g.translate(-bx - bw / 2, -by - bh / 2); if (t > RUN) { const air = io(t, RUN + .2, RUN + RT); shade(g, bx, by, bw, bh, br, "0,0,0", .6 * air, 9, 3, Z); }
      rr(g, bx, by, bw, bh, br, tr); if (o < .7) clip(g, bx, by, bw * lerp(.74, 1, seg(o, 0, .6)), bh, br, () => { g.fillStyle = LEMON; g.fillRect(bx, by, bw, bh); });
      clip(g, bx, by, bw, bh, br, () => { const cx = BTN[0] + BTN[2] / 2, cy = BTN[1] + BTN[3] / 2, a = io(t, OPEN + .06, OPEN + .24), c1 = into(t, COPY + .03, COPY + .15), c2 = out(t, COPY + .15, COPY + .36), c3 = into(t, RUN - .02, RUN + .12);
        if (a > 0 && c1 < 1) { g.save(); g.globalAlpha *= a * (1 - c1); g.translate(cx, cy - 15 * c1 + 6 * (1 - a)); if (!PH) icon(g, "copy", -43, 0, 14.5, INK2, { lw: 2.2 }); say(g, "Copy the link", PH ? 0 : 10, 4.7, PH ? 12.6 : 13, INK2, { w: 600, al: "center" }); g.restore(); }
        if (c2 > 0 && c3 < 1) { g.save(); g.globalAlpha *= c2 * (1 - c3); g.translate(cx, cy + 15 * (1 - c2) - 15 * c3); icon(g, "check", -26, 0, 15, INK2, { lw: 2.8 }); say(g, "Copied", 9, 4.7, 13, INK2, { w: 600, al: "center" }); g.restore(); }
        if (t > RUN) at(g, by, () => { g.save(); g.translate(bx, 0); link(g, t, bx, bw, bh); g.restore(); }); });
    });
  }
  // the address in the running button: the name is where it was in the row until the edge has passed it, then it goes to its place
  function link(g, t, bx, bw, bh) { const k = io(t, RUN + .26, RUN + RT), x = lerp(TX - bx, NX1, k), base = lerp(22 - LNK[1], bh / 2 + 4.6, k), tail = io(t, RUN + .1, RUN + .46); address(g, x, base, lerp(13.5, S, k), bw, bh, 12, tail, io(t, RUN + .4, RUN + RT))(); }
  // ---- a copy on its way. q: 0 lies under the link, 1 is in the friend's list. Boxes in units
  const A0 = [LX + LNK[0] * Z, Y0 + LNK[1] * Z, LNK[2] * Z, LNK[3] * Z, LNK[4] * Z], CHIP = PH ? [6, 11, F.w - 12, 30, 9] : [6, 20.5, F.w - 12, 30, 9], NY = CHIP[1] + CHIP[3] / 2 + 4.7, A1 = i => [FX(i) + CHIP[0] * ZF, FY(i) + CHIP[1] * ZF, CHIP[2] * ZF, CHIP[3] * ZF, CHIP[4] * ZF];
  function copy(g, i, t) {
    const s = seg(t, SEND(i), THERE(i)); if (s <= 0 || s >= 1) return; const qy = smooth(Math.pow(s, .92)), qx = smooth(Math.pow(s, 1.15)), a = A0, b = A1(i), w = lerp(a[2], b[2], smooth(s * 1.12)), x = lerp(a[0], b[0], qx), y = lerp(a[1], b[1], qy), h = lerp(a[3], b[3], qy), z = lerp(Z, ZF, qy), air = Math.sin(Math.PI * s); inZ(g, x, y, z, () => { sheets(g, w / z, h / z, 9.5, 9, 4, .8 * air); rr(g, 0, 0, w / z, h / z, 9.5, LEMON, { line: mix(INK2, LEMON, seg(qy, .86, .99)), lw: 1.3 }); clip(g, 1, 0, w / z - 2, h / z, 9, () => inside(g, qy, w / z, h / z)); });
  }
  function inside(g, q, w, h) { const x = lerp(NX1, F.nx - CHIP[0], q), sz = lerp(S, 13.5, q), k = seg(q, .5, .95), e = lerp(12, F.nx - CHIP[0], io(q, .1, .75)); address(g, x, h / 2 + 4.7, sz, w, h, e, 1 - seg(q, .05, .6), 1)(); if (k > .02) turned(g, F.sx - CHIP[0], h / 2, 0, k, k, () => icon(g, "link", 0, 0, 15, INK2, { lw: 2.3 })); }
  const words2 = (g, l, t, x, y) => { const q = t - l[1][0]; q < 0 || q > .5 ? nums(g, q < 0 ? l[0][0] : l[1][1], x, y, 12, C.t2, { w: 400 }) : fig(g, l, t, x, y, 12, C.t2, { w: 400 }); };
  // ---- a friend's list: empty, then the link drains into a row
  function friend(g, i, t) {
    const T = THERE(i), here = t >= T && t < DROP(i) + .5, d = io(t, T + .06, T + .44), run = io(t, FROM_(i) - .12, FROM_(i) + .2), p = prog(i, t), press_ = thud(t, T, 0, 1.6);
    icon(g, "monitor", FX(i) + (PH ? 15 : 17), FY(i) - (PH ? 23 : 27), PH ? 28 : 32, INK2, { lw: 2.1 }); say(g, WHO[i], FX(i) + (PH ? 40 : 46), FY(i) - (PH ? 13.5 : 16), PH ? 27 : 31, INK2, { w: 600 });
    inZ(g, FX(i), FY(i) + press_ * ZF, ZF, () => { shade(g, 0, 0, F.w, F.h, 13, "40,43,0", .42, 12, 5, ZF); rr(g, 0, 0, F.w, F.h, 13, C.list); say(g, "No torrents yet", F.w / 2, F.h / 2 + 4.4, 12.6, C.t3, { al: "center" }); rr(g, .5, .5, F.w - 1, F.h - 1, 12.5, null, { line: C.line, lw: 1 }); });
    if (!here) return; const fall = into(t, DROP(i), DROP(i) + .44) * (H - FY(i) + 40), lift = io(t, DROP(i) - .16, DROP(i) + .06), edge = lerp(CHIP[0] + CHIP[2], 3, d);
    inZ(g, FX(i), FY(i) + fall + press_ * ZF, ZF, () => { const s = 1 + .012 * lift; g.translate(F.w / 2, F.h / 2); g.scale(s, s); g.translate(-F.w / 2, -F.h / 2); sheets(g, F.w, F.h, 13, 10, 5, .8 * lift); rr(g, 0, 0, F.w, F.h, 13, mix(C.list, C.hov, io(t, T, T + .24))); rr(g, .5, .5, F.w - 1, F.h - 1, 12.5, null, { line: mix(C.line, C.line2, lift), lw: 1 });
      // where the lemon has gone, the row is
      const ny = lerp(NY, F.ny, io(t, T + .16, T + .5)), sy = lerp(CHIP[1] + CHIP[3] / 2, F.sy, io(t, T + .16, T + .5)); clip(g, edge, 0, F.w - edge, F.h, 0, () => { say(g, NAME, F.nx, ny, 13.5, C.text, { w: 600 }); sign(g, [[0, DOWN, LEMON], [FULL(i), DONE, LEMON]], t, F.sx, sy, 17); });
      if (run > 0) { const w = F.bw * run; rr(g, F.bx, F.by - 3, w, 6, 3, C.track); if (p > .002) clip(g, F.bx, F.by - 3, w, 6, 3, () => { g.fillStyle = LEMON; g.fillRect(F.bx, F.by - 3, F.bw * p, 6); }); const up = 8 * (1 - run); g.save(); g.globalAlpha *= run; g.translate(0, up); words2(g, gbs[i], t, F.lx, F.ly); fig(g, pc[i], t, F.px, F.py, 12.6, C.text, { al: "right" }); g.restore(); }
      // the link, draining into the mark
      const m = smooth(seg(d, .55, 1)), x0 = lerp(CHIP[0], 0, smooth(d * 2)), y0 = lerp(CHIP[1], F.sy - 13, m), h = lerp(CHIP[3], 26, m); rr(g, x0, y0, Math.max(3, edge - x0), h, lerp(9.5, 1.5, m), LEMON); if (d < .98) clip(g, x0, CHIP[1], Math.max(0, edge - x0), CHIP[3], 9, () => { g.translate(CHIP[0], CHIP[1]); inside(g, 1, CHIP[2], CHIP[3] + 2 * (ny - NY)); });
    });
  }
  film({ title: "The torrent comes in once more. A press on Copy the link: the button runs over the row and turns it into its magnet link. Three copies of the link go to three friends, each becomes a row that downloads, and the sender's upload climbs. At last the link itself falls out of the picture.", w: FW, h: H, dur: P, from: FROM, calm: 6.6, draw(g, t) { fit(g); ground(g, H, () => {
    for (const i of [0, 1, 2]) if (t < THERE(i) || t >= DROP(i) + .5) friend(g, i, t); for (const i of [0, 1, 2]) if (t >= THERE(i) && t < DROP(i) + .5) friend(g, i, t);
    const gone = t > GO - .02;
    list(g, Y0, RH, () => { if (t > LAND && !gone) thing(g, t); else if (gone) fig(g, SPEED.concat([[GO, " "]]), t, RW - 12, PH ? 46.6 : 30.4, 12.6, C.text, { al: "right" }); });
    // the row on its way in; it is the list's own from the moment it lies
    if (t < LAND + .001) traveller(g, landing(t, Y0), airIn(t, Y0), { t, bed: [Y0, RZ], dark: t > .4, f: .74, tr: C.line2, sub: SUB, says: "↑ 4.2 MB/s", sg: [[0, UPL, LEMON]] });
    for (const i of [2, 1, 0]) copy(g, i, t);
    // the link over its copies, and its own way out
    if (t > RUN + RT) { const y = t < GO - .3 ? A0[1] : going(t, A0[1], H, G), air = airOut(t, A0[1], H, G); if (y < H) inZ(g, A0[0], y, Z, () => { shade(g, 0, 0, LNK[2], LNK[3], LNK[4], air > .5 ? "40,43,0" : "0,0,0", .6, 9 + 5 * air, 3 + 4 * air); rr(g, 0, 0, LNK[2], LNK[3], LNK[4], LEMON, air > .02 ? { line: mix(LEMON, INK2, air), lw: 1.3 } : {}); address(g, NX1, LNK[3] / 2 + 4.6, S, LNK[2], LNK[3], 12, 1, 1)(); }); }
    const ex = LX + (BTN[0] + BTN[2] * (PH ? .94 : .9)) * Z, ey = Y0 + (BTN[1] + BTN[3] * (PH ? .1 : .7)) * Z; ptr(g, t, [[0, FW + 40, Y0 + RZ + (PH ? 60 : 24)], [OPEN + .14, ex - (PH ? 14 : 6), ey + (PH ? 6 : 10), PH ? .62 : .5, -.08], [COPY - .12, ex, ey, .3, 0], [RUN + .62, ex + (PH ? 60 : 150), -120, .62, -.12]], { s: PH ? 2.3 : 2.8, press: [COPY], show: t => t > .8 && t < RUN + .7 });
  }); } });
}
