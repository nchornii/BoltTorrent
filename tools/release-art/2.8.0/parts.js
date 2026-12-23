// story
// Only the files you chose. A torrent is one long row of pieces cut into eight files: they stand side by side like books, and a piece at a border stands in two of them. Three are ticked and fill up, and a sliver of each
// neighbour has to come too: the folder then holds eight files, five of them ghosts that show 4.4 GB and weigh 11 MB. The move: the ghosts collapse to what they weigh, topple into a folder of their own, and yours are alone.
// Beats (seconds of the film; cause -> answer -> settle):
//  0.00 eight files, none of them ticked, the pointer is on its way
//  0.50 1.00 1.50 the second, the fifth and the seventh are ticked: each fills with its pieces at once, the outer ones reach over the border, and there a ghost gets its body      2.9 still
//  4.50 "Choose folder…" under the setting is pressed, the box beside it opens into a tray
//  4.62 the ghosts fall together to their slivers and the three files clap together in the middle (5.15)
//  5.25 the slivers run to the right end and stand there as one narrow box (5.8), the three spread over the folder
//  6.00 the box topples and lies down in the tray (6.50): 8 files, 3 files                                                            6.9 still
//  9.00 the ticks go out and what was in the three runs down; the five empty ones open between them like an accordion and push them back to the width of a book, the tray runs empty and closes (9.85)     the beginning
{
  const D = 10.25, H = 960, CARD = "#1b1c1f", BODY = "#36373e", WHITE = "#f4f4ef", TRAY = "#0f1012", X0 = 76, XW = 1288, GAP = 6, W8 = (XW - 7 * GAP) / 8, W3 = (XW - 2 * GAP) / 3, Y0 = 148, HC = 560, SL = 13, N = 6;
  const SIZE = ["4.4", "4.1", "3.9", "4.4", "4.0", "4.2", "4.3", "4.1"], PART = { 0: ["r", 11], 2: ["l", 5], 3: ["r", 9], 5: ["b", 14], 7: ["l", 7] }, MINE = { 1: .5, 4: 1, 6: 1.5 }, GH = Object.keys(PART).map(Number), PB = 4.5, CO = 4.62, RL = 5.25, DF = 6, LAND = 6.5, EN = 9, DECK = 122, W31 = (XW - DECK - 3 * GAP) / 3;
  // the pieces of a file come in their own order; the two at its borders towards the end
  const ORD_ = { 1: [4, 1, 0, 2, 3, 5], 4: [5, 2, 0, 3, 1, 4], 6: [4, 0, 2, 1, 3, 5] }, at_ = (j, s) => MINE[j] + .12 + ORD_[j][s] * .19, born = { 0: at_(1, 0), 2: at_(1, N - 1), 3: at_(4, 0), 5: at_(4, N - 1), 7: at_(6, N - 1) }, FILLED = j => at_(j, 0) > at_(j, N - 1) ? at_(j, 0) + .7 : at_(j, N - 1) + .7;
  const thin_ = (t, j) => spring(t - CO - .03 * Math.abs(j - 3.5), 1.9, .78), runs = i => RL + (4 - i) * .045, left_ = (t, j) => spring(t - runs(GH.indexOf(j)), 2.6, .95), big = (t, j) => spring(t - RL - .1 - (j === 6 ? .03 : 0), 1.7, .8), rest_ = t => spring(t - DF - .12, 1.7, .78);
  const again = (t, j) => spring(t - EN - .05 - GH.indexOf(j) * .036, 2.15, .84), dry = (t, j) => io(t, EN + .02 + (j === 1 ? 0 : j === 4 ? .035 : .07), EN + .4 + (j === 1 ? 0 : j === 4 ? .035 : .07));
  // where the eight stand: always round the middle of the folder, each as wide as it is just now
  const places = t => { if (t > EN) { const w = SIZE.map((_, j) => MINE[j] ? 0 : Math.max(0, W8 * again(t, j))), gap = w.map((v, j) => j === 7 ? 0 : MINE[j] ? j === 6 ? GAP * clamp(again(t, 7) * 3) : GAP : GAP * clamp(again(t, j) * 3)), m = (XW - w.reduce((a, b) => a + b, 0) - gap.reduce((a, b) => a + b, 0)) / 3; let x = X0; return w.map((v, j) => { const p = [x, MINE[j] ? m : v]; x += p[1] + gap[j]; return p; }); } const w = SIZE.map((_, j) => MINE[j] ? lerp(W8, W31, big(t, j)) + (W3 - W31) * rest_(t) : Math.max(0, lerp(W8, PART[j][0] === "b" ? 2 * SL : SL, thin_(t, j))) * (1 - left_(t, j))), gap = w.map((_, j) => j === 7 ? 0 : GAP * (MINE[j] ? 1 - (PART[j + 1] ? left_(t, j + 1) : 0) * (j === 6 ? 1 : 0) : 1 - left_(t, j))); let x = 720 - (DECK + GAP) / 2 * (big(t, 1) - rest_(t)) - (w.reduce((a, b) => a + b, 0) + gap.reduce((a, b) => a + b, 0)) / 2; return w.map((v, j) => { const p = [x, v]; x += v + gap[j]; return p; }); };
  const TR = [804, 784, 560, 122], fall = t => { const p = seg(t, DF, LAND), q = t - LAND; return q < 0 ? Math.pow(p, 2.1) - .022 * io(t, DF - .16, DF - .03) * (1 - io(t, DF - .02, DF + .1)) : 1 - .035 * Math.exp(-9 * q) * Math.abs(Math.sin(15 * q)); };
  const title = "Eight files of a torrent stand side by side, and three of them are ticked. They fill up, and a sliver of each neighbour comes too: the folder holds eight files, five of them ghosts that show 4.4 GB and weigh 11 MB. A folder for parts is chosen: the ghosts collapse to the slivers they really weigh and topple into it. The folder holds three files, the three that were chosen.";
  film({ title, w: FW, h: H, dur: D, calm: 7.5, rest: true, draw(g, t) { ground(g, H, () => {
    [[34, 708], [768, 152]].forEach(([y, h], b) => { rr(g, 40, y, 1360, h, 34, CARD); clip(g, 40, y, 1360, h, 34, () => (b ? low : high)(g, t)); });
    // the slivers on their way into the tray, over everything
    if (t < LAND + .5) deck(g, t);
    const u = t > D - 1 ? t - D : t;   // it comes in while the last frame stands
    ptr(g, u, [[-.4, 150, 1020], [.24, ...tickAt(1), .62, .1], [.8, ...tickAt(4), .34, -.05], [1.3, ...tickAt(6), .3, -.05], [PB - .35, 1300, 868, .85, .12], [PB + 1.5, 1250, 1020, .7, -.1]], { s: 2.5, press: [.5, 1, 1.5, PB], show: q => q > -.38 && q < PB + 1.5 });
  }); } });
  function tickAt(j) { return [X0 + j * (W8 + GAP) + 52, Y0 + HC - 38]; }
  const box_ = (g, x, y, k, p, a, b) => turned(g, x, y, 0, 2.7 * (1 - .16 * p), 2.7 * (1 - .16 * p), () => { rr(g, -8, -8, 16, 16, 4, k > 0 ? mix(CARD, a, k) : null, { line: k > 0 ? mix("#7c7d84", a, k) : "#7c7d84", lw: 1.3 }); if (k > 0) { g.setLineDash([14, 14]); g.lineDashOffset = 14 * (1 - k); g.strokeStyle = b; g.lineWidth = 2; g.lineCap = g.lineJoin = "round"; g.beginPath(); g.moveTo(-3.8, .2); g.lineTo(-1.1, 3); g.lineTo(4, -2.8); g.stroke(); g.setLineDash([]); } });
  // what is written on a file; z: how much larger it stands on one that fills the folder
  const words = (g, j, t, c, c2, z, dx = 0) => { g.save(); g.translate(dx, 0); g.scale(z, z); txt(g, "E0" + (j + 1), 18, 58, 48, c, { w: 600, track: -.02 }); say(g, ".mkv", 18, 100, 34, c2, {}); g.restore(); };
  function high(g, t) {
    icon(g, "folder-open", 96, 92, 40, C.t2, { lw: 1.9 }); say(g, "D:\\Downloads\\Paper Boats S02", 134, 104, 34, C.text, { w: 600 }); fig(g, [["0 of 8 chosen"], [.53, "1 of 8 chosen"], [1.03, "2 of 8 chosen"], [1.53, "3 of 8 chosen"], [3, "8 files"], [DF + .1, "3 files"], [EN + .1, "0 of 8 chosen"]], t, 1364, 104, 34, s => s === "3 files" ? LEMON : s === "8 files" ? C.text : C.t2, { al: "right", w: 600 });
    const P_ = places(t); for (let j = 0; j < 8; j++) { const [x, w] = P_[j]; if (w < .6) continue; g.save(); g.translate(x, Y0); MINE[j] ? mine(g, t, j, w) : ghost(g, t >= EN ? 0 : t, j, w); g.restore(); }
  }
  function mine(g, t, j, w) {
    const T = MINE[j], end = t >= EN, k = io(t, T, T + .14) * (1 - io(t, EN, EN + .12)), p = presses([T], t), full_ = t > FILLED(j), z = end ? lerp(1, 1.42, clamp((w - W8) / (W3 - W8))) : lerp(1, 1.42, big(t, j) * .8 + rest_(t) * .2), foot = (a, b, c) => { g.save(); g.translate(0, HC); g.scale(z, z); nums(g, SIZE[j] + " GB", 18, -82, 34, c, { w: 600 }); box_(g, 40, -40, k, p, a, b); g.restore(); };
    if (!full_ || end) { rr(g, 1.5, 1.5, w - 3, HC - 3, 18, "#212226", { line: "#4b4c53", lw: 3 }); clip(g, 0, 0, w, HC, 18, () => { words(g, j, t, C.text, C.t2, z); foot(LEMON, C.ink, C.text); }); }
    const sw = W8 / N; clip(g, 0, 0, w, HC, 18, () => { for (let s = 0; s < (full_ ? 1 : N); s++) { const e = end ? 1 - dry(t, j) : full_ ? 1 : spring(t - at_(j, s), 2.1, .84); if (e < .004) continue; const X = full_ ? 0 : s * sw, h = Math.min(HC + 30, HC * e); clip(g, X - (s ? .8 : 0), HC - h, full_ ? w : sw + 6, h, 0, () => { g.fillStyle = LEMON; g.fillRect(0, 0, full_ ? w : W8 + 1, HC); words(g, j, t, C.ink, "#4d5209", z); foot(C.ink, LEMON, C.ink); }); } });
  }
  // a file nobody asked for. It gets a body when its sliver comes, as wide as a whole file; then it falls together to the sliver
  function ghost(g, t, j, w) {
    if (t >= runs(GH.indexOf(j))) return; const T = born[j], [side, mb] = PART[j], aside = side === "r" ? 0 : 6 * spring(t - T - .06, 2.4, .7), b = io(t, T + .12, T + .5), th = thin_(t, j), T2 = j === 5 ? at_(6, 0) : T, r = lerp(18, 3, clamp(th)), up = spring(t - T - .3, 2, .85); rr(g, 1.5, 1.5, Math.max(1, w - 3), HC - 3, r, "#212226", { line: "#4b4c53", lw: 3 });
    clip(g, 0, 0, w, HC, r, () => {
      if (b > 0) { g.fillStyle = BODY; g.fillRect(side === "r" ? w * (1 - b) : 0, 0, w * b, HC); }
      if (th < .97) { words(g, j, t, C.text, C.t2, 1, aside); g.save(); g.translate(aside, 0); if (up > .01) clip(g, 0, 108, 200, 44, 0, () => say(g, ".!qB", 18, 142 + 40 * (1 - up), 34, C.t2));
        nums(g, SIZE[j] + " GB", 18, HC - 82 - 96 * up, 34, C.text, { w: 600 }); if (up > .01) clip(g, 0, HC - 162, 200, 92, 0, () => { say(g, "on disk", 18, HC - 130 + 92 * (1 - up), 28, C.t2); nums(g, mb + " MB", 18, HC - 88 + 92 * (1 - up), 34, C.text, { w: 600 }); }); box_(g, 40, HC - 40, 0, 0); g.restore(); }
      if (t < runs(GH.indexOf(j))) { const s = (X, T_) => { const e = spring(t - T_, 2.1, .84), h = Math.min(HC + 10, HC * e); if (e > .004) { g.fillStyle = WHITE; g.fillRect(X, HC - h, SL, h); } }; if (side !== "r") s(0, T); if (side !== "l") s(w - SL, T2); }
    });
  }
  // the slivers on their way: along the files to the right end, where they stand as one box; it topples round its foot and lies down in the tray
  function deck(g, t) {
    if (t < runs(4)) return; const P_ = places(RL - .02), a = -Math.PI / 2 * fall(t), p = seg(t, DF, LAND), px = lerp(1364 - DECK, 1364, smooth(p * 1.05)), py = lerp(Y0 + HC, TR[1] + TR[3], Math.pow(p, 1.7)), shut_ = spring(t - runs(4) - .02, 2.3, .84); g.save(); g.translate(px, py); g.rotate(a);
    if (shut_ > .02) rr(g, DECK * (1 - shut_), -HC, DECK * shut_, HC, lerp(18, 24, p), TRAY); GH.forEach((j, i) => { const T = runs(i); if (t < T) return; const k = spring(t - T, 2.1, .84), w0 = PART[j][0] === "b" ? 2 * SL : SL, [x, w] = P_[j], X = lerp(x + w / 2 - (1364 - DECK), 19 + i * 21, k), sw = lerp(w0, 13, clamp(k)), l = lerp(HC, 532, clamp(k)); if (k < .97) rr(g, X - sw / 2 - 5, -HC / 2 - l / 2, sw + 10, l, 4, CARD); rr(g, X - sw / 2, -HC / 2 - l / 2, sw, l, lerp(3, 6.5, clamp(k)), WHITE); }); g.restore();
  }
  // the setting under the folder: its box opens into the tray
  function low(g, t) {
    const shut_ = spring(t - EN - .24, 2.1, .88), k = spring(t - PB - .06, 1.9, .8) * (1 - shut_), has = spring(t - PB - .2, 2, .88) * (1 - spring(t - EN - .1, 2.4, .9)), p = presses([PB], t), hot = io(t, PB - .4, PB - .2) * (1 - io(t, PB + .6, PB + .8)), hit = t > LAND ? 6 * Math.exp(-10 * (t - LAND)) * Math.sin(24 * (t - LAND)) : 0; g.translate(0, hit * .7);
    say(g, "Folder for parts of unchosen files", 82, lerp(856, 832, has), 34, C.text, { w: 600 }); if (has > .01) clip(g, 70, 846, 700, 50, 0, () => { const y = 880 + 50 * (1 - has), a = "D:\\Parts · "; say(g, a, 82, y, 32, C.t2); roll(g, "0 MB", "46 MB", io(t, LAND, LAND + .32), 82 + wd(g, a, 32), y, 32, C.t2, { fam: "Inter", w: 500, track: -.006 }); });
    turned(g, 1224, 844, 0, 1 - .05 * p, 1 - .05 * p, () => { rr(g, -140, -36, 280, 72, 18, mix("#3a3b42", "#4b4c54", hot)); say(g, "Choose folder…", 0, 11.5, 33, C.text, { w: 600, al: "center" }); });
    const x = TR[0], y = lerp(808, TR[1], k), w = lerp(262, TR[2], k), h = lerp(72, TR[3], k); rr(g, x, y, w, h, lerp(18, 24, k), TRAY, { line: C.line2, lw: 3 }); if (t >= LAND + .5) for (let i = 0; i < 5; i++) { const l = 532 * (1 - io(t, EN + .02 + i * .03, EN + .24 + i * .03)); if (l > 1) rr(g, x + 14, y + h - 25.5 - i * 21, l, 13, 6.5, WHITE); } const gone_ = io(t, PB + .04, PB + .2) * (1 - io(t, EN + .42, EN + .66)); if (gone_ < 1) clip(g, x, y, w, h, 18, () => say(g, "Not chosen", x + 40, 856 - 60 * gone_, 33, C.t3));
  }
}
