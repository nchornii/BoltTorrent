// fold
"use strict";
// More peers for a slow download. Five downloads stand side by side as walls of their peers, as high as they are fast, and one line says what each should have. One leaves a hole: its new peers fall into it
// like bricks and fill it to the line, and then the five are one full channel. Beats (a round of 11 s; cause -> answer -> settle):
//  0.00 four stand over the line, one far below it; 13.4 of 15 MB/s, so there is room                                       still, only its half minute runs out (from 9.2 to 2.0)
//  2.00 the half minute is over: "looking for more peers"; 2.30 three calls go up out of the hole
//  3.25 the first peer lands, then 3.75, 4.125, 4.5, 4.75: each is felt by the neighbours; with the fourth the limit is reached, and the others are pressed down to the line
//  5.00 the five close up, 5.20 the lemon of the new peers runs through all of them: one bar, 15 MB/s (the move of this film)          5.7 still
//  7.50 the lemon goes back to where it came from, the five part · 8.25 the peers leave one after the other, the others rise           9.6 still, and it is the beginning
{
  const D = 11, N = 5, HOLE = 3, LIMIT = 15, FAIR = LIMIT / N, LOW = .6, HIGH = 3.2, LAND = [3.25, 3.75, 4.125, 4.5, 4.75], EACH = (FAIR - LOW) / LAND.length, GONE = LAND.map((_, i) => 8.25 + (LAND.length - 1 - i) * .18);
  const JOIN = 5, FLOOD = 5.2, BACK = 7.5, PART = 7.82, ASK = 2, GAP = PHONE ? 6 : 8, MB = PHONE ? 37 : 38, HEAD = PHONE ? 62 : 58, LINE = HEAD, BASE = LINE + FAIR * MB, H = BASE + (PHONE ? 38 : 40), CELL = U / N;
  const NAMES = PHONE ? ["Arch", "Sintel", "Debian", "Sounds", "Krita"] : ["Arch Linux", "Sintel 4K", "Debian 12.8", "Nature sounds", "Krita 5.2"], WHO = ["198.51.100.17", "203.0.113.61", "192.0.2.118", "203.0.113.7", "192.0.2.33"];
  // the peers of the others: how much of the wall each is
  const WALLS = [[17, 23, 18, 16, 21, 26], [24, 17, 28, 20, 32], [16, 18, 16, 17, 16, 16, 24], null, [21, 30, 17, 25, 28]].map(l => { if (!l) return [1]; const n = l.reduce((a, b) => a + b, 0); return l.map(v => v / n); }), IPS = ["192.0.2.14", "203.0.113.88", "198.51.100.5", "203.0.113.19", "192.0.2.201", "198.51.100.73", "203.0.113.150", "192.0.2.66", "198.51.100.140", "192.0.2.9", "203.0.113.34", "198.51.100.211", "192.0.2.127", "203.0.113.5", "198.51.100.92", "192.0.2.54", "203.0.113.177", "198.51.100.38", "203.0.113.240", "192.0.2.180", "198.51.100.166", "203.0.113.72", "192.0.2.99", "198.51.100.21"];
  const joined = t => spring(t - JOIN, 2.6, .78) - io(t, PART, PART + .36), flood = t => smooth(Math.pow(seg(t, FLOOD, FLOOD + .54), .8)) - io(t, BACK, BACK + .36), under = t => io(t, JOIN + .06, FLOOD + .02) - io(t, PART + .02, PART + .2);
  // what each has: the limit is reached with the fourth peer, and from there on the others give way
  const there = (t, i) => (t >= LAND[i] ? 1 : 0) * (t < GONE[i] ? 1 : 0), have = (n) => LOW + n * EACH, other = n => Math.min(HIGH, (LIMIT - have(n)) / (N - 1));
  const lift = t => LAND.reduce((a, T, i) => a + EACH * (spring(t - T, 5, .8) - spring(t - GONE[i], 3, .9)), 0), rest_ = t => { let v = HIGH; LAND.forEach((T, i) => { v += (other(i + 1) - other(i)) * (spring(t - T, 3, .62) - spring(t - GONE[i] - .05, 2.2, .8)); }); return v; };
  const knock = (t, i) => LAND.reduce((a, T, j) => a + thud(t, T, Math.abs(i - HOLE), 1.5 + .35 * j), 0), clack = t => { const q = t - JOIN - .1; return q <= 0 ? 0 : Math.exp(-10 * q) * Math.sin(24 * q); };
  const fmt = v => v.toFixed(1), sums = [[fmt(4 * HIGH + LOW)], ...LAND.map((T, i) => [T + .03, fmt((N - 1) * other(i + 1) + have(i + 1))]), ...[4, 3, 2, 1, 0].map(i => [GONE[i] + .05, fmt((N - 1) * other(i) + have(i))])], mine = [[fmt(LOW)], ...LAND.map((T, i) => [T + .03, fmt(have(i + 1))]), ...[4, 3, 2, 1, 0].map(i => [GONE[i] + .05, fmt(have(i))])], theirs = [[fmt(HIGH)], [LAND[3] + .05, "3.1"], [LAND[4] + .05, "3.0"], [GONE[4] + .08, "3.1"], [GONE[3] + .08, "3.2"]];
  inner({ title: "Five downloads share a limit of 15 MB/s, and a line shows the 3 MB/s that each should have. One of them gets 0.6. After half a minute it looks for more peers: five of them fall into the hole and fill it to the line, and the five downloads are one full bar of 15 MB/s.", h: H, dur: D, calm: 6.6, draw(g, t, w) {
    const j = joined(t), f = flood(t), gap = GAP * (1 - j), bw = (w - gap * (N - 1)) / N, X = i => i * (bw + gap), top = i => BASE - MB * (i === HOLE ? LOW : rest_(t)) + knock(t, i) + 2.2 * clack(t), rad = lerp(5, 0, clamp(j)), hx = X(HOLE), low = top(HOLE), full = low - MB * lift(t);
    // the four that have what they need, and the one that has not
    clip(g, 0, 0, w, BASE, 12, () => {
      const seam = 1.4 * (1 - clamp(j)); let n = 0; for (let i = 0; i < N; i++) { const y = top(i), all = BASE - y; let b = BASE; WALLS[i].forEach(v => { const bh = all * v; b -= bh; rr(g, X(i) + seam / 2, b + (j > .98 ? 0 : seam / 2), bw - seam + (j > .98 ? .8 : 0), bh - seam + (j > .98 ? .8 : 0), rad, C.up); if (!PHONE) say(g, IPS[n], X(i) + bw / 2, v !== WALLS[i].at(-1) || i === HOLE ? b + bh / 2 + 4 : Math.max(b + bh / 2 + 4, Math.min(LINE + 13.5, b + bh - 4)), 11, C.t3, { al: "center" }); n++; }); }
      if (f > .002) { const y = Math.min(top(0), full), a = lerp(hx, 0, f), b = lerp(hx + bw, w, f); g.fillStyle = C.acc; g.fillRect(a, y, b - a, BASE - y); }
    });
    // the line that all five should reach
    g.fillStyle = C.acc; g.fillRect(0, LINE - .9, w, 1.8); { const k = under(t); if (k > .002 && f <= .002) { g.fillStyle = C.acc; clip(g, 0, LINE, w, BASE - LINE, 12, () => g.fillRect(hx, low - .5, bw + .4, (BASE - low + .5) * k)); } }
    // its new peers
    LAND.forEach((T, i) => { const air = .4, q = t - T; if (q < -air || t > GONE[i] + .5) return; const y0 = -30 - FT, y1 = low - MB * EACH * (i + 1), fall = Math.pow(clamp((q + air) / air), 2), up = into(t, GONE[i], GONE[i] + .42), y = lerp(lerp(y0, y1, fall), y0 - 10, up) - 3 * io(t, GONE[i] - .1, GONE[i]) * (1 - up), bh = MB * EACH, sq = q > 0 ? Math.exp(-14 * q) * Math.cos(26 * q) : 0, one = clamp(j) * (1 - io(t, PART, PART + .2)), side = lerp(1.2, 0, one), wd_ = (bw - 2 * side) * (1 + .035 * sq), hh = (bh - 1.4 * (1 - one)) * (1 - .22 * sq);
      if (f > .98) return; g.save(); g.translate(hx + bw / 2, y + bh); rr(g, -wd_ / 2, -hh, wd_, hh + .4 * one, lerp(5, 0, one), C.acc); const words = (1 - io(t, JOIN - .06, JOIN + .1)) + io(t, PART + .1, PART + .3); if (words > .02) turned(g, 0, -hh / 2, 0, 1, clamp(words), () => { if (PHONE) icon(g, "user", 0, 0, 13, C.onacc, { lw: 2.3 }); else { const l = wd(g, WHO[i], 11.5) + 17; icon(g, "user", -l / 2 + 6, 0, 12, C.onacc, { lw: 2.3 }); say(g, WHO[i], -l / 2 + 17, 4.2, 11.5, C.onacc); } }); g.restore(); });
    hole(g, t, hx + bw / 2, low);
    if (f > .5) { const k = io(t, FLOOD + .2, FLOOD + .5) - io(t, BACK - .02, BACK + .16), y = (LINE + BASE) / 2; clip(g, 0, LINE + 2, w, BASE - LINE - 4, 0, () => { g.save(); g.translate(0, (1 - k) * (BASE - LINE)); const s = PHONE ? 30 : 38, n = wide(g, "15", s, 600, "InterDisplay", -.02), u = wd(g, "MB/s", s * .42, 600), l = n + 7 + u; txt(g, "15", w / 2 - l / 2, y + s * .36, s, C.onacc, { w: 600, track: -.02 }); say(g, "MB/s", w / 2 - l / 2 + n + 7, y + s * .36, s * .42, C.onacc, { w: 600 }); g.restore(); }); }
    // who they are and what they get
    NAMES.forEach((n, i) => { const x = X(i) + bw / 2; say(g, n, x, BASE + 18, PHONE ? 11.5 : 12.8, C.text, { w: 600, al: "center" }); fig(g, (i === HOLE ? mine : theirs).map((e, k) => { const u = PHONE ? "" : " MB/s"; return k ? [e[0], e[1] + u] : [e[0] + u]; }), t, x, BASE + 34, 12, C.t2, { al: "center" }); });
    const s = PHONE ? 12.5 : 13.5, now = wd(g, "00.0", s, 600); fig(g, sums, t, 0, 12, s, C.text, { w: 600 }); say(g, "of 15 MB/s", now + 6.5, 12, s, C.t2); say(g, "3 MB/s for each", 0, LINE - 15, 12, C.acc === LEMON ? C.lime : C.text);
  } });
  // what the hole says: its half minute, then that it looks, and the calls that go up
  function hole(g, t, x, low) {
    const mid = PHONE ? (LINE + low) / 2 : (LINE + low) / 2 - 12, k = (t < LAND[0] ? 1 : 0) + spring(t - 9.3, 2.6, .8), out_ = io(t, LAND[0] - .34, LAND[0] - .12); if (t > LAND[0] && t < 9.3) return; const a = t < LAND[0] ? 1 - out_ : k;
    if (t > ASK + .1 && t < LAND[0]) clip(g, x - CELL / 2, -FT, CELL, low + FT, 0, () => [0, 1, 2].forEach(i => { const q = seg(t, ASK + .15 + i * .13, ASK + .57 + i * .13); if (q <= 0 || q >= 1) return; const y = lerp(mid - 26, -FT - 30, Math.pow(q, 1.4)), l = 20 * io(q, 0, .3); rr(g, x - 1.2 + (i - 1) * 13, y, 2.4, l, 1.2, C.acc); }));
    if (a < .02) return; turned(g, x, mid, 0, clamp(a, 0, 1.1), clamp(a, 0, 1.1), () => {
      const T0 = 9.2 - D, tt = t > 9 ? t - D : t, run = seg(tt, T0, ASK), at_ = i => T0 + (ASK - T0) * i / 3, off = io(t, ASK, ASK + .16), r = 10.5; if (off < 1 || t > 9) { const z = t > 9 ? 1 : 1 - off; g.save(); g.scale(z, z); g.lineCap = "round"; g.strokeStyle = C.track; g.lineWidth = 3; g.beginPath(); g.arc(0, 0, r, 0, TAU); g.stroke(); if (run > .004) { g.save(); g.rotate(-Math.PI / 2); g.strokeStyle = C.text; g.setLineDash([TAU * r, TAU * r]); g.lineDashOffset = TAU * r * (1 - run); g.beginPath(); g.arc(0, 0, r, 0, TAU * .9999); g.stroke(); g.setLineDash([]); g.restore(); } g.restore(); }
      const s = t < 9 ? spring(t - ASK - .1, 2.8, .66) : 0; if (s > .01) turned(g, 0, 0, 0, s, s, () => icon(g, "user-search", 0, 0, 23, C.acc, { lw: 2 }));
      if (!PHONE) { fig(g, t < 9 ? [["slow for"], [ASK + .05, "looking for"]] : "slow for", t, 0, 29, 12, C.text, { al: "center" }); fig(g, [["0 s"], [at_(1), "10 s"], [at_(2), "20 s"], [ASK - .3, "30 s"], [ASK + .09, "more peers"]], tt, 0, 44, 12, C.text, { al: "center" }); }
    });
  }
}
