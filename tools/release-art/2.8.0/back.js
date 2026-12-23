// story
// Good peers come back. The speed is what five peers carry together: their streams run into the window as one trunk, as thick as the speed. One lets go, its stream runs out and it stands hollow; BoltTorrent calls it:
// a line grows towards it a notch a second, and that line is the countdown. Beats (seconds of the film; cause -> answer -> settle):
//  0.00 five streams, 8.4 MB/s                                                                                                      still until 1.4
//  1.50 the thickest lets go: its card springs back and empties, the tail of its stream runs into the window (1.95), the halves of the trunk clap together, 5.0 MB/s         2.4 still
//  2.75 "Reconnecting in 10 s": ten ticks of 0.25 s, the figure and the line are one thing
//  5.00 the line touches: the card fills from there, its stream pours back along the line (5.6) and pushes the trunk apart, 8.4 MB/s          6.0 still
//  7.25 the window is closed: all five run out, the five stand hollow, the window closes round its middle into the program's icon (8.2)       8.3 still
//  9.00 the icon is pressed: the window opens, and in the same breath five lines go out to the same five; they fill, their streams grow into the trunk (10.6)
// 11.50 only now the tracker answers                                                                                                   still, and it is the beginning again
{
  const BIG = { fam: "InterDisplay", w: 600, track: -.03, d: .4, lag: .05 }, D = 13, H = 960, INK_ = "#1b1c1f", CX = 970, CW_ = 420, CH = 150, CY = i => 115 + 182.5 * i, XL = 500, XT = 660, UNIT = 30, N = 5, L0 = 700, WX = 40, WW = 480, WY = 40, WH = 880, MY = 480;
  const PEERS = [["Transmission 4.0.6", "192.0.2.17", "1.4"], ["libtorrent 2.0.10", "192.0.2.81", "1.1"], ["qBittorrent 5.0.3", "203.0.113.24", "3.4"], ["Deluge 2.1.1", "192.0.2.140", "1.9"], ["rqbit 9.1.0", "203.0.113.6", "0.6"]], FULL = PEERS.map(p => +p[2] * UNIT), LANES = [1, 1, 3, 2, 1], RUN = [78, 73, 84, 75, 68];
  const LOSS = 1.5, TICK = 2.75, TOUCH = 5, QUIT = 7.25, OPEN = 9, ASK = [.06, .03, 0, .045, .08], BYE = [.05, .02, 0, .035, .07], REPLY = 11.5;
  const call = OPEN + .34, met = i => call + .24 + ASK[i], PX0 = 726, PL = (CX + 34 - PX0) / 10;
  // how full a peer stands (its own dark), 0…1 with the side it comes from; how far its stream has run out (0 there, 1 gone) or come in; the room it has in the trunk
  const gone = i => i === 2 ? [[LOSS, TOUCH], [QUIT + .06 + BYE[i], met(i)]] : [[QUIT + .06 + BYE[i], met(i)]];
  function peer(t, i) {
    let fill = 1, from = 1, s = 0, room = 1, end = 1, on = true, near_ = true; for (const [a, b] of gone(i)) {
      if (t < a) continue; if (t < b) { const k = io(t, a, a + .3); fill = 1 - k; from = 0; s = lerp(0, L0, Math.pow(seg(t, a + .06, a + .5), 1.7)); on = t < a + .5; room = end = 1 - spring(t - a - .36, 2.6, .74); } else { fill = io(t, b, b + .26); from = 1; const k = seg(t, b + .16, b + .6); s = -L0 * Math.pow(1 - k, 1.25); on = t >= b + .16; const head = s + L0 + FULL[i] * .3, [la, lb] = WAYS[i]; near_ = head > la - 90; room = io(head, la - 55, la + 55); end = io(head, lb - 75, lb + 15); const q = t - b - .52; if (q > 0) { const e = .08 * Math.exp(-9 * q) * Math.sin(21 * q); room += e; end += e; } }
    }
    return { fill, from, s, room, end, on, near_ };
  }
  // the line that calls: from the window to the card; 0 none, 1 it touches
  const line_ = (t, i) => t >= call && t < met(i) + .7 ? out(t, call + ASK[i] * .5, met(i)) : 0;
  // a jolt of the card: let go it springs back to the right, touched it is pushed and comes to its place
  const jolt = (t, i) => { let x = 0; for (const [a, b] of gone(i)) { x += 34 * (spring(t - a, 2.3, .62) - spring(t - b, 2.6, .6)); x -= 9 * io(t, a - .1, a) * (1 - io(t, a, a + .06)); } return x; };
  const strip = (i, y1, d, y2 = y1) => { const x0 = CX + 50, xc = CX - 8, y0 = CY(i), dx = XT - xc, dy = y1 - y0, h = 150, tx = .75 * (dx + dx + 2 * h), ty = .75 * dy, l = Math.hypot(tx, ty), nx = -ty / l * -1, ny = -tx / l, m = Math.abs(nx) < 1e-4 ? 0 : d * (1 - ny) / (.75 * nx); return [x0, y0 + d, xc, y0 + d, xc - h + m, y0 + d, XT + h + m, y1 + d, XT, y1 + d, XL, y2 + d]; };
  const way = (g, p) => { g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(p[2], p[3]); g.bezierCurveTo(p[4], p[5], p[6], p[7], p[8], p[9]); g.bezierCurveTo(p[8] - 60, p[9], p[10] + 60, p[11], p[10], p[11]); };
  // how far along its way each stream meets the others, and how far the window is
  const WAYS = FULL.map((w, i) => { const y1 = MY - FULL.reduce((a, b) => a + b, 0) / 2 + FULL.slice(0, i).reduce((a, b) => a + b, 0) + w / 2, p = strip(i, y1, 0); let l = p[0] - p[2], x = p[2], y = p[3]; for (let k = 1; k <= 60; k++) { const q = k / 60, u = 1 - q, X = u * u * u * p[2] + 3 * u * u * q * p[4] + 3 * u * q * q * p[6] + q * q * q * p[8], Y = u * u * u * p[3] + 3 * u * u * q * p[5] + 3 * u * q * q * p[7] + q * q * q * p[9]; l += Math.hypot(X - x, Y - y); x = X; y = Y; } return [l, l + XT - XL]; });
  film({ title: "The speed of a download is what five peers carry together: five streams run into the window as one. The thickest lets go, the speed falls from 8.4 to 5.0 MB/s. A line grows towards it while it says Reconnecting in 10 s, 9, 8; it touches, and the stream is back. The program is closed and opened, and the same five peers are there before the tracker has answered.", w: FW, h: H, dur: D, calm: 3.9, rest: true, draw(g, t) { ground(g, H, () => {
    const P_ = PEERS.map((_, i) => peer(t, i)), places = k => { const room = P_.map((p, i) => Math.max(0, FULL[i] * p[k])), sum = room.reduce((a, b) => a + b, 0); let y = MY - sum / 2; return [room.map(w => { y += w; return y - w / 2; }), sum]; }, [ty, sumT] = places("room"), [tz, sumZ] = places("end"), inside = (y, sum) => clamp(y, Math.min(MY, MY - sum / 2 + 8), Math.max(MY, MY + sum / 2 - 8));
    // a stream, and what runs in it: squares of the ground's own lemon, so they are seen only where a stream is. The neighbours of one that comes back lie over it until it has pushed them apart
    if (t < OPEN - .4) [2, 1, 3, 0, 4].forEach(i => stream(g, t, i, P_[i], ty[i], tz[i]));
    // after a start the thickest is there first and the others come to its sides: what is not there yet lies under what is
    if (t >= OPEN - .4) { const L = [4, 0, 3, 1, 2], far = i => !(P_[i].on && P_[i].near_), line = (i, here) => call_(g, t, i, P_[i], line_(t, i), inside(ty[i], sumT), inside(tz[i], sumZ), here);
      L.forEach(i => stream(g, t, i, P_[i], ty[i], tz[i], far(i))); L.forEach(i => line(i, far(i)));
      L.forEach(i => { stream(g, t, i, P_[i], ty[i], tz[i], !far(i)); line(i, !far(i)); }); }
    g.setLineDash([]);
    // the ten planks of the countdown: the stream that comes over them takes their place, so they lie before its head only
    if (t > TICK - .02 && t < TOUCH + .5) clip(g, PX0 - 30, MY - 20, Math.max(0, (t > TOUCH + .16 ? CX + 50 - (P_[2].s + L0) - FULL[2] * .3 : 1020) - PX0 + 30), 40, 0, () => { for (let k = 0; k < 10; k++) { const T = TICK + k * .25, q = spring(t - T, 3.6, .62), one = io(t, TOUCH - .02 + (9 - k) * .012, TOUCH + .1 + (9 - k) * .012), w = lerp(PL - 8, PL + 1.5, one) * Math.min(1.12, q), X = PX0 + k * PL; if (q > .02) rr(g, X - 14 * (1 - Math.min(1, q)), MY - 12 * Math.min(1.1, q), w, 24 * Math.min(1.1, q), 6 * (1 - one), INK_); } });
    P_.forEach((p, i) => card_(g, t, i, p)); window_(g, t);
    ptr(g, t, [[6.3, 300, 1010], [QUIT - .35, WX + WW - 40, WY + 56, .85, -.16], [OPEN - .35, 316, 520, .8, .14], [10.2, -90, 660, .7, -.16]], { s: 2.5, press: [QUIT, OPEN], show: q => q > 6.3 && q < 10.2 });
  }); } });
  function stream(g, t, i, p, y1, y2, here = true) {
    const n = LANES[i]; g.strokeStyle = INK_; g.lineCap = "round"; g.lineWidth = p.on && here ? FULL[i] * Math.max(1, p.room) + 1.4 : 0; g.setLineDash([L0, 3 * L0]); g.lineDashOffset = -p.s; way(g, strip(i, y1, 0, y2)); g.stroke();
    for (let k = 0; k < n; k++) { const d = n === 1 ? 0 : (k - (n - 1) / 2) * FULL[i] / n * .94, z = FULL[i] < 20 ? 8 : 14; g.strokeStyle = LEMON; g.lineCap = "butt"; g.lineWidth = p.on && here && p.s < L0 * .8 ? z : 0; g.setLineDash([z, 40 - z]); g.lineDashOffset = -(t / D * RUN[i] + hash(i * 7 + k * 3)) * 40; way(g, strip(i, y1, d, y2)); g.stroke(); }
  }
  // the line that calls: before the head of the stream that comes over it
  function call_(g, t, i, p, c, y1, y2, here) { const head = p.on && p.s < 0 ? p.s + L0 + FULL[i] * .3 : 0; g.strokeStyle = INK_; g.lineCap = "round"; g.lineWidth = here && c > 0 && (!p.on || p.s < -90) ? 15 : 0; g.setLineDash([L0, 3 * L0]); g.lineDashOffset = -Math.max(head, 50 - jolt(t, i) + (1 - c) * (CX - XL + 30)); way(g, strip(i, y1, 0, y2)); g.stroke(); }
  // a peer: dark while it gives, hollow when it let go. What is written stands twice, light on its dark and ink on the lemon, and the edge of the dark parts them
  function card_(g, t, i, p) {
    const x = CX + jolt(t, i), y = CY(i) - CH / 2, [n, ad, v] = PEERS[i], w = CW_ * p.fill, name = c => txt(g, n, 32, 63, 35, c, { fam: "Inter", w: 600, track: -.012 });
    rr(g, x + 2, y + 2, CW_ - 4, CH - 4, 28, null, { line: INK_, lw: 4 });
    if (p.fill < 1) clip(g, x + w, y, CW_ - w, CH, 0, () => { g.translate(x, y); name(INK_); if (i === 2 && t < QUIT) { if (t > LOSS + .14) fig(g, [[""], [LOSS + .26, "Reconnecting in 10 s"], ...Array.from({ length: 9 }, (_, k) => [TICK + k * .25, `Reconnecting in ${9 - k} s`])], t, 32, 113, 34, INK_, { w: 500, d: .17, lag: .02 }); } else nums(g, ad, 32, 112, 27, "#4a4f0c", { w: 500 }); });
    if (p.fill > 0) clip(g, x, y, w, CH, 0, () => { rr(g, x, y, CW_, CH, 30, INK_); g.translate(x, y); name(C.text); nums(g, ad, 32, 112, 27, C.t2, { w: 400 }); nums(g, v + " MB/s", CW_ - 30, 112, 34, C.text, { al: "right", w: 600 }); });
  }
  // the window, and the icon it closes into: its edge closes round its middle, where the speed stands, and the figure turns away like a digit for the bolt
  function window_(g, t) {
    const inn = QUIT + .5, a = spring(t - inn, 1.9, .86) - spring(t - OPEN - .2, 1.8, .82), b = spring(t - inn - .2, 2.1, .84) - spring(t - OPEN - .06, 2.2, .8), S = 164, h = lerp(WH, S, a), w = lerp(WW, S, b), push = P => 0, hit = t2 => { const q = t - t2; return q <= 0 ? 0 : Math.exp(-7 * q) * Math.sin(19 * q); }, dx = 13 * hit(LOSS + .42) - 15 * hit(TOUCH + .52) - 15 * hit(OPEN + 1.1), pr = presses([OPEN], t), z = 1 - .09 * pr, cx = WX + WW / 2 + dx, r = lerp(36, 40, a), turn_ = io(t, inn + .14, inn + .42) - io(t, OPEN + .02, OPEN + .28);
    g.save(); g.translate(cx, MY); g.scale(z, z); g.translate(-cx, -MY); rr(g, cx - w / 2, MY - h / 2, w, h, r, INK_);
    clip(g, cx - w / 2, MY - h / 2, w, h, r, () => {
      const X = WX + dx, back = t > OPEN && t < REPLY, now = t < QUIT || t > OPEN; g.save(); g.translate(X, WY);
      if (h > 420) { g.save(); g.scale(2.1, 2.1); brandName(g, 14, 15, 108); const hot = io(t, QUIT - .35, QUIT - .2) * (1 - io(t, QUIT + .1, QUIT + .3)), q = presses([QUIT], t); if (hot > .01) rr(g, WW / 2.1 - 37, 7, 30, 30, 8, mix(INK_, "#c42b1c", hot)); [["minus", 86, 13], ["square", 54, 11]].forEach(([s, d, k]) => icon(g, s, WW / 2.1 - d, 22, k, C.t2, { lw: 1.9 })); turned(g, WW / 2.1 - 22, 22, 0, 1 - .18 * q, 1 - .18 * q, () => icon(g, "close", 0, 0, 14.5, mix(C.t2, "#ffffff", hot), { lw: 1.9 })); g.fillStyle = C.line; g.fillRect(0, 44, WW, 1); g.restore();
        txt(g, "Tears of Steel", 34, 168, 46, C.text, { w: 600, track: -.014 }); rr(g, 36, 200, 16, 16, 8, LEMON); say(g, "Downloading", 64, 218, 30, C.t2);
        nums(g, "37%", 34, 700, 34, C.text, { w: 600 }); nums(g, "2.4 of 6.6 GB", WW - 34, 700, 30, C.t2, { al: "right" }); meterBar(g, 34, 730, WW - 68, .37, LEMON, 14); g.fillStyle = C.line; g.fillRect(34, 779, WW - 68, 2);
        say(g, "Tracker", 34, 832, 30, C.t3); fig(g, [["replied just now"], [QUIT + .8, "updating…"], [REPLY, "replied just now"]], t, WW - 34, 832, 30, s => s[0] === "u" ? C.t3 : C.text, { al: "right" }); }
      // the middle: the speed, or the bolt
      const my = MY - WY, dy = 230 * turn_, side = (WW - w) / 2; g.translate(side, 0); if (turn_ < .999) { speed_(g, t, my + 40 - dy); fig(g, [["5 peers"], [LOSS + .3, "4 peers"], [TOUCH + .3, "5 peers"], [QUIT + .3, "0 peers"], [OPEN + .9, "5 peers"]], t, 34, my + 98 - dy, 34, C.t2); }
      g.restore();
      if (turn_ > .001) { const s = 112; g.save(); g.translate(cx, MY + 230 * (1 - turn_)); rr(g, -s / 2, -s / 2, s, s, s * .26, LEMON); g.scale(s * .57, s * .57); g.translate(0, -.52); g.fillStyle = INK; g.fill(BRAND.sign); g.restore(); }
    }); g.restore();
  }
// the speed: its digits turn, and where nothing comes any more, or comes again, figure and unit roll as one line: "0 B/s", as the program writes it
  function speed_(g, t, y) {
    const S = 136, h = S * 1.12, put = (v, u, dy) => { const a = 1 - .85 * Math.abs(dy) / h; if (a < .02) return; g.save(); g.globalAlpha *= a; const w = typeof v === "string" ? odo(g, [[v]], 0, 30, y + dy, S, C.text, BIG) : odo(g, v, t, 30, y + dy, S, C.text, BIG); say(g, u, 46 + w, y + dy, 36, C.t2); g.restore(); };
    const T1 = QUIT + .28, T2 = OPEN + 1.02, off = io(t, T1, T1 + .34), on = io(t, T2, T2 + .4); if (off <= 0) return put([["8.4"], [LOSS + .42, "5.0"], [TOUCH + .42, "8.4"]], "MB/s", 0); if (on >= 1) return put("8.4", "MB/s", 0); if (off >= 1 && on <= 0) return put("0", "B/s", 0);
    g.save(); g.beginPath(); g.rect(20, y - S * .86, WW - 20, S * 1.02); g.clip(); put("8.4", "MB/s", h * (off < 1 ? off : 1 - on)); put("0", "B/s", off < 1 ? -h * (1 - off) : -h * on); g.restore();
  }
}
