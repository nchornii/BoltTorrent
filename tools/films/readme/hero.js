"use strict";
// 1. The head: the window one will use, and a hand that uses it. n = seconds of the file (the round's t minus FROM). Lemon is the new torrent and nothing else.
//  0.00  calm window, nothing over it
//  0.40  cause: a link is carried in from the right, over the window's edge        travel .85, rests at 1.25
//  0.93  answer: the rows make room at the top, the near ones first                 .40
//  1.60  let go: the chip falls into the room (.20), stretches to a row (.37), the rows under it give way a little
//  1.72  the address comes apart: its grammar goes, the name walks to the name's place, the hash lies down as the track of the bar      until 2.40
//  2.40  the lemon runs back to the left, uncovers the row and stays as its mark     .56
//  3.00  the speed climbs: figure, newest columns, speed of the row and bar are one series; the white columns duck, the scale grows    until 4.85
//  4.83  the hand rests on the row, 5.20 presses: the tiles fold into the strip, the panel pushes the list narrow, what is in it comes in order      until 6.0
//  6.08  the details stand open; the hand turns once round itself (.75)             hold until 8.05
//  7.68  the hand rests on the cross, 8.05 presses: the panel is gone in .34, list and tiles open behind it    until 8.75; still
//  8.96  the row is lifted (0.40 before it goes; from here on all hangs on GONE, and that on the gap in plan.js), it falls through the list and is out below; the rows close up, columns and figures give back what was its own     calm from 10.4
{
  const TICK = .375, IN = .4, HOLD = 1.25, ROOM = .93, DROP = 1.6, FLY = DROP + .12, DRAIN = 2.4, GO = 3, PRESS = 5.2, CLOSE = PH ? 7.85 : 8.05, FT = .22, N = Math.round(P / TICK), CP = 6.4;
  const Z1 = PH ? Z : 1360 / 900, WX = PH ? LX : 40, WY = PH ? 20 : 40, W2 = PH ? RW : 900, X0 = PH ? 0 : 13, LY0 = PH ? 142 : 265, FOLD = PH ? 53 : 109, LB = PH ? 402 : 577, H2 = PH ? 402 : 619, FHH = Math.round(H2 * Z1 + 2 * WY), R0 = PH ? RW : 887, PUSH = 264, PX = R0 - PUSH + 13;
  const FROMY = WY + (LY0 + RH / 2) * Z1 - RZ / 2, GONE = goT(FROMY, FHH, PLAN.hero) - FROM, LIFT = Math.min(9.2, GONE - .4), AWAY = P - PLAN.hero - FROM, BACK = AWAY - .42;
  const M = [5.2, 12.6, 21.4, 28.3, 31.2], rate = k => k < 5 ? M[Math.max(0, k)] : 31.2 * [.97, 1, .95, .98, 1.01, .96, .99][k % 7], mb = v => v.toFixed(1), sumTo = n => { let s = 0; for (let k = 0; GO + k * TICK < LIFT + .2; k++) s += rate(k) * TICK * seg(n, GO + k * TICK, GO + (k + 1) * TICK); return s; }, SUM = sumTo(LIFT), prog = n => FT * clamp(sumTo(n) / SUM);
  const steps = [[0, 0], [PRESS, 1], [CLOSE, 0]], op = (n, d = 0, f = 1.4, z = .92, d2 = .1, f2 = 1.75, z2 = .95) => chase([[0, 0], [PRESS + d, 1, f, z], [CLOSE + d2 + d * .4, 0, f2, z2]], n), came = (n, d, f = 1.6, z = .92) => spring(n - PRESS - d, f, z);
  // A figure whose digits turn when it changes and which is one piece of text while it rests; the widths are those of the program's own text
  function fig(g, list, t, x, y, size, c, o = {}) {
    const w = o.w || 600, fam = o.fam || "InterDisplay", track = o.track ?? -.012, d = o.d || .4, lag = .04; let i = 0; while (i + 1 < list.length && t >= list[i + 1][0]) i++; const now = i ? list[i][1] : list[0][0], was = i ? (i > 1 ? list[i - 1][1] : list[0][0]) : now, T = i ? list[i][0] : -9; font(g, size, w, fam, track); g.fillStyle = c; g.textAlign = "left"; const wd_ = v => v ? g.measureText(v).width : 0, W1_ = wd_(now), at0 = W_ => o.al === "right" ? x - W_ : x;
    if (was === now || t > T + d + 4 * lag) { g.fillText(now, at0(W1_), y); return W1_; }
    const cut = v => { const m = v.match(/^(\D*)([\d.:]*)(.*)$/), j = m[2].search(/[.:]/); return { pre: m[1], a: j < 0 ? m[2] : m[2].slice(0, j), b: j < 0 ? "" : m[2].slice(j), num: m[2], post: m[3] }; }, A = cut(was), B = cut(now), L_ = Math.max(A.a.length, B.a.length), Rr = Math.max(A.b.length, B.b.length), pa = A.a.padStart(L_) + A.b.padEnd(Rr), pb = B.a.padStart(L_) + B.b.padEnd(Rr), n = L_ + Rr, place = (c_, pad, j) => { const q = j - (L_ - c_.a.length), s_ = c_.pre + c_.num; return wd_(s_.slice(0, c_.pre.length + q + 1)) - wd_(c_.num[q]); };
    const k0 = smooth((t - T) / (d + 2 * lag)), Wn = lerp(wd_(was), W1_, k0), X = at0(Wn), up = parseFloat(B.num.replace(":", ".")) >= parseFloat(A.num.replace(":", ".")) ? 1 : -1, h = size * 1.06; if (B.pre) g.fillText(B.pre, X, y);
    g.save(); g.beginPath(); g.rect(X - 2, y - size * .84, Math.max(wd_(was), W1_) + 6, size * 1.0); g.clip(); for (let j = 0; j < n; j++) { const ca = pa[j], cb = pb[j], xa = ca === " " ? null : place(A, pa, j), xb = cb === " " ? null : place(B, pb, j); if (ca === cb) { if (ca !== " ") g.fillText(ca, X + lerp(xa, xb, k0), y); continue; } const k = smooth(clamp((t - T - (n - 1 - j) * lag) / d)), put = (ch, px, dy) => { g.save(); g.globalAlpha *= clamp(1.05 - Math.abs(dy) / h); g.fillText(ch, X + px, y + dy); g.restore(); }; if (k < 1 && xa !== null) put(ca, lerp(xa, xb ?? xa, k), -up * h * k); if (k > 0 && xb !== null) put(cb, lerp(xa ?? xb, xb, k), up * h * (1 - k)); } g.restore();
    if (B.post) g.fillText(B.post, X + lerp(wd_(A.pre + A.num), wd_(B.pre + B.num), k0), y); return Wn;
  }
  const foldOf = (n, d = .03) => op(n, d, 1.45, .92, .03, 1.9, .95);
  const hide = (g, x, y, w, h, fn) => { if (w <= .3 || h <= .3) return; g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); fn(); g.restore(); }, lerp2 = (a, b, k) => lerp(a, b, k);
  // a shadow of thin sheets
  const sheets = (g, x, y, w, h, r, s, dy, a, c = "#000000", m = 8) => { for (let i = 0; i < m; i++) { const q = (i + .5) / m, G = s * (1 - 2 * q), e = Math.exp(-Math.pow((q - .5) * 3.2, 2)); g.save(); g.globalAlpha *= a * e * 1.62 / m; rr(g, x - G, y - G + dy, w + 2 * G, h + 2 * G, r + G, c); g.restore(); } };

  // ---- the hand (in the program's pixels, 0,0 is the window's corner) -------------------------------------------------------------------------
  const HAND = PH ? [[IN, 660, 400], [HOLD, 291, LY0 + 31, HOLD - IN, .1], [2.6, 182, 300, .85, -.2], [PRESS - .37, 180, LY0 + 34, .8, .18], [5.98, 96, 356, .7, -.2], [CLOSE - .37, W2 - 27, 124, .73, .18], [8.86, W2 + 14, -60, .72, -.16]] : [[IN, 1420, 560], [HOLD, 660, 296, HOLD - IN, .1], [2.6, 346, 431, .86, -.2], [PRESS - .37, 309, 294, .8, .2], [CLOSE - .37, 859, 91, .8, -.14], [9.12, 1010, -70, .8, -.16]], pos = n => path2(HAND, n);
  const lean = n => { const [x] = pos(n), [u] = pos(n - .07); return clamp((x - u) * .0011, -.075, .075); };
  // ---- the address: a chip in the hand, then a lemon row -----------------------------------------------------------------------------------------
  const A1 = "magnet:?dn=", A2 = PH ? "&xt=" : "&xt=urn:btih:", HASH = PH ? "9f3c61d0" : "9f3c61d07ab8", HL = HASH.length - 1, CS = PH ? 11.8 : 14, CH = PH ? 38 : 40, CK = PH ? 1 : 1.16, soft = a => mix(LEMON, C.ink, a);
  let CWID = 0; const chipW = g => CWID || (CWID = (PH ? 40 : 58) + wd(g, A1, CS) + wd(g, W1 + "+" + W2_, CS, 600) + wd(g, A2 + HASH, CS));
  function strip(g, n, R) {
    const w0 = chipW(g), kx = smooth(seg(n, DROP + .05, DROP + .42)), ky = into(n, DROP, DROP + .2), s = lerp(CK, 1, ky), [px, py] = pos(Math.min(n, DROP)), a = n < DROP ? lean(n) : 0, gx = .955, gy = .62;
    const x = lerp(px - gx * w0 * CK, X0, kx), y = lerp(py - gy * CH * CK, LY0, ky), w = lerp(w0 * CK, R - X0, kx), h = lerp(CH * CK, RH, ky), r = lerp(12 * CK, 0, kx), d = io(n, DRAIN, DRAIN + .56), low = smooth(seg(d, .6, 1)), edge = Math.max(3, w * (1 - d)), up = 1 - ky;
    g.save(); g.translate(px, py); if (a) g.rotate(a); g.translate(x - px, y - py); if (up > .01) sheets(g, 0, 0, w, h, r, 20, 13, .7 * up);
    const paint = () => { rr(g, 0, 12 * low, edge, h - 24 * low, low > 0 ? lerp(r, 1.5, low) : r, LEMON); n < DROP ? words(g, n, h, s) : clip(g, 0, 0, edge, h, r, () => words(g, n, h, s)); };
    kx > .9 && !PH ? clip(g, X0 - x, LY0 - y, R - X0, RH + 40, 15, paint) : paint(); g.restore();
  }
  function words(g, n, h, s) {
    const q = io(n, FLY, FLY + .52), S = lerp(CS * s, 13.5, q), by = lerp(h / 2 + CS * s * .356, 22, q), x0 = (PH ? 14 : 18) * s, w = (v, b = 500) => wd(g, v, CS, b) * s, a1 = w(A1), a2 = w(A2), nm = v => wd(g, v, S, 600), gone = smooth(seg(n, FLY - .02, FLY + .3)), nx = lerp(x0 + a1, TX, q), plus = nm("+"), gap = nm(" ") + .3, n1 = nm(W1), ink = soft(.6), pw = lerp(plus, gap, gone), end = nx + n1 + pw + nm(W2_);
    if (gone < 1) { const l = lerp(x0, nx, gone); hide(g, l, 0, nx - l, h, () => say(g, A1, nx - a1, by, CS * s, ink)); hide(g, end, 0, a2 * (1 - gone), h, () => say(g, A2, end, by, CS * s, ink)); }
    say(g, W1, nx, by, S, C.ink, { w: 600 }); say(g, W2_, nx + n1 + pw, by, S, C.ink, { w: 600 }); if (gone < .98) turned(g, nx + n1 + pw / 2, by - S * .3, 0, 1 - gone, 1 - gone, () => say(g, "+", 0, S * .3, S, ink, { al: "center", w: 600 }));
    const pitch = BARW(0) / HASH.length, bx = BARX(R0 - X0, 0), hx = x0 + a1 + w(W1 + "+" + W2_, 600) + a2; if (n < FLY + .02) return say(g, HASH, hx, h / 2 + CS * s * .356, CS * s, ink); let cx = hx; [...HASH].forEach((ch, i) => {
      const cw = w(ch), T = FLY + .02 + (HL - i) * .2 / HL, e = io(n, T, T + .5), X = lerp(cx + cw / 2, bx + pitch * (i + .5), e), Y = lerp(h / 2, BARY, e) - Math.sin(Math.PI * e) * 5, flat = smooth(seg(e, .52, .9)); cx += cw;
      if (flat < .98) turned(g, X, Y, 0, 1, 1 - .92 * flat, () => say(g, ch, 0, CS * s * .356, CS * s, ink, { al: "center" })); if (flat > .25) { const ww = lerp(5, pitch + .3, smooth(seg(e, .74, 1))); rr(g, X - ww / 2, Y - 3, ww, 6, e > .98 ? 0 : 2.5, soft(.26)); } });
  }

  // ---- the rows ------------------------------------------------------------------------------------------------------------------------------------
  // k = 1: narrow, the details are open
  const BARY = PH ? 37 : 26, BARW = k => PH ? BW : lerp(205, 100, k), BARX = (w, k) => PH ? w - 12 - BW : w - 190 - BARW(k), narrow = w => clamp((R0 - X0 - w) / PUSH);
  const mbar = (g, x, w, f, c, tr) => clip(g, x, BARY - 3, w, 6, 3, () => { g.fillStyle = tr; g.fillRect(x, BARY - 3, 210, 6); if (f > 0) { g.fillStyle = c; g.fillRect(x, BARY - 3, w * f, 6); } });
  const L = PH ? [["Arch Linux", "861 MB of 1.3 GB", "", .645, "", "↓ 5.1 MB/s", DOWN], ["OpenStreetMap", "882 MB of 3.9 GB", "", .22, "", "↓ 1.8 MB/s", DOWN], ["Kdenlive lessons", "447 MB of 6.2 GB", "", .07, "", "↓ 1.0 MB/s", DOWN], ["Nature sounds", "378 MB of 922 MB", "", .41, "", "paused", "circle-pause", "t2"], ["Sintel 4K", "sent 3.1 GB of 8.8 GB", "", .355, "", "↑ 639 KB/s", UPL, "", 1]] : [["Arch Linux 2026.12.01", "861 MB of 1.3 GB · 1 min left · 22 peers", "Linux", .645, "64%", "↓ 5.1 MB/s", DOWN], ["OpenStreetMap — Europe extract", "882 MB of 3.9 GB · 28 min left · 9 peers", "", .22, "22%", "↓ 1.8 MB/s", DOWN], ["Kdenlive — editing lessons", "447 MB of 6.2 GB · 1 h 34 min left · 6 peers", "Video", .07, "7%", "↓ 1.0 MB/s", DOWN], ["Fedora Workstation 43 Live", "2.4 GB, not started yet", "Linux", 0, "0%", "1st in line", WAIT, "t2"], ["Freesound — nature sounds", "378 MB of 922 MB", "", .41, "41%", "paused", "circle-pause", "t2"], ["Godot 4.5 — demo projects", "downloaded · sent 140 MB of 3.4 GB · 2 peers", "Linux", .04, "0.08×", "↑ 249 KB/s", UPL, "", 1], ["Sintel 4K", "downloaded · sent 3.1 GB of 8.8 GB · 3 peers", "Video", .355, "0.7×", "↑ 639 KB/s", UPL, "", 1]];
  function other(g, [nm, sub, tg, f, pc, sp, si, sc, seed], w) {
    const k = narrow(w); g.fillStyle = C.card; g.fillRect(0, 0, w, RH); icon(g, si, 23, 26, 18, C[sc] || C.fill); say(g, nm, TX, 22, 13.5, C.text, { w: 600 }); if (tg) tag(g, tg, TX + wd(g, nm, 13.5, 600) + 8, 17.6); say(g, sub, TX, 40.6, 12, C.t2, { w: 400, track: -.002 });
    mbar(g, BARX(w, k), BARW(k), f, si === "circle-pause" ? C.dim : C.fill, seed ? C.line2 : C.track); if (pc) say(g, pc, w - 131, 30.4, 12.6, C.t2, { al: "right" }); say(g, sp, w - 13, PH ? 22.4 : 30.4, 12.6, /[↓↑]/.test(sp) ? C.text : C.t2, { al: "right" }); if (nm !== "Sintel 4K") { g.fillStyle = C.line; g.fillRect(0, RH - .5, w, 1); }
  }
  const every = (a, b, d) => { const l = []; for (let x = a; x < b; x += d) l.push(x); return l; }, STEPS = [...[GO + .72, GO + 1.3, GO + 1.8], ...every(PRESS + .8, CLOSE + .3, .75), CLOSE + .6], PCT = [["0%"], ...STEPS.map((T, i) => [T, Math.round(100 * (i === STEPS.length - 1 ? FT : prog(T))) + "%"])], GOT = [["0.0"], ...[.1, .2, .3, .4].map(v => [every(GO, P, .02).find(q => SIZE * prog(q) >= v - .05) || LIFT, v.toFixed(1)])].map((e, i) => i ? [Math.max(e[0], GO + .5), `${e[1]} of ${SIZE} GB${PEER(21)}`] : [`${e[0]} of ${SIZE} GB${PEER(21)}`]);
  const STEPM = [0, 2, 4], SPEED = [["↓ 0.0 MB/s"], ...STEPM.map(i => [GO + i * TICK, `↓ ${mb(M[i])} MB/s`])];
  // its row; c: how far it has grown into the traveller of the other pictures
  function mine(g, n, w, c) {
    const k = narrow(w); if (n > DRAIN + .5) { g.beginPath(); g.roundRect(0, 12, 3, 28, 1.5); g.fillStyle = LEMON; g.fill(); } icon(g, DOWN, 23, 26, 18, LEMON); say(g, NAME, TX, 22, 13.5, C.text, { w: 600 }); fig(g, GOT, n, TX, 40.6, 12, C.t2, { w: 400, fam: "Inter", track: -.004 });
    const bw = lerp(BARW(k), BW, c), bx = PH ? BARX(w, k) : lerp(BARX(w, k), w - 12 - 92 - 13 - BW, c); mbar(g, bx, bw, prog(n), LEMON, C.track); const z = PH ? 0 : 1 - smooth(c * 2.2); if (z > .02) hide(g, w - 172, 14, 42, 24, () => fig(g, PCT, n, w - 131, 30.4 + 24 * (1 - z), 12.6, C.t2, { al: "right", w: 500, fam: "Inter", track: -.004, d: .36 })); fig(g, SPEED, n, w - lerp(13, 12, c), PH ? 22.4 : 30.4, 12.6, C.text, { al: "right", w: 500, fam: "Inter", track: -.004 });
  }
  // how far each row under it has made room: before it comes, a little more when it lies down, and up again when it has gone
  const roomOf = (i, n) => spring(n - ROOM - i * .03, 1.9, .84) - spring(n - GONE - .2 - i * .035, 1.9, .86) + .09 * Math.exp(-9 * Math.max(0, n - DROP - .2 - i * .025)) * Math.sin(15 * Math.max(0, n - DROP - .2 - i * .025));

  // ---- the tiles and the strip -------------------------------------------------------------------------------------------------------------------------
  const PEAK = 8.5, BASE = [.62, .66, .58, .7, .74, .8, .72, .68, .84, .9, .86, .78, .82, .94, 1, .92, .88, .76, .8, .7, .64, .6, .5, .54, .46, .58, .66, .74, .78, .7, .72, .64], UPB = [.62, .56, .7, .66, .8, .84, .76, .9, .96, .88, .8, .72, .6, .64, .7, .78, .86, .8, .74, .66, .7, .58, .5, .56, .44, .4, .5, .46, .54, .62, .58, .66], mod = k => ((k % N) + N) % N;
  // the scale of the chart: the highest column is 1
  const scale = n => chase([[0, 1], ...M.map((m, i) => [GO + i * TICK, PEAK / Math.max(PEAK, 7.9 + m + .4), 2.1, .95]), [BACK, 1, 1.7, .95]], n), sunk = n => 1 - spring(n - BACK, 2, 1);
  const flow = (g, x, y, w, h, n, p, k0, k1, val, c, sc = 1) => { g.save(); g.translate(x + w - n / TICK * p, y + h); g.scale(1, h / 40 * sc); g.beginPath(); for (let k = k0; k < k1; k++) { const v = 40 * val(k); g.roundRect(k * p, -v, p * .76, v, 1.2); } g.fillStyle = c; g.fill(); g.restore(); };
  // lemon columns from k0 on: the settled ones are one path behind an edge that walks with them, only the newest two grow by themselves. val(k): of 40, sc: the scale, up(k): how far it has grown
  function lemons(g, n, x, y, w, h, p, k0, k1, val, sc, up) {
    const at = k => x + w - (n / TICK - k) * p, kc = clamp(Math.floor(n / TICK) - 1, k0, k1); if (kc > k0) hide(g, x, y - 2, at(kc) - x - .05 * p, h + 2, () => { g.save(); g.translate(at(0), y + h); g.scale(1, h / 40 * sc); g.beginPath(); for (let k = k0; k < k1; k++) { const v = 40 * val(k); g.roundRect(k * p, -v, p * .76, v, 1.2); } g.fillStyle = LEMON; g.fill(); g.restore(); });
    for (let k = kc; k < Math.min(k1, n / TICK); k++) { const v = h * val(k) * sc * up(k); if (v > .3) rr(g, at(k), y + h - v, p * .76, v, 1.2, LEMON); }
  }
  function chart(g, n, x, y, w, h) {
    clip(g, x, y, w, h, 1.5, () => { flow(g, x, y, w, h, n, CP, -41, N + 1, () => 1, C.barBg); const sc = scale(n), sk = sunk(n), born = k => { const b = BASE[mod(k)], v = b + rate(k - GO / TICK) / PEAK, q = spring(n - k * TICK + .02, 2.2, .86); return (b * .9 + (v - b * .9) * q) / v; };
      if (sk > .02) lemons(g, n, x, y, w, h, CP, GO / TICK, Math.floor(BACK / TICK) + 1, k => BASE[mod(k)] + rate(k - GO / TICK) / PEAK, Math.min(sc, n > PRESS ? PEAK / 39.5 : 9) * sk, born);
      flow(g, x, y, w, h, n, CP, -41, N + 1, k => BASE[mod(k)], C.bar, sc); });
  }
  const DOWNS = [["7.9"], ...STEPM.map(i => [GO + i * TICK, mb(7.9 + M[i])]), [BACK, "7.9"]], LEFT = [["1:34"], [GO, "1:36"], [BACK, "1:34"]], TODAY = [["18.7"], [GO + 1.5, "18.8"], [PRESS + 1.55, "18.9"], [CLOSE + .6, "19.1"], [BACK, "18.7"]];
  const word = (s, a, b, id) => (g, n) => {};
  function tiles(g, n, R) {
    const f = foldOf(n, .02), h = lerp(157, 47, f), sx = (R - X0) / (R0 - X0), T = [[13, 285], [308, 190], [508, 190], [708, 179]], card = (x, w) => rr(g, x, 56, w, h, 15, C.card, { line: C.line, lw: 1 }), F = clamp(f);
    if (F < .995) for (let i = 3; i > 0; i--) card(X0 + (T[i][0] - X0) * sx, T[i][1] * sx); card(X0, lerp(285 * sx, R - X0, clamp(op(n, 0, 2.3, 1, .16, 2, 1))));
    clip(g, X0, 56, R - X0, h, 15, () => { g.save(); g.translate(0, 56);
      const k = i => op(n, .02 + i * .035, 1.6, .94, .07, 2.2, .96), kx = i => op(n, .02 + i * .035, 1.6, .94, .0, 3, 1), ky = i => op(n, .08 + i * .035, 1.6, .94, .05, 1.9, .95), up = -56 * smooth(clamp(op(n, .0, 1.7, .95, .17, 2.3, 1) * 1.25)), inT = (i, fn) => hide(g, at0(i) - 1, 1 - up, T[i][1] * sx - 14, 60, fn), big = (list, u, i, x0, y0, s0, x1) => { const q = k(i), S = lerp(s0, 19.5, q), x = lerp(x0, x1, i === 3 ? op(n, .02 + i * .035, 1.6, .94, .08, 3.5, 1) : kx(i)), y = lerp(y0, 31, i === 3 ? op(n, .08 + i * .035, 1.6, .94, -.02, 2.7, 1) : ky(i)), w = fig(g, list, n, x, y, S, C.text, { track: .004, d: .42 }); say(g, u, x + w + lerp(7, 5, q), y, lerp(13.6, 12.6, q), C.t2); }, small = (nm, i, x, o = {}) => { const e = clamp(op(n, .3 + i * .04, 2.4, .8, -.02, 3, 1)); if (e > .02) turned(g, x, o.y || 24.5, 0, e, e, () => icon(g, nm, 0, 0, o.s || 15, C.t2, { lw: o.lw || 2 })); };
      const at0 = i => X0 + (T[i][0] - X0) * sx + 14;
      if (F < .99) { g.save(); g.translate(0, up); say(g, "Download", 27, 27, 13, C.text, { w: 600 }); const px = X0 + 285 * sx - 80; rr(g, px, 13, 66, 20, 6, C.up); say(g, "30 min", px + 8, 27, 12, C.t2); icon(g, "chevron-down", px + 55, 23.4, 10, C.t2, { lw: 2.2 }); say(g, "Upload", at0(1), 27, 13, C.text, { w: 600 }); inT(1, () => say(g, "2 seeding", at0(1), 47, 12, C.t3)); say(g, "Queue", at0(2), 27, 13, C.text, { w: 600 }); inT(2, () => fig(g, [["3 downloading · 1 waiting"], [DROP + .3, "4 downloading · 1 waiting"], [BACK, "3 downloading · 1 waiting"]], n, at0(2), 47, 12, C.t3, { w: 500, fam: "Inter", track: -.006 })); hide(g, at0(3) - 1, 35.5 - up, T[3][1] * sx - 14, 20, () => say(g, "received since midnight", at0(3), 47, 12, C.t3)); g.restore();
        // what stands low is covered by the edge that comes up
        const m = 1 - smooth(clamp(f * 1.7)); clip(g, at0(1), 104, 162, 40, 1.5, () => { flow(g, at0(1), 104, 162, 40, n, 162 / 24, -25, N + 1, () => 1, C.barBg); flow(g, at0(1), 104, 162, 40, n, 162 / 24, -25, N + 1, q => UPB[mod(q)], C.bar); }); meterBar(g, at0(2), 117, 160, .16, C.fill, 6); say(g, "Then: nothing", at0(2), 141, 12, C.t2); icon(g, "chevron-down", at0(2) + 84, 137.5, 10, C.t2, { lw: 2.2 });
        WEEK0.forEach(([s, e], i) => { const x = at0(3) + 1 + i * 22.8, last = i === 6; rr(g, x, 106, 10, 23, 1.5, C.barBg); if (e) rr(g, x, 129 - 23 * e, 10, 23 * e, 1.5, last ? C.barLast : C.dim); say(g, s, x + 5, 141.4, 10.4, last ? C.text : C.t3, { al: "center" }); }); }
      const q0 = op(n, .0, 1.8, .95, .22, 2, .95), q1 = op(n, .11, 1.6, .93, -.02, 2.3, .97), cx = lerp(27, 137, q0), cw = lerp(256, CP * 14, q0); chart(g, n, cx, lerp(104, 13, q1), cw, lerp(40, 21.6, q1));
      small("arrow-down", 0, 35); small("arrow-up", 1, 246); small("chevron-down", 2, 434, { s: 10, lw: 2.2 }); small("chevrons-down", 3, 606);
      big(DOWNS, "MB/s", 0, 27, 82, 50, 47); big([["1.1"]], "MB/s", 1, at0(1), 84, 33, 257); big(LEFT, "h left", 2, at0(2), 84, 33, 341); const qx = op(n, .05, 1.9, .95, .07, 3.4, 1), qy = op(n, .2, 1.7, .95, 0, 2.2, .95); say(g, "Today", lerp(at0(3), 456, qx), lerp(27, 31, qy), lerp(13, 12.6, qx), mix(C.text, C.t2, clamp(qy)), { w: 600 }); big(TODAY, "GB", 3, at0(3), 84, 33, 498); g.restore(); });
  }
  function bar(g, n, R) {
    const k = op(n, .05, 1.5, .92), q = clamp(k), y = 240 - FOLD * foldOf(n), r = R, cnt = (l, x) => fig(g, l, n, x, y + 4.5, 12.2, C.t3, { al: "right", w: 500, fam: "Inter" });
    viewSwitch(g, 13, y); rr(g, 81, y - 13, 50, 26, 13, C.pill); say(g, "All", 92, y + 4.5, 12.6, C.pillInk); fig(g, [["7"], [DROP + .3, "8"], [BACK, "7"]], n, 119.2, y + 4.5, 12.2, C.pillN, { al: "right", w: 500, fam: "Inter" });
    // Active, Stopped and Completed go into More: the narrow line has no room for them (header.rs, `fit`)
    const e = io(n, PRESS + .04, PRESS + .22) * (1 - io(n, CLOSE + .32, CLOSE + .5)), tagx = lerp(408, 220, k); hide(g, 134, y - 13, tagx - 144, 26, () => { g.save(); g.translate(0, -26 * e); say(g, "Active", 142.4, y + 4.5, 12.6, C.t2); cnt([["3"], [DROP + .3, "4"], [BACK, "3"]], 192.8); say(g, "Stopped", 216, y + 4.5, 12.6, C.t2); say(g, "2", 278.4, y + 4.5, 12.2, C.t3, { al: "right" }); say(g, "Completed", 301.6, y + 4.5, 12.6, C.t2); say(g, "2", 377.6, y + 4.5, 12.2, C.t3, { al: "right" }); g.restore(); if (e > .01) { say(g, "More", 142.4, y + 4.5 + 26 * (1 - e), 12.6, C.t2); icon(g, "chevron-down", 184, y + .5 + 26 * (1 - e), 10, C.t2, { lw: 2.2 }); } }); icon(g, "tag", tagx, y, 16, C.t2);
    icon(g, "list-filter", r - lerp(426, 332, k), y, 16.5, C.t2); const sx = r - lerp(406, 312, k); rr(g, sx, y - 15, 148, 30, 9, C.up); icon(g, "search", sx + 17, y, 14, C.t2); say(g, "Find in the list", sx + 32, y + 4.5, 12.6, C.t3);
    const tx = r - lerp(224.4, 136, k); icon(g, "telescope", tx, y, 16.5, C.t2); hide(g, tx + 12, y - 12, 90 * (1 - e), 24, () => say(g, "Find torrents", tx + 15.4, y + 4.5, 12.6, C.t2, { w: 600 })); icon(g, "rss", r - 102, y, 15.5, C.t2); rr(g, r - 82, y - 16, 82, 32, 16, C.acc); icon(g, "plus", r - 58, y, 15, C.onacc, { lw: 2.4 }); say(g, "Add", r - 44, y + 4.7, 13.4, C.onacc, { w: 600 });
  }

  // ---- the details -------------------------------------------------------------------------------------------------------------------------------------
  function panel(g, n, R) {
    const gone = Math.pow(seg(n, CLOSE, CLOSE + .34), 1.8), x = PH ? R : n < CLOSE + .1 ? R + 13 + gone * 300 : PX + gone * 300, y0 = PH ? LY0 - FOLD * foldOf(n) : 56, w = PH ? W2 : PUSH - 13, h = LB - (PH ? 89 : 56); if (n < PRESS || x > W2 - .5 && PH || x > W2 + 2) return; const ph = h;
    g.save(); g.translate(x, y0); if (PH) { g.fillStyle = C.card; g.fillRect(0, 0, w, ph); g.fillStyle = C.line; g.fillRect(-.5, 0, 1, ph); } else rr(g, 0, 0, w, ph, 15, C.card, { line: C.line, lw: 1 }); clip(g, PH ? 0 : 1, PH ? 0 : 1, w - (PH ? 0 : 2), ph - (PH ? 0 : 2), PH ? 0 : 14, () => {
      const part = (i, fn) => { const c = came(n, .15 + i * .045, 1.5, .9); if (c < .02) return; g.save(); g.translate((1 - c) * 70, 0); fn(); g.restore(); }, foot = PH ? ph : ph - 64;
      part(0, () => { say(g, "DETAILS · VIDEO", 16, 33.5, 11, C.t2, { w: 500, track: .012 }); icon(g, "external-link", w - 61, 29.6, 15, C.t2); const pr = press(n, CLOSE); turned(g, w - 31.4, 29.6, 0, 1 - .14 * pr, 1 - .14 * pr, () => { const hv = io(n, CLOSE - .3, CLOSE - .14); if (hv > .02) rr(g, -13, -13, 26, 26, 8, mix(C.card, "#3d3e44", hv)); icon(g, "close", 0, 0, 15, mix(C.t2, C.text, hv), { lw: 2 }); }); });
      part(1, () => { say(g, NAME, 16, 69, 17, C.text, { w: 600, track: -.012 }); rr(g, 13.5, 82.5, 13, 13, 6.5, "#4d5024"); rr(g, 16, 85, 8, 8, 4, LEMON); say(g, "Downloading", 31, 93.8, 13, C.text, { w: 600 }); say(g, "·  ↓ 31.2 MB/s", 119, 93.8, 13, C.t2); });
      part(2, () => { const pw = fig(g, PCT.map(e => e.map(v => typeof v === "string" ? v.replace("%", "") : v)), n, 15, 144, 44, C.text, { track: -.02, d: .46 }); say(g, "%", 15 + pw + 4, 144, 18, C.t2, { w: 600 }); });
      part(3, () => { say(g, "1 min", PH ? 118 : 109, 130.4, 14.3, C.text, { w: 600 }); say(g, "left", PH ? 118 : 109, 145.6, 11.8, C.t2); fig(g, GOT.map(e => e.map(v => typeof v === "string" ? v.slice(0, 3) + " GB" : v)), n, PH ? 186 : 168, 130.4, 14.3, C.text, { fam: "Inter", track: -.006 }); say(g, `of ${SIZE} GB`, PH ? 186 : 168, 145.6, 11.8, C.t2); });
      part(4, () => { ["General", "Peers", "Options", "More"].forEach((s, i) => say(g, s, [16, 75, 122.6, 181.6][i], 172.8, 13, i ? C.t2 : C.text, { w: i ? 500 : 600 })); icon(g, "chevron-down", 224, 169, 11, C.t2, { lw: 2.2 }); }); g.fillStyle = C.line; g.fillRect(0, 184.5, w, 1); part(4, () => { const u = came(n, .5, 1.8, .95); if (u > .01) { g.fillStyle = LEMON; g.fillRect(16, 183.4, 48 * u, 1.8); } });
      clip(g, 0, 186, w, foot - 186, 0, () => {
        part(5, () => { say(g, "Download", 16, 214.4, 13.5, C.text, { w: 600 }); rr(g, 16, 228, w - 32, 24.8, 8, C.up); rr(g, 17.5, 229.5, 57, 21.8, 6.5, "#3b3c42"); ["30 min", "Day", "Week", "Month"].forEach((s, i) => say(g, s, (PH ? [46, 119, 193, 264] : [46, 101, 153, 205])[i], 245, 12.4, i ? C.t2 : C.text, { al: "center" })); });
        part(6, () => { const cw = w - 32, y = PH ? 257 : 263, hh = PH ? 46 : 54, p = 7.35; g.save(); g.setLineDash([5.8, 1.55]); g.beginPath(); g.moveTo(16, y + hh - .5); g.lineTo(16 + cw, y + hh - .5); g.strokeStyle = C.line; g.lineWidth = 1; g.stroke(); g.restore(); clip(g, 16, y, cw, hh, 0, () => lemons(g, n, 16, y, cw, hh, p, GO / TICK, Math.floor((CLOSE + .4) / TICK), k => rate(k - GO / TICK) / 32, spring(n - PRESS - .42, 1.6, .86), k => spring(n - k * TICK + .02, 2.2, .86))); if (!PH) [["30 min ago", 16, "left"], ["15", w / 2 + 10, "center"], ["now", w - 16, "right"]].forEach(([s, q, al]) => say(g, s, q, 334.4, 11.2, C.t3, { al })); });
        if (!PH) part(7, () => { say(g, "Location", 16, 373, 13.5, C.text, { w: 600 }); g.fillStyle = C.line; g.fillRect(16, 386, w - 32, 1); say(g, "Folder", 16, 406, 12.6, C.t2); say(g, "D:\\Films\\Caminandes", 16, 427.4, 12.6, C.text); icon(g, "folder-open", w - 66, 423, 15, C.t2); icon(g, "copy", w - 31, 423, 14, C.t2); g.fillStyle = C.line; g.fillRect(16, 442, w - 32, 1); }); rr(g, w - 7, 190, 3.4, 78, 1.7, "#45464c"); });
      g.fillStyle = C.line; g.fillRect(0, foot, w, 1); const by = foot + 32; if (!PH) part(8, () => { rr(g, 16, by - 20, 40, 40, 20, "#323336"); icon(g, "folder-open", 36, by, 16, C.text); rr(g, 63, by - 20, w - 63 - 63, 40, 20, "#3d3e41"); rr(g, 67.5, by - 15.5, 31, 31, 15.5, "#ececee"); icon(g, "pause", 83, by, 14, "#1b1c1f", { lw: 2.2 }); say(g, "Pause", 108, by + 4.8, 13.6, C.text, { w: 600 }); rr(g, w - 56, by - 20, 40, 40, 20, "#323336"); icon(g, "ellipsis", w - 36, by, 16, C.text, { lw: 2.4 }); });
    }); g.restore();
  }

  // ---- what the phone sees of the window: its bar, the speed with its chart, the list ----------------------------------------------------------------------
  function pocket(g, n) {
    const f = foldOf(n), fx = foldOf(n, .0); brandName(g, 14, 14.5, 108); [["minus", RW - 70, 14], ["square", RW - 44, 11], ["close", RW - 19, 14]].forEach(([s, x, z]) => icon(g, s, x, 21.5, z, C.t2, { lw: 1.9 })); g.fillStyle = C.line; g.fillRect(0, 42.5, RW, 1);
    clip(g, 0, 43, RW, 99 - FOLD * f, 0, () => { say(g, "Download", 14, 66 - 40 * f, 13, C.text, { w: 600 }); const e = clamp(op(n, .3, 2.4, .8, -.02, 3, 1)); if (e > .02) turned(g, 21, 66.5, 0, e, e, () => icon(g, "arrow-down", 0, 0, 15, C.t2)); const S = lerp(42, 21, f), x = lerp(13, 34, fx), y = lerp(118, 73.5, f), w = fig(g, DOWNS, n, x, y, S, C.text, { track: .004, d: .42 }); say(g, "MB/s", x + w + lerp(7, 5, f), y, lerp(13.6, 12.6, f), C.t2); chart(g, n, RW - 14 - 23 * CP, lerp(62, 53, f), 23 * CP, lerp(62, 26, f)); }); g.fillStyle = C.line; g.fillRect(0, LY0 - FOLD * f - .5, RW, 1);
  }
  // ---- the window -----------------------------------------------------------------------------------------------------------------------------------------
  function frameOf(g, n) {
    titleBar(g, W2, { count: n > DROP + .3 && n < BACK ? "4" : "3" }); rr(g, 349.5, 8.5, 114, 27, 9, null, { line: C.line, lw: 1 }); icon(g, "command", 367, 22, 14, C.t3); say(g, "Commands", 382, 26.6, 12.8, C.t3);
    const y = H2 - 28; g.fillStyle = C.line; g.fillRect(0, y - .5, W2, 1); icon(g, "users", 23, y + 14, 11.5, C.t2); say(g, "peers", 32.5, y + 18.4, 12.2, C.t2); fig(g, [["42"], [GO, "63"], [BACK, "42"]], n, 69.5, y + 18.4, 12.2, C.t2, { w: 500, fam: "Inter" }); say(g, "session ↓ 9.8 GB ↑ 6.2 GB", 103, y + 18.4, 12.2, C.t2); say(g, "412 GB free on D:", W2 - 83, y + 18.4, 12.2, C.t2, { al: "right" }); icon(g, "scroll-text", W2 - 52, y + 14, 12, C.t2); say(g, "Log", W2 - 40, y + 18.4, 12.2, C.t2);
  }
  film({ title: "A link is carried into the window of BoltTorrent and let go over the list. The address comes apart and becomes a row, the speed climbs in the graph, the row is pressed and its details open beside the list. Then they close, and the row falls out of the window, down the page.", w: FW, h: FHH, dur: P, from: FROM, calm: 8.4, tol: .36, rest: true, mtol: .5, draw(g, t) {
    const n = (t - FROM + P) % P; ground(g, FHH, () => {
      const R = R0 - (PH ? W2 : PUSH) * op(n, .06, 1.3, .93, PH ? .02 : .14, 1.6, .94), sh = PH ? R - R0 : 0, LT = LY0 - FOLD * foldOf(n), w = PH ? W2 : R - X0;
      inZ(g, WX, WY, Z1, () => {
        sheets(g, 0, 0, W2, H2, 15, 15, 6, .34, "#1e2100", 18); rr(g, 0, 0, W2, H2, 15, C.win); clip(g, 0, 0, W2, H2, 15, () => {
          if (PH) pocket(g, n); else { frameOf(g, n); tiles(g, n, R); bar(g, n, R); }
          clip(g, X0, LT, w, LB - LT, PH ? 0 : 15, () => { g.translate(sh, 0); g.fillStyle = C.card; g.fillRect(X0, LT, w, LB - LT); const free = roomOf(0, n); if (free > .01 && (n < DROP + .45 || n > LIFT)) { g.fillStyle = "#151619"; g.fillRect(X0, LT, w, RH * free); }
            L.forEach((r, i) => { const y = LY0 + (i + roomOf(i, n)) * RH - FOLD * foldOf(n, .035 + (i + 1) * .013); if (y > LB || y < 40) return; g.save(); g.translate(X0, y); other(g, r, w); g.restore(); });
            if (n > DROP + .42 && n < LIFT) { const pr = press(n, PRESS), y = LY0 - FOLD * foldOf(n); g.save(); g.translate(X0, y); g.fillStyle = C.hov; g.fillRect(0, 0, w, RH); turned(g, w / 2, RH / 2, 0, 1 - .012 * pr, 1 - .012 * pr, () => { g.translate(-w / 2, -RH / 2); mine(g, n, w, 0); }); g.fillStyle = C.line; g.fillRect(0, RH - .5, w, 1); g.restore(); } });
          if (!PH) rr(g, X0 + .5, LT + .5, w - 1, LB - LT - 1, 14.5, null, { line: C.line, lw: 1 }); panel(g, n, R);
        }); rr(g, .5, .5, W2 - 1, H2 - 1, 14.5, null, { line: C.edge, lw: 1 });
        if (n > IN && n < DRAIN + .56) strip(g, n, R0);
      });
      // lifted, grown to the size of all the pictures below, and gone
      if (n >= LIFT) { const c = io(n, LIFT, LIFT + .46), z = lerp(Z1, Z, c), h = RH * z, w0 = lerp((R0 - X0) * Z1, LW, c), x = lerp(WX + X0 * Z1, LX, c), y = going(n + FROM, FROMY, FHH, PLAN.hero) + (RZ - h) / 2 - 7 * c * (1 - io(n, GONE, GONE + .3)), up = c; if (y < FHH) turned(g, x + w0 / 2, y + h / 2, 0, 1 + .008 * up, 1 + .008 * up, () => { g.translate(-w0 / 2, -h / 2); g.scale(z, z); const bw = w0 / z; if (up > .02) sheets(g, 0, 0, bw, RH, 13, 15, 7, .62 * up); rr(g, 0, 0, bw, RH, 13 * up, mix(C.hov, C.up, up)); mine(g, n, bw, c); rr(g, .5, .5, bw - 1, RH - 1, Math.max(0, 13 * up - .5), null, { line: mix(C.hov, "#45464c", up), lw: 1 }); }); }
      inZ(g, WX, WY, Z1, () => ptr(g, n, HAND, { s: PH ? 1.05 : 1.12, press: [[-1, DROP], PRESS, CLOSE], spin: [PH ? 5.99 : 6.08], show: q => q > IN && q < 9.11 }));
    });
  } });
}
