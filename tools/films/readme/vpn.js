"use strict";
// 5. Seeding only through a VPN. No pointer: it all happens by itself.
//   0.00  the row falls in over Arch Linux and lies down (0.68); 0.80 it begins to give: pieces walk down out of it, column after column, through the adapter and out below
//   4.00  the adapter is pulled out of its socket. In the same frame the gate over it is shut: what is in the air falls onto it and lies there, what had passed runs out below, nothing more comes
//   4.04  the row answers: its digits turn to 0.0, "waiting for adapter", grey. By 4.6 all is still. Arch Linux goes on
//   6.75  the adapter comes back, slows, a breath before the socket, 7.70 CLICK: it snaps in, its light comes on. The knock runs from the socket to the right: what lay on the gate jumps, column after column,
//         the gate is gone when it comes down, so it falls through; behind it the row goes on by itself
//  10.9   the row falls through the adapter, which gives way for a moment, and out below
{
  const G = PLAN.vpn, Y0 = PH ? 34 : 44, TOP = Y0 + RZ, YB = Y0 + 2 * RZ, YA = YB + (PH ? 108 : 122), AH = 46, CX = PH ? LX + 26 : LX, CW = FW - CX - LX, CZ = AH * Z, YC = YA + CZ, H = Math.round(YC + (PH ? 92 : 104)), LAND = landT(TOP), GO = goT(TOP, H, G);
  const LOST = 4, BACK = 7.7, BEGIN = LAND + .1, END = GO - .02, NL = PH ? 6 : 10, SQ = PH ? 25 : 30, STEP = PH ? 70 : 82, U = PH ? 330 : 390, WAVE = PH ? .05 : .036, GATE = 10;
  const lane = i => LX + LW * (i + .5) / NL, w = i => WAVE * (i + .5), S1 = i => BEGIN + w(i), S2 = i => BACK + .02 + w(i), LEN = H - YB + 2 * SQ;
  // one lane is one dashed line: M pieces that march down it, none before and none after them
  function march(g, i, t, S, till) { const M = Math.ceil((till - S) * U / STEP), per = M * STEP + LEN + STEP; if (t < S) return; const d = []; for (let n = 0; n < M; n++) d.push(SQ, STEP - SQ); d[d.length - 1] += LEN + STEP; g.setLineDash(d); g.lineDashOffset = (M - 1) * STEP - U * (t - S) + per; g.beginPath(); g.moveTo(lane(i), YB - SQ); g.lineTo(lane(i), H + SQ); g.stroke(); g.setLineDash([]); }
  // where every piece is at the moment the adapter goes: caught over the gate, or already out below it
  const CAUGHT = [], FREE = []; for (let i = 0; i < NL; i++) { let r = 0; for (let n = 0; n < 60; n++) { const y = YB - SQ + U * (LOST - S1(i)) - n * STEP; if (y <= YB - SQ) break; if (y > YC - SQ && y < H) FREE.push({ i, y }); else if (y + SQ < YA + 4) CAUGHT.push({ i, y, rest: YA - GATE - SQ * (r + 1) - 5 * r, r: r++ }); } }
  const lie = (p, t) => { const q = t - LOST, y = p.y + U * q + 1500 * q * q, tc = (-U + Math.sqrt(U * U + 6000 * (p.rest - p.y))) / 3000; return q < tc ? y : p.rest - 9 * Math.exp(-13 * (q - tc)) * Math.abs(Math.sin(19 * (q - tc))); }, letGo = (p, t) => { const q = t - S2(p.i), v = lerp(480, 300, p.i / NL), a = 1750, T = .36; return q <= 0 ? p.rest : p.rest + (q < T ? a * q * q - v * q : a * T * T - v * T + (2 * a * T - v) * (q - T)); };   // up from the knock, down through the open gate
  // the plug: a jerk out of the socket, then away; back again: slower and slower, a breath before the socket, then it snaps in and is thrown back a hair
  const FAR = CW + 140, NEAR = PH ? 60 : 96, plug = t => t < 6 ? 26 * out(t, LOST - .03, LOST + .07) + (FAR - 26) * Math.pow(seg(t, LOST + .06, LOST + .52), 2.3) : t < BACK - .1 ? lerp(FAR, NEAR + 5, eo(seg(t, BACK - .95, BACK - .2))) - 5 * seg(t, BACK - .4, BACK - .1) : t < BACK ? NEAR * (1 - Math.pow(seg(t, BACK - .1, BACK), 2.2)) : 12 * Math.exp(-13 * (t - BACK)) * Math.abs(Math.sin(20 * (t - BACK)));
  const PASS0 = 2; let tHit = GO; while (going(tHit, TOP, H, G) + RZ < YA + PASS0) tHit += .005; let tOver = 0; while (landing(tOver, TOP) < Y0) tOver += .005;
  const DL = t => .3 + .34 * (((t - tOver + P) % P) / P), sent = t => .16 + .58 / (LOST - BEGIN + GO - .5 - BACK) * (Math.max(0, Math.min(t, LOST) - BEGIN) + Math.max(0, Math.min(t, GO - .5) - BACK)), gives = t => `sent ${gb(sent(t))} of ${SIZE} GB${PEER(3)}`;
  const SUB = [...follow(gives, BEGIN, LOST - .3, .5), [LOST + .05, "waiting for adapter"], ...follow(gives, BACK + .14, GO - .5, .5).map((r, i) => i ? r : [BACK + .14, r[0]])];
  film({ title: "The torrent seeds through the VPN: its pieces go down through the adapter TorrentVPN. The adapter is pulled out: in the same moment nothing leaves any more, the row waits, and the download over it goes on. The adapter clicks back in and the seeding goes on by itself.", w: FW, h: H, dur: P, from: FROM, calm: 2.6, draw(g, t) { ground(g, H, () => {
    const ts = still(t), dark = io(t, LOST + .02, LOST + .2) - io(t, BACK + .06, BACK + .26), y = t < GO - .3 ? landing(t, TOP) : going(t, TOP, H, G), foot = y + RZ, ax = plug(t), away = ax > .5 && t > LOST - .05 && t < BACK;
    // the pieces. Under a falling row there are none left over it
    g.strokeStyle = INK; g.lineWidth = SQ; if (t < LOST) for (let i = 0; i < NL; i++) march(g, i, t, S1(i), LOST);
    if (t >= LOST && t < BACK + 1.2) { g.fillStyle = INK; for (const p of CAUGHT) { const py = t < BACK ? lie(p, t) : letGo(p, t); if (py < H) at(g, py, () => g.fillRect(lane(p.i) - SQ / 2, 0, SQ, SQ)); } for (const p of FREE) { const q = t - LOST, py = p.y + U * q + 700 * q * q; if (py < H) at(g, py, () => g.fillRect(lane(p.i) - SQ / 2, 0, SQ, SQ)); } }
    if (t >= BACK) clip(g, 0, t > GO ? Math.max(YB - SQ, foot - 30) : YB - SQ, FW, H, 0, () => { g.strokeStyle = INK; g.lineWidth = SQ; for (let i = 0; i < NL; i++) march(g, i, t, S2(i) + .3, END); });
    // its place, empty
    if (away) { g.save(); g.setLineDash([13, 11]); rr(g, CX + 2, YA + 2, CW - 4, CZ - 4, 13 * Z, null, { line: INK, lw: 3.2 }); g.restore(); inZ(g, CX, YA, Z, () => { icon(g, "unplug", 23, AH / 2, 18, INK, { lw: 2.1 }); say(g, "TorrentVPN · not found", TX, AH / 2 + 4.8, 13.5, INK, { w: 600 }); if (!PH) say(g, "nothing leaves around the VPN", CW / Z - 14, AH / 2 + 4.6, 12.6, INK, { al: "right" }); }); }
    // the list
    list(g, Y0, 2 * RH, () => { line(g, RW, { t, n: "Arch Linux", sub: `${(1.3 * DL(ts)).toFixed(1)} of 1.3 GB${PEER(22)}`, f: DL(t), says: [["↓ 38.4 MB/s"], [2.6, "↓ 38.9 MB/s"], [5.7, "↓ 38.4 MB/s"]], sg: [[0, DOWN, C.fill]] }); rule(g, RH); });
    traveller(g, y, Math.max(airIn(t, TOP), airOut(t, TOP, H, G)), { t, bed: [Y0, 2 * RZ], dark: t > .4 && t < GO + .1, squash: thud(t, LAND, 0, .5), f: sent(t), tr: C.line2, fc: mix(LEMON, C.dim, dark), sub: SUB, says: [["↑ 4.2 MB/s"], [LOST + .03, "↑ 0.0 MB/s"], [BACK + .12, "↑ 4.2 MB/s"]], sg: [[0, UPL, LEMON], [LOST + .02, "unplug", C.t2], [BACK + .1, UPL, LEMON]], dim: dark * .7 });
    // the adapter in its socket. The row goes through it: it stands in front
    const my = YA + CZ / 2, sw = CX - (PH ? 16 : 20), dip = 11 * Math.sin(Math.PI * seg(t, tHit, tHit + .26)); at(g, 0, () => { const jolt = (T, a) => t < T ? 0 : a * Math.exp(-14 * (t - T)) * Math.sin(38 * (t - T)); g.translate(jolt(LOST - .02, 7) - jolt(BACK, 11), 0); rr(g, -20, my - 13 * Z, sw + 20, 26 * Z, 3.4 * Z, INK); for (const s of [-1, 1]) rr(g, sw - 9, my + s * 5.4 * Z - 2.1 * Z, 10, 4.2 * Z, 1, "#5d5e10"); });
    if (ax < FAR - 1) inZ(g, CX + ax, YA + dip, Z, () => {
      const cw = CW / Z, lit = t < 6 ? (t < LOST ? 1 : 0) : spring(t - BACK, 3, .5), up = clamp(ax / 60); for (const s of [-1, 1]) rr(g, -8, AH / 2 + s * 5.4 - 1.7, 12, 3.4, .8, "#6d6e76"); shade(g, 0, 0, cw, AH, 13, "40,43,0", .42 + .12 * up, 12 + 5 * up, 5 + 3 * up); rr(g, 0, 0, cw, AH, 13, C.win); rr(g, .5, .5, cw - 1, AH - 1, 12.5, null, { line: C.edge, lw: 1 });
      icon(g, "cable", 23, AH / 2, 18, mix(C.t2, C.acc, lit), { lw: 2 }); say(g, "TorrentVPN", TX, AH / 2 + 4.8, 13.5, C.text, { w: 600 }); if (!PH) nums(g, "10.8.0.6", TX + 86, AH / 2 + 4.6, 12.6, C.t2);
      const s = PH ? "Up" : "Up · kill switch on", k = Math.max(0, lit), sx = cw - 14 - wd(g, s, 12.6); if (k > .02) turned(g, sx - 11.5, AH / 2, 0, k, k, () => rr(g, -3.5, -3.5, 7, 7, 3.5, C.acc)); fig(g, [[s], [LOST + .02, "not connected"], [BACK + .02, s]], t, cw - 14, AH / 2 + 4.6, 12.6, v => v === s ? C.text : C.t2, { al: "right" });
    });
    // the gate over the adapter
    if (t >= LOST && t < BACK + .5) { const a = lerp(CX, CX + CW, seg(t, BACK + .05, BACK + .05 + WAVE * NL)), b = lerp(CX, CX + CW, io(t, LOST - .02, LOST + .1)); if (b - a > 1) rr(g, a, YA - GATE, b - a, GATE, GATE / 2, INK); }
  }); } });
}
