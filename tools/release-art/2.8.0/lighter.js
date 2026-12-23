// fold
"use strict";
// A lighter program. What the window makes anew each second runs over into the processor's column: in 2.7 the whole list, though one number changed, in 2.8 that number. Between the two the window comes apart
// into its megabytes, a piece for each, and those nobody needed fall out. Beats (a round of 11 s; a tick every second at .25, in 2.7 and in 2.8 the same):
//  0.25, 1.25, 2.25  2.7: every row lights, and the list as a whole is squeezed into the next column, 29% of a core
//  3.00 the sign turns to 2.8: the rows close, the window is cut into 119 pieces (3.35)
//  3.45 31 of them fall out, 3.95 the others come down into the gaps, 88 are left (the move of this film)                      4.5 still
//  4.65 they close up and the window rises out of them, its rows open again
//  5.25, 6.25, 7.25, 8.25  2.8: only the number that changed lights and goes over, 8%                                       still between them
//  8.95 the sign turns back, the chart of 2.7 stands up again, 9.25 and 10.25 its whole list lights
{
  // docs/internal/round39-2.8/size.md and speed.md. exe and setup in MB, cpu: how much of one processor core the list of 3,170 torrents takes at rest
  const OLD = { exe: 119, setup: 65, cpu: 29 }, NEW = { exe: 88, setup: 50, cpu: 8 };
  const D = 11, CUT = 3, FALL = 3.45, DROP = 3.95, WHOLE = 4.65, HOME = 8.95, TK = .25, NR_ = PHONE ? 3 : 4, HEAD = 38, LW_ = PHONE ? U : 424, LH_ = NR_ * RH, CX_ = PHONE ? 0 : LW_ + 22, CW_ = U - CX_, CY_ = PHONE ? HEAD + LH_ + 18 : 0, CB = PHONE ? CY_ + HEAD + 92 : HEAD + LH_, FULL = PHONE ? 92 : LH_ - 8, TOP_ = 34, H = CB + (PHONE ? 1 : 1);
  const NC_ = PHONE ? 18 : 15, STEP = CW_ / NC_, BW_ = STEP - (PHONE ? 4 : 4.4), up = v => v / TOP_ * FULL, high = k => OLD.cpu + 1.6 * Math.sin(2.1 * (((k % D) + D) % D)), low_ = k => NEW.cpu + .7 * Math.sin(1.9 * k);
  const ROWS = [["Blender Open Movies 4K", "sent 230 GB", ["639", "652", "648"]], ["Arch Linux 2026.12.01", "sent 14.2 GB", ["214", "208"]], ["Sintel 4K", "sent 3.1 GB", ["87", "93", "90"]], ["Tears of Steel", "sent 41.7 GB", ["402", "411"]]], WHICH = PHONE ? [0, 2, 1, 0, 0, 0, 2, 1, 0, 2, 2] : [0, 2, 1, 0, 0, 0, 2, 1, 3, 3, 3];
  const vals = ROWS.map(([, , l], i) => { const o = [[`↑ ${l[0]} KB/s`]]; let n = 0; const ks = []; for (let k = 0; k < D; k++) if (WHICH[k] === i && k !== 3 && k !== 4 && (k < 3 || k > 4)) ks.push(k); ks.forEach((k, j) => { n = j === ks.length - 1 ? 0 : (j % (l.length - 1)) + 1; if (o.at(-1).at(-1) !== `↑ ${l[n]} KB/s`) o.push([k + TK + .16, `↑ ${l[n]} KB/s`]); }); return o; });
  const is28 = t => t >= CUT && t < HOME, mid = t => t > CUT && t < WHOLE + .55;
  // ---- the pieces: 17 across; how many of each column fall out, and which
  const COLS = 17, N0 = OLD.exe, OUT_ = OLD.exe - NEW.exe, RWS = Math.ceil(N0 / COLS), pieces = []; for (let c = 0; c < COLS; c++) { const n = Math.floor(N0 / COLS) + (c < N0 % COLS ? 1 : 0), h = Math.floor(OUT_ / COLS) + ((c * 5) % COLS < OUT_ % COLS ? 1 : 0), gone = new Set(); let q = 0; while (gone.size < Math.min(h, n)) gone.add(Math.floor(hash(c * 13 + 7 * ++q) * n)); let below = 0; for (let r = 0; r < n; r++) { const lost = gone.has(r); pieces.push({ c, r, lost, below, at: FALL + .42 * hash(c * 3.1 + r * 7.7) }); if (lost) below++; } }
  const left = Math.max(...pieces.filter(p => !p.lost).map(p => p.r - p.below)) + 1, base_ = Math.floor(NEW.exe / COLS), lows = pieces.filter(p => p.lost).map(p => p.at).sort((a, b) => a - b), mbs = [[String(OLD.exe)], ...[.25, .5, .75].map(q => [lows[Math.floor(OUT_ * q)] + .02, String(OLD.exe - Math.round(OUT_ * q))]), [lows[OUT_ - 1] + .06, String(NEW.exe)], [HOME + .05, String(OLD.exe)]];
  const tint = NIGHT ? C.up : "#dedcd4";
  inner({ title: "A list of torrents and the column of the processor beside it. In version 2.7 the whole list lights up every second and runs over into the column, 29% of a core. The window comes apart into its 119 megabytes, 31 of them fall out, and it closes again as version 2.8. Now only the number that changed lights up, and the column is 8% high.", h: H, dur: D, calm: 8.05, rest: true, draw(g, t, w) {
    const cut = io(t, CUT + .1, CUT + .34) * (1 - io(t, WHOLE, WHOLE + .2)), flatRow = 1 - io(t, CUT, CUT + .17) + spring(t - WHOLE - .16, 2.4, .8), open_ = spring(t - WHOLE - .1, 2.2, .74);
    heads(g, t); if (cut > .002) apart(g, t, cut); else { const full = t < CUT + .2 || t > WHOLE + .1 ? 1 : 0, h = t > WHOLE - .01 && t < WHOLE + 2 ? lerp(base_ / RWS * LH_, LH_, open_) : LH_; card(g, 0, HEAD + LH_ - h, LW_, h, 15, C.card); list_(g, t, h, clamp(flatRow, 0, 1.04)); }
    chart(g, t); fallen(g, t, cut); for (let k = 0; k < D; k++) if (k !== 3 && k !== 4) over(g, t, k);
  } });
  // ---- which version, what it weighs, and what it takes
  function heads(g, t) {
    const k = io(t, CUT, CUT + .24) - io(t, HOME, HOME + .24), y = 24; rr(g, 0, y - 17, 44, 23, 7, mix(tint, C.acc, k)); odo(g, [["2.7"], [CUT, "2.8"], [HOME, "2.7"]], t, 22, y - .6, 13.5, mix(C.text, C.onacc, k), { al: "center", fam: "Inter", w: 700, d: .26 });
    odo(g, mbs, t, 55, y, 24, C.text, { w: 600, track: -.015, d: .16, lag: .01 }); const n = wide(g, "0", 24, 600, "InterDisplay", -.015) * 1.02 * lerp(3, String(NEW.exe).length, io(t, lows[OUT_ - 1] + .06, lows[OUT_ - 1] + .24) - io(t, HOME + .05, HOME + .22)); say(g, "MB", 55 + n + 5, y, 13.5, C.t2, { w: 600 });
    if (!PHONE) { fig(g, [[`${OLD.setup} MB to download`], [CUT + .8, `${NEW.setup} MB to download`], [HOME + .08, `${OLD.setup} MB to download`]], t, LW_ - 2, y, 13, C.t2, { al: "right" }); } else fig(g, [[`download ${OLD.setup} MB`], [CUT + .8, `download ${NEW.setup} MB`], [HOME + .08, `download ${OLD.setup} MB`]], t, U, y, 12.5, C.t2, { al: "right" });
    const yc = CY_ + 24, cpu = [[OLD.cpu + "%"], [CUT + .2, "0%"], [5 + TK + .42, NEW.cpu + "%"], [HOME + .12, OLD.cpu + "%"]]; odo(g, cpu, t, CX_, yc, 24, C.text, { w: 600, track: -.015, d: .3 }); const m = s => [...s].reduce((a, ch) => a + wide(g, ch, 24, 600, "InterDisplay", -.015) * (DIG.test(ch) ? 1.02 : 1), 0); let u = m(cpu[0][0]); for (let i = 1; i < cpu.length; i++) u += (m(cpu[i][1]) - m(i > 1 ? cpu[i - 1][1] : cpu[0][0])) * io(t, cpu[i][0], cpu[i][0] + .3); say(g, "of a core, 3,170 torrents", CX_ + u + 7, yc, 13, C.t2);
  }
  // ---- the list
  function list_(g, t, h, k) {
    clip(g, 0, HEAD + LH_ - h, LW_, h, 15, () => { for (let i = 0; i < NR_; i++) { const y = HEAD + LH_ - h + i * RH; g.save(); g.translate(0, y + RH / 2); g.scale(1, Math.max(.01, k)); g.translate(0, -RH / 2); if (k > .02) { icon(g, UPL, 23, 26, 18, C.fill); say(g, ROWS[i][0], TX, 22, 13.5, C.text, { w: 600 }); say(g, ROWS[i][1], TX, 40.6, 12, C.t2, { w: 400 }); fig(g, vals[i], t, LW_ - 14, 30.4, 12.6, C.text, { al: "right" }); } g.restore(); if (i) { g.fillStyle = C.line; g.fillRect(0, y - .5, LW_, 1); } } });
  }
  // ---- the window as its megabytes
  function apart(g, t, cut) {
    const cw = LW_ / COLS, ch = LH_ / RWS, col = mix(C.card, tint, cut), gap = 3 * cut;
    for (const p of pieces) if (!p.lost) { const T = DROP + p.c * .014 + (p.r - p.below) * .02, y = HEAD + LH_ - (p.r + 1) * ch + p.below * ch * spring(t - T, 3.1, .66); rr(g, p.c * cw + gap / 2, y + gap / 2, cw - gap, ch - gap, 3.5, col); }
    }
  function fallen(g, t, cut) {
    if (cut < .002) return; const cw = LW_ / COLS, ch = LH_ / RWS, col = mix(C.card, tint, cut), gap = 3 * cut;
    for (const p of pieces) if (p.lost) { const q = t - p.at, y = HEAD + LH_ - (p.r + 1) * ch, f = Math.max(0, q); if (f > .62) continue; const s = 1 + .1 * io(q, -.1, 0), a = (hash(p.c * 9.1 + p.r) - .5) * 1.5 * f, x = (hash(p.r * 5.3 + p.c * 2.2) - .5) * 60 * f; turned(g, (p.c + .5) * cw + x, y + ch / 2 + 900 * f * f - 60 * f, a, s, s, () => rr(g, -cw / 2 + gap / 2, -ch / 2 + gap / 2, cw - gap, ch - gap, 3.5, mix(col, C.acc, io(q, -.14, -.02)))); }
  }
  // ---- the processor: a column for each second
  const came = (t, k) => t - k - TK, slide = t => { let s = 0; for (let k = -1; k < D; k++) s += spring(came(t, k) - .08, 2.6, .86); return s; };   // columns so far, at t = 0 one
  function chart(g, t) {
    clip(g, CX_, CY_ + HEAD - 6, CW_, CB - CY_ - HEAD + 6, 0, () => { const s = slide(t); for (let k = -NC_ - 1; k < D; k++) { const slot = NC_ - 1 + (k + 1) - s + 1, x = CX_ + slot * STEP, wave = io(t, HOME + .1 + .022 * slot, HOME + .42 + .022 * slot), own = k <= 2 || k >= 9 ? high(k) : k < 5 ? 0 : low_(k), v = lerp(own, high(k - D), k >= 9 ? 0 : wave), q = came(t, k); let h = up(v); if (k >= 0) h *= k <= 2 || k >= 9 ? Array.from({ length: NR_ }, (_, i) => q > lands(i) ? 1 / NR_ : 0).reduce((a, b) => a + b, 0) : k < 5 ? 1 : q > lands(0) ? 1 : 0; const newest = io(came(t, k + 1), -.02, .2), jolt = q > .4 && q < .9 ? 1.5 * Math.exp(-12 * (q - .4)) * Math.sin(30 * (q - .4)) : 0, on = k === 3 || k === 4 ? 0 : k < 0 && k !== -1 ? 0 : 1 - newest; rr(g, x, CB - 1.6, BW_, 1.6, .8, C.track); if (h > .1) rr(g, x, CB - h - jolt, BW_, h + jolt, 2, mix(NIGHT ? "#6f7077" : "#a9a79f", C.acc, on)); } });
  }
  // ---- what was made anew goes over to the processor: the edge that leads gets there first, the other follows
  const START = .15, WAY = .3, lands = i => START + WAY + i * .035;
  function over(g, t, k) {
    const all = k <= 2 || k >= 9, q = came(t, k); if (q < 0 || q > .62) return; const n = all ? NR_ : 1;
    for (let i = 0; i < n; i++) { const p = clamp((q - START - i * .035) / WAY); if (q >= lands(i)) continue; const row_ = all ? NR_ - 1 - i : WHICH[k], y0 = HEAD + row_ * RH, vw = wd(g, vals[row_][0][0], 12.6) + 14, A = all ? [0, y0, LW_, y0 + RH] : [LW_ - 7 - vw, y0 + 15, LW_ - 7, y0 + 37], v = all ? high(k) / NR_ : low_(k), bx = CX_ + (NC_ - 1) * STEP, B = [bx, CB - up(v) * (i + 1), bx + BW_, CB - up(v) * i], lead = smooth(clamp(p / (all ? .72 : .9))), trail = smooth(clamp(all ? (p - .2) / .8 : (p - .07) / .93)), both = all ? smooth(p) : smooth(Math.pow(p, 1.25)), side = smooth(clamp(p / .62)), [kx0, ky0, kx1, ky1] = PHONE ? [all ? side : both, trail, all ? side : both, lead] : [trail, both, lead, both], wipe = io(q, (n - 1 - i) * .02, (n - 1 - i) * .02 + .11), x0 = lerp(A[0], B[0], kx0), x1 = lerp(A[2], B[2], kx1), yy0 = lerp(A[1], B[1], ky0), yy1 = lerp(A[3], B[3], ky1);
      const edge = all ? (i === 0 ? 15 : 0) : 7; clip(g, 0, 0, U, H, 0, () => rr(g, x0, yy0, (x1 - x0) * (p > 0 ? 1 : wipe), yy1 - yy0, lerp(all ? 5 : 7, 2, p), C.acc)); }
  }
}
