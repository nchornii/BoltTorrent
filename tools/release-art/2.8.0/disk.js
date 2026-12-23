// fold
// Nothing comes twice. A bar at 99.9 % looks whole; it is cut into its squares, and four of them are holes. They are not asked of the net: the disk under the map is read, the four are found there, rise straight up into their
// holes beside the folder's name, never over it, and the map closes into one bar again, whole this time. Beats (seconds of the film; cause -> answer -> settle):
//  0.00 the bar, 99.9 %                                                                                                              still until 1.0
//  1.00 a cut runs over it from the left: squares, and where it passes four holes open (1.7)                                          still until 2.5
//  2.50 a reading head runs along the disk; 3.00 3.25 3.50 4.00 it passes a piece that is missing above: a copy of it jumps up and falls into its hole, the count goes on by one
//  4.75 a flood of lemon runs over the map and closes the cuts behind it: one bar, 100 %                                              5.6 still
//  7.50 the next torrent takes its place                                                                                             8.3 still, the beginning
{
  const D = 9.5, PT = 13, SQ = 10.6, NC = PHONE ? 21 : 50, NR = PHONE ? 6 : 5, WW = NC * PT - (PT - SQ), HH = NR * PT - (PT - SQ), HD = 56, YW = HD + 2, YS = YW + HH + 14, HS = 50, HC = YS + HS, CUT = 1, READ = 2.5, UP = [3, 3.25, 3.5, 4], FLY = .5, FLOOD = 4.75, NEXT = 7.5, LX_ = w => (w - WW) / 2;
  const HOLES = PHONE ? [[8, 1], [12, 4], [15, 2], [19, 3]] : [[15, 1], [23, 3], [31, 1], [45, 2]], front = (t, T, d = .7) => clamp((t - T) / d) * (WW + 60) - 30, WALL = C.fill, FULL_ = LEMON, SEEN = NIGHT ? C.t2 : "#9b9a93";
  // the head is over a piece at the moment it jumps
  const headX = t => { const p = [[READ, -8], ...UP.map((T, i) => [T, HOLES[i][0] * PT + SQ / 2]), [4.3, WW + 8]]; let i = 0; while (i + 2 < p.length && t >= p[i + 1][0]) i++; const [a, x] = p[i], [b, y] = p[i + 1]; return lerp(x, y, clamp((t - a) / (b - a))); };
  inner({ title: "A torrent stands at 99.9 %. Its bar is cut into pieces, and four of them are holes. The disk below is read, a copy of each missing piece rises from the folder .unwanted into its hole, and the bar closes: 100 %, nothing downloaded.", h: HC, dur: D, calm: 3.62, draw(g, t, w) {
    const x0 = LX_(w), out_ = spring(t - NEXT, 1.5, 1), thud_ = UP.reduce((a, T) => { const q = t - T - FLY; return a + (q > 0 ? 1.6 * Math.exp(-12 * q) * Math.sin(27 * q) : 0); }, 0);
    clip(g, 0, 0, w, HC, 15, () => {
      g.fillStyle = C.card; g.fillRect(0, 0, w, HC);
      sign(g, [[0, DOWN, C.fill], [FLOOD + .5, DONE, NIGHT ? LEMON : C.acc], [NEXT + .2, DOWN, C.fill]], t, 23, 27); say(g, "OpenStreetMap", TX, 23, 13.5, C.text, { w: 600 }); fig(g, [["4,079 of 4,083 pieces"], ...UP.map((T, i) => [T + FLY - .04, `4,08${i} of 4,083 pieces`]), [NEXT + .2, "4,079 of 4,083 pieces"]], t, TX, 41.6, 12, C.t2, { w: 400, d: .24 });
      if (!PHONE) say(g, "↓ 0 B/s", w - 100, 31.4, 12.6, C.t2, { al: "right" }); roll(g, "99.9%", "100%", io(t, FLOOD + .4, FLOOD + .72) * (1 - io(t, NEXT + .2, NEXT + .52)), w - x0, PHONE ? 31 : 32.6, 17, C.text, { al: "right", w: 600, fam: "InterDisplay" });
      // the map: one bar, cut into squares
      g.save(); g.translate(x0, YW + thud_); clip(g, 0, 0, WW, HH, 6, () => { map(g, t, (WW + 14) * out_, 0); if (t > NEXT) { g.fillStyle = WALL; g.fillRect((WW + 14) * (out_ - 1), 0, WW, HH); } }); g.restore();
      // the disk under it: a folder of qBittorrent, its bytes in one line; what is read stays where it is
      g.save(); g.translate(0, YS); g.fillStyle = C.win; g.fillRect(0, 0, w, HS); g.fillStyle = C.line; g.fillRect(0, 0, w, 1); icon(g, "hard-drive", x0 + 8, 15.5, 14, C.t2, { lw: 2 }); say(g, PHONE ? ".unwanted" : "OpenStreetMap\\.unwanted", x0 + 22, 19.8, 12, C.t2); g.translate(x0, 29); g.beginPath(); for (let c = 0; c < NC; c++) g.rect(c * PT, 0, SQ, SQ); g.fillStyle = C.track; g.fill(); const hx = headX(t), hk = io(t, READ - .15, READ) * (1 - io(t, 4.25, 4.4)); if (t > READ && t < 4.6) { const wake = Math.max(0, 64 * io(t, READ, READ + .3) * (1 - io(t, 4.2, 4.6))), l = Math.max(0, hx - wake); clip(g, l, -1, Math.max(0, Math.min(WW, hx) - l), SQ + 2, 0, () => { g.beginPath(); for (let c = 0; c < NC; c++) g.rect(c * PT, 0, SQ, SQ); g.fillStyle = NIGHT ? "#5b5c64" : "#bfbcb2"; g.fill(); }); }
      HOLES.forEach(([c], i) => { const k = spring(t - UP[i], 3, .7) * (1 - io(t, FLOOD + 1 + i * .05, FLOOD + 1.4 + i * .05)); if (k > .01) turned(g, c * PT + SQ / 2, SQ / 2, 0, k, k, () => rr(g, -SQ / 2, -SQ / 2, SQ, SQ, 0, SEEN)); });
      if (hk > .01) rr(g, hx - 1.5, SQ / 2 - 9 * hk, 3, 18 * hk, 1.5, NIGHT ? LEMON : C.acc); g.restore();
    }); rr(g, .5, .5, w - 1, HC - 1, 14.5, null, { line: C.line, lw: 1 });
    // the pieces on their way
    HOLES.forEach(([c, r], i) => { const T = UP[i]; if (t < T || t >= T + FLY) return; const p = seg(t, T, T + FLY), k = reach(p * 1.02), y = lerp(YS + 29, YW + r * PT, k) - 7 * Math.sin(Math.PI * p), z = 1 + .55 * Math.sin(Math.PI * Math.pow(p, .8)), X = x0 + c * PT + SQ / 2, Y = y + SQ / 2; g.save(); g.translate(X, Y); g.scale(z, z); rr(g, -SQ / 2 + .8, -SQ / 2 + 2, SQ, SQ, 2, dark_(.35)); rr(g, -SQ / 2, -SQ / 2, SQ, SQ, 1.2, LEMON); if (!NIGHT) rr(g, -SQ / 2 + .4, -SQ / 2 + .4, SQ - .8, SQ - .8, 1, null, { line: "#141414", lw: .8 }); g.restore(); });
  } });
  function map(g, t, dx) {
    g.save(); g.translate(dx, 0); g.fillStyle = WALL; g.fillRect(0, 0, WW, HH); const a = front(t, CUT), b = front(t, FLOOD);
    HOLES.forEach(([c, r], i) => { const X = c * PT + SQ / 2, T = CUT + (X + 30) / (WW + 60) * .7 + .04, k = spring(t - T, 2.6, .66), in_ = t >= UP[i] + FLY; if (t < T) return; turned(g, X, r * PT + SQ / 2, 0, k, k, () => { rr(g, -SQ / 2 - .9, -SQ / 2 - .9, SQ + 1.8, SQ + 1.8, 0, C.card); if (in_) rr(g, -SQ / 2, -SQ / 2, SQ, SQ, 0, LEMON); }); });
    if (b > 0) { g.fillStyle = FULL_; g.fillRect(0, 0, Math.min(WW, b), HH); }
    // the cuts: each opens when the front has come to it and closes when the flood has
    if (t > CUT && t < FLOOD + 1.2) { g.fillStyle = C.card; for (let c = 1; c < NC; c++) { const X = c * PT - (PT - SQ) / 2, T = CUT + (X + 30) / (WW + 60) * .7, T2 = FLOOD + (X + 30) / (WW + 60) * .7, k = clamp(spring(t - T, 2.6, .8)) * (1 - io(t, T2, T2 + .16)), q = (PT - SQ) * k, near_ = HOLES.reduce((s, [h], i) => { const dx = X - h * PT - SQ / 2, e = t - UP[i] - FLY; return e <= 0 || Math.abs(dx) > 48 ? s : s + Math.sign(dx) * 3.4 * Math.exp(-Math.abs(dx) / 15) * Math.exp(-10 * e) * Math.sin(24 * e); }, 0); if (q > .02) g.fillRect(X - q / 2 + near_, 0, q, HH); } for (let r = 1; r < NR; r++) { const l = Math.max(0, b), e = Math.min(WW, a); if (e > l) g.fillRect(l, r * PT - (PT - SQ), e - l, PT - SQ); } }
    g.restore();
  }
}
