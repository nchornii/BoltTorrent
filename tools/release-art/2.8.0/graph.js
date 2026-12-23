// fold
// A graph with two halves. The floor both lines stand on is lifted to the middle, and the upload swings over it to the other side: one tangled picture comes apart along a line. Beats (seconds of the film):
//  0.00 the graph as it was: one scale for both, bursts of the upload press the download flat; it runs, still
//  1.50 the move of this film: the floor dips, then goes up to the middle (2.0) and takes the download with it, which now fills its half; the upload turns over the line like a page and hangs under it     2.4 still
//  3.00 a wave from the left: the seconds calm down to an average over five of them, what they were stays pale behind
//  4.25 the limit is drawn as a dashed line, the download makes room under it, "peak" turns to "limit"                                                                                          5.2 still
//  5.75 the pointer goes slowly along the graph: a line under it, a dot on each half, the time and both speeds                                                                              to 8.6
//  9.50 the same move backwards and faster (0.45 s): the upload turns up over the middle line, the floor sinks, and the smooth lines get their spikes while they turn                      10.1 still
{
  const D = 11.25, H = PHONE ? 196 : 214, PAD = PHONE ? 12 : 16, Y0 = PHONE ? 36 : 39, Y1 = H - (PHONE ? 36 : 39), MID = (Y0 + Y1) / 2, FLOOR = H - (PHONE ? 12 : 15), N = PHONE ? 56 : 88, SPLIT = 1.5, CALM = 3, LIM = 4.25, ON = 5.85, OFF_ = 8.6, BACK = 9.5, FS = PHONE ? 13.4 : 14.6, FE = PHONE ? 12 : 13;
  const K = NIGHT ? { bg: "#161618", line: "#242427", mid: "#3f3f45", text: "#f2f2f3", t2: "#a1a1aa", t3: "#85858c", blue: "#3f78f5", green: "#3ecf8e", ink: "#6f9bff" } : { bg: "#f6f6f7", line: "#e0e0e3", mid: "#bcbcc2", text: "#18181b", t2: "#52525b", t3: "#71717a", blue: "#2563eb", green: "#15803d", ink: "#2563eb" };
  // ---- the seconds, in MB/s. In one round the graph runs ROUND steps; at TURN, when the way back is over, what is seen is what a round ago was seen, and the same picture goes on from there
  const ROUND = 27, STEP = D / ROUND, TURN = BACK + .45, MORE = ROUND + 2, M = N + MORE, X0 = PAD, bump = (i, c, w) => Math.exp(-Math.pow((i - c) / w, 2)), u = i => i / N;
  const BURST = [[.085, 15], [.2, 21], [.315, 31], [.36, 12], [.5, 17], [.585, 26], [.7, 14], [.8, 19], [.93, 16], [1.06, 20], [1.17, 13], [1.26, 22]];
  const DOWN0 = Array.from({ length: M }, (_, i) => 5.7 + 1.9 * Math.sin(u(i) * 7.2 - 2.2) + 1.3 * smooth(u(i) * 1.2) + .45 * Math.sin(u(i) * 21) + (hash(i + 5) - .5) * 1.1), UP0 = Array.from({ length: M }, (_, i) => 6.4 + 1.7 * Math.sin(u(i) * 6.1 + 1.2) + (hash(i + 77) - .5) * 1.7 + BURST.reduce((a, [c, h]) => a + h * bump(i, Math.round(N * c), .45), 0));
  const avg = v => v.map((_, i) => { const l = v.slice(Math.max(0, i - 2), i + 3); return l.reduce((a, b) => a + b, 0) / l.length; }), soft = v => avg(avg(avg(v))), DOWN1 = soft(DOWN0), UP1 = soft(UP0), in_ = l => Math.max(...l.slice(0, M)), TOP = Math.max(...UP0), PD = in_(DOWN1), PU = in_(UP1), LIMIT = Math.ceil(PD * 1.08 * 2) / 2;
  const run = t => ((t - TURN + D) % D) / STEP, WID = W_ => W_ - 2 * PAD, dx = W_ => WID(W_) / (N - 1), mb = v => v.toFixed(1) + " MB/s";
  // k: 0 one picture, 1 two halves; lie: everything lies on the floor
  const dip = t => 5 * io(t, SPLIT - .09, SPLIT) * (1 - io(t, SPLIT, SPLIT + .12)), home = t => spring(t - BACK - .05, 2.5, .8), k1 = t => spring(t - SPLIT, 1.65, .74) - home(t), k2 = t => spring(t - SPLIT - .07, 1.5, .76) - spring(t - BACK, 2.7, .84), lim = t => spring(t - LIM, 1.9, .84) - io(t, BACK + .02, BACK + .36), spiky = t => io(t, BACK + .08, BACK + .42), melt = t => t < TURN ? io(t, BACK - .06, BACK + .1) : 0;
  const cap = t => lerp(TOP, PU, clamp(k2(t))), base = t => lerp(FLOOR, MID, k1(t)) + dip(t), SD = t => -lerp((FLOOR - Y0) / TOP, (MID - Y0) / lerp(PD, LIMIT, lim(t)), k2(t)), SU = t => lerp(-(FLOOR - Y0) / TOP, (Y1 - MID) / PU, k2(t)), calm = (t, i) => t < TURN ? io(t, CALM + i / N * .7, CALM + .32 + i / N * .7) : 0;
  const at_ = (v0, v1, t, i) => lerp(v0[i], v1[i], calm(t, i - run(t))), val_ = (v0, v1, t, p) => { const i = Math.floor(p), q = p - i; return lerp(at_(v0, v1, t, i), at_(v0, v1, t, Math.min(M - 1, i + 1)), q); };
  const HAND = [[ON - .5, U * .86, H + 40], [ON, U * .8, MID - 22, .5, .2], [ON + 2.2, U * (PHONE ? .3 : .33), MID - 22, 2, .03], [OFF_ + .5, U * .42, H + 44, .7, .2]], px = t => clamp(path2(HAND, t)[0] - 1, X0, U - PAD), hov = t => io(t, ON - .2, ON - .02) * (1 - io(t, OFF_ - .12, OFF_ + .02));
  const now = v => t => mb(val_(v, v, t, run(t) + N - 1)), under = v => t => mb(val_(v, v, t, run(t) + (px(t) - X0) / dx(U))), clock_ = t => { const s = 4 * 3600 + 7 * 60 + 58 - Math.round((1 - (px(t) - X0) / WID(U)) * 180); return `0${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`; };
  const speeds = v => [...follow(now(v), SPLIT, ON - .1, 1), ...follow(under(v), ON + .05, OFF_ - .1, .5).map((r, i) => i ? r : [ON + .05, r[0]]), ...follow(now(v), OFF_ + .05, BACK, 1).map((r, i) => i ? r : [OFF_ + .05, r[0]])].map((r, i) => i ? r : [r[r.length - 1]]);
  const LD = speeds(DOWN1), LU = speeds(UP1), EDGE = [[`peak ${mb(PD)}`], [LIM + .06, `limit ${mb(LIMIT)}`]];
  inner({ title: "The small speed graph of Classic. Before: download and upload lie over each other on one scale, and bursts of the upload press the download flat. The floor goes up to the middle: download now rises above it, upload hangs below it, each on its own scale, smoothed over five seconds. A dashed line shows the limit. The pointer reads the time and both speeds.", dur: D, calm: 5.45, h: H, draw(g, t, W_) {
    const b = base(t), d = dx(W_), r = run(t), shift = -(r * d), two = clamp(k1(t) * 1.4), h = hov(t);
    clip(g, 0, 0, W_, H, 15, () => {
      g.fillStyle = K.bg; g.fillRect(0, 0, W_, H); const edge = io(t, SPLIT + .12, SPLIT + .5) * (1 - io(t, BACK, BACK + .2)), ew = WID(W_) * edge; if (edge > .01) { g.fillStyle = K.line; g.fillRect(W_ / 2 - ew / 2, Y0 - .5, ew, 1); g.fillRect(W_ / 2 - ew / 2, Y1 - .5, ew, 1); }
      const series = (v0, v1, S, c, name) => {
        const top = name ? cap(t) : 99, m = t >= BACK && t < TURN ? spiky(t) : 0, pale = 1 - melt(t),   // the pale seconds melt into the line before it turns
           w = i => t < TURN ? calm(t, i - run(CALM + .5)) : 0, next = i => v0[Math.max(0, i - ROUND)], at = (v, i) => b + S * Math.min(top, m ? lerp(v, next(i), m) : v), y0 = i => { const v = lerp(v0[i], v1[i], w(i)); return at(v + Math.max(0, v0[i] - v) * pale, i); }, y1 = i => at(lerp(v0[i], v1[i], w(i)), i);
        g.save(); g.translate(X0 + shift, 0); g.beginPath(); g.moveTo(0, b); for (let i = 0; i < M; i++) g.lineTo(i * d, y0(i)); g.lineTo((M - 1) * d, b); g.closePath(); g.fillStyle = c; g.globalAlpha = NIGHT ? .2 : .17; g.fill(); g.globalAlpha = 1; g.beginPath(); for (let i = 0; i < M; i++) (i ? g.lineTo : g.moveTo).call(g, i * d, y1(i)); g.strokeStyle = c; g.lineWidth = PHONE ? 1.6 : 1.8; g.lineJoin = "round"; g.stroke(); g.restore(); };
      clip(g, X0, 0, WID(W_), H, 0, () => {   // two drawings that take turns while nothing changes and at TURN: a path cannot jump back between two frames
        if (t >= TURN || t < .75) { series(UP0, UP1, SU(t), K.green, 1); series(DOWN0, DOWN1, SD(t), K.blue); } else { series(UP0, UP1, SU(t), K.green, 1); series(DOWN0, DOWN1, SD(t), K.blue); } });
      g.fillStyle = mix(K.line, K.mid, two); g.fillRect(X0, b - .5, WID(W_), 1);
      // the limit
      const lx = io(t, LIM, LIM + .5) * (1 - io(t, BACK - .04, BACK + .12)), ly = b + SD(t) * LIMIT; if (lx > .01) clip(g, X0, ly - 2, WID(W_) * lx, 4, 0, () => { g.save(); g.setLineDash([5, 4]); g.strokeStyle = K.t2; g.lineWidth = 1.3; g.beginPath(); g.moveTo(X0, ly); g.lineTo(X0 + WID(W_), ly); g.stroke(); g.restore(); });
      // what the pointer reads
      if (h > .02) { const x = px(t), p = r + (x - X0) / d; g.save(); g.globalAlpha *= h; g.fillStyle = K.t3; g.fillRect(x - .5, Y0, 1, Y1 - Y0); for (const [v, S, c] of [[DOWN1, SD(t), K.blue], [UP1, SU(t), K.green]]) { const y = b + S * val_(v, v, t, p); rr(g, x - 6 * h, y - 6 * h, 12 * h, 12 * h, 6, K.bg); rr(g, x - 3.8 * h, y - 3.8 * h, 7.6 * h, 7.6 * h, 3.8, c); } g.restore(); }
      // the words: the old ones roll away over the edge, the new ones come with their half
      const oldA = t < BACK ? 1 - into(t, SPLIT - .02, SPLIT + .12) : out(t, BACK + .3, BACK + .56), ty = Y0 - 13, by = Y1 + (PHONE ? 23 : 25), nw = (T0, dy, fn) => { const k = t < BACK ? out(t, SPLIT + T0, SPLIT + T0 + .34) : 1 - into(t, BACK - .02, BACK + .14); if (k > .01) { g.save(); g.globalAlpha *= clamp(k * 1.2); g.translate(0, dy * (1 - k)); fn(); g.restore(); } };
      if (oldA > .01) { g.save(); g.globalAlpha *= oldA; g.translate(0, -14 * (1 - oldA)); say(g, mb(TOP), PAD, ty, FE, K.t3); say(g, "3 min", W_ - PAD, ty, FE, K.t3, { al: "right" }); g.restore(); }
      const word = (y, ic, l, c, ink, fn) => { icon(g, ic, PAD + 6, y - FS * .34, FS * .98, c, { lw: 2.3 }); fig(g, l, t, PAD + FS * 1.25, y, FS, ink, { w: 600 }); };
      nw(.16, 10, () => word(ty, "arrow-down", LD, K.blue, K.ink)); nw(.22, 10, () => { if (h < .5) fig(g, EDGE, t, W_ - PAD, ty, FE, K.t3, { al: "right" }); else fig(g, CLK, t, W_ - PAD, ty, FE, K.t2, { al: "right" }); }); nw(.24, -10, () => word(by, "arrow-up", LU, K.green, K.green)); nw(.3, -10, () => say(g, `peak ${mb(PU)}`, W_ - PAD, by, FE, K.t3, { al: "right" }));
    }); rr(g, .5, .5, W_ - 1, H - 1, 14.5, null, { line: C.line, lw: 1 });
    if (t > ON - .5 && t < OFF_ + .5) clip(g, 0, -FT, W_, H + FT, 0, () => ptr(g, t, HAND, { s: PS }));
  } });
  const CLK = follow(clock_, ON - .1, OFF_, .5);
  Object.assign(FILM, { tol: .3, rest: true, mtol: .7 });
}
