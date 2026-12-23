// story
"use strict";
// One window stands still and downloads, the desktop around it changes: its buttons climb out of the title bar and roll along the roof of the window to the other end, the bar at the foot turns into the next desktop's.
// Then what only Linux has: the whole program packs itself into one file, the file changes places with the next version, and the window is there again. Beats (seconds of the round; cause -> answer -> settle):
//  0.00 a Linux desktop: round buttons, a slim panel                                                                                still until 0.75
//  0.75 the round faces fall off the buttons, the panel sinks and widens into a taskbar                                             1.40 still
//  2.00 the buttons get faces, climb out and roll over the roof to the left; one after another they drop in (2.66 to 2.92) and are lights; the name makes room; the taskbar draws together into a dock, the clock leaves it for the corner
//  3.50 they roll back and are round buttons again (4.16 to 4.42); the dock lies down and is the slim panel                                  4.75 the download is whole and the speed falls to 0, 5.40 the next one follows it and it rises
//  5.25 an update is here · 5.70 the pointer rests on it, 6.00 presses · 6.06 the move of this film: everything in the window goes into its sign, the window closes over it and is one sheet: BoltTorrent.AppImage   6.90 still, 2.8
//  7.50 the next version comes out from behind it, both stand side by side, 8.00 they change places: 2.9                             8.35 still
//  8.75 the file opens and everything is where it was; the download goes on from there
{
  const D = 11.5, H = 960, S = 2.5, WW = 464, WH_ = 276, X = 140, Y = 100, T1 = .75, T2 = 2, T3 = 3.5, PR = 6, PACK = PR + .06, SHOW = 7.5, SWAP = 8, OPEN = 8.75, HEAD = 43, L_ = lerp;
  const MACS = { min: "#febc2e", max: "#28c840", close: "#ff5f57" }, FACE = C.up, SH = [720, 410, 372, 452, 34];   // the sheet: its middle, its size, its corners
  const soft = (g, x, y, w, h, r, a, blur, dy, n = 9) => { if (a < .01 || w < 1 || h < 1) return; for (let i = 0; i < n; i++) { const e = (i + .5) / n, s = blur * (1 - 2 * e); g.save(); g.globalAlpha *= a * Math.exp(-Math.pow((e - .5) * 3.2, 2)) * 1.62 / n; rr(g, x - s, y - s + dy, w + 2 * s, h + 2 * s, Math.max(2, r + s), "#1e2100"); g.restore(); } };
  // ---- what is asked of a value on each desktop, one after another: Linux, Windows, a Mac, Linux
  const desk = (t, l, w, m, lag = 0, f = 1.75, z = .84) => chase([[-9, l], [T1 + lag, w, f, z], [T2 + .1 + lag, m, f, z], [T3 + .1 + lag, l, f, z]], t);
  // ---- how much of the program is packed away. to: it goes, back: it comes out again
  const gone = (t, lag = 0, d = .38) => t < OPEN - .3 ? smooth(seg(t, PACK + lag, PACK + lag + d)) - .018 * Math.sin(Math.PI * seg(t, PR, PACK + lag + .06)) : 1 - spring(t - OPEN - .02 - lag * .7, 2.15, .76), closed = t => t > PACK + .56 && t < OPEN;
  const named = t => t < OPEN - .3 ? smooth(seg(t, PR + .02, PACK + .16)) : 1 - out(t, OPEN + .24, OPEN + .5);
  const kx = t => t < OPEN - .3 ? smooth(seg(t, PACK + .14, PACK + .54)) : 1 - spring(t - OPEN, 1.8, .8), ky = t => t < OPEN - .3 ? smooth(seg(t, PACK + .19, PACK + .6)) : 1 - spring(t - OPEN - .035, 1.8, .8);
  // the time the program has run: it stands while the program is a file
  const RUN0 = PR + .1, RUN1 = OPEN + .3, ran = t => t < RUN0 ? t : t < RUN1 ? RUN0 : t - (RUN1 - RUN0), RT = D - (RUN1 - RUN0);
  // two downloads in one place of the list: when the first is whole the second follows it, and the other way round at the end of the round
  const WA = 4.75, WB = 10.25, NEXT = .65, ENDA = ran(WA), ENDB = ran(WB), prog = t => { const q = ran(t), a = q < ENDA + NEXT ? (q + RT - ENDB - NEXT) / (ENDA + RT - ENDB - NEXT) : (q - ENDB - NEXT) / (ENDA + RT - ENDB - NEXT), b = (q - ENDA - NEXT) / (ENDB - ENDA - NEXT); return [clamp(a), clamp(b)]; };
  const ITEMS = [["Arch Linux 2026.12.01", 1.3, [["8.4"], [1.1, "8.9"], [2.35, "9.3"], [3.2, "8.7"], [4.1, "9.1"], [WA - .08, 0], [10.6, "8.4"]]], ["Kdenlive lessons", .9, [["9.6"], [9.6, "8.8"], [WB - .08, 0], [11.4, "9.6"]]]], SWA = WA + NEXT - .06, SWB = WB + NEXT - .06;
  // how much of each is here, as figures: a step every half second, and when its digits have turned (0.25 s) they say what the bar shows. The last step before the program closes says where it stands closed
  const TURN = .25, at_ = (i, T) => Math.floor(100 * prog(T)[i] + 1e-6), LOADED = [[[at_(0, 0)], ...Array.from({ length: 9 }, (_, k) => .25 + .5 * k).map(T => [T, at_(0, T + TURN)]), [WA - .12, 100], [10.6, 0], [10.95, at_(0, 11.2)], [11.25, at_(0, 0)]], [[0], [5.5, at_(1, 5.75)], [5.85, at_(1, RUN0)], [9.25, at_(1, 9.5)], [9.75, at_(1, 10)], [WB - .12, 100], [11.4, 0]]];
  const steps = (i, say_) => LOADED[i].map(l => l.length > 1 ? [l[0], say_(l[1])] : [say_(l[0])]);
  // ---- the three buttons. x of each on the three desktops; they leave in the order of the way and drop in one after another
  const CAPS = [{ k: "min", l: 370, w: 376, m: 43 }, { k: "max", l: 404, w: 408, m: 63 }, { k: "close", l: 438, w: 442, m: 23 }], WAY = { min: [[.04, .66], [.1, .66]], max: [[.1, .74], [.03, .7]], close: [[.17, .92], [.18, .92]] }, ROOF = -12;
  function capAt(c, t) {   // [x, y, face (radius), glyph (scale), light (0…1), turn]
    const roll = (T, [a0, b0], from, to) => { const a = T + a0, b = T + b0, k = smooth(seg(t, a + .05, b - .02)), up = smooth(seg(t, a, a + .2)), dn = into(t, b - .17, b), y = L_(21.5, ROOF, up) - 7 * Math.sin(Math.PI * seg(t, a + .04, a + .3)) + (21.5 - ROOF) * dn - 1.6 * Math.abs(Math.sin(26 * clamp(t - b, 0, .24))) * Math.exp(-13 * Math.max(0, t - b)); return [L_(from, to, k), y, k, dn]; };
    if (t < T2) { const k = spring(t - T1 - (c.k === "min" ? .06 : c.k === "max" ? .03 : 0), 2.2, .8), face = 12 * (1 - out(t, T1, T1 + .16)) + 12 * spring(t - T2 + .2, 3, .7); return [L_(c.l, c.w, k), 21.5, face, L_(1, 1.36, k) - .36 * spring(t - T2 + .2, 3, .8), 0, 0]; }
    if (t < T3) { const [x, y, k, dn] = roll(T2, WAY[c.k][0], c.w, c.m); return [x, y, L_(12, 6, dn), 1 - smooth(seg(k, .62, .95)), smooth(seg(k, .55, .97)), -TAU * 2 * k]; }
    const [x, y, k, dn] = roll(T3, WAY[c.k][1], c.m, c.l); return [x, y, L_(6, 12, smooth(seg(t, T3 + WAY[c.k][1][0] + .02, T3 + WAY[c.k][1][0] + .2))), smooth(seg(k, .08, .36)), 1 - smooth(seg(k, .03, .4)), TAU * 2 * k];
  }
  const glyph = (g, k, s, c, lw = 1.5) => { if (s < .04) return; g.save(); g.scale(s, s); g.strokeStyle = c; g.lineWidth = lw / Math.sqrt(s); g.lineCap = "round"; g.lineJoin = "round"; g.beginPath(); if (k === "min") { g.moveTo(-3.6, 0); g.lineTo(3.6, 0); } else if (k === "max") g.roundRect(-3.3, -3.3, 6.6, 6.6, .4); else { g.moveTo(-3.2, -3.2); g.lineTo(3.2, 3.2); g.moveTo(3.2, -3.2); g.lineTo(-3.2, 3.2); } g.stroke(); g.restore(); };
  // ---- the desktop: its bar, what stands in it, the clock
  const APPS = ["folder", "globe", null, "square-terminal", "music"], tile = (i, n) => i - (n - 1) / 2;
  function desktop(g, t) {
    const v = (l, w, m, lag, f, z) => desk(t, l, w, m, lag, f, z), bx = v(24, -40, 450, .02), bw = v(1392, 1520, 540, .02), by = v(872, 868, 832), bh = v(68, 130, 112), br = v(20, 0, 32), sink = 5 * (thudAt(t, T1 + .2) + thudAt(t, T3 + .3)), P = [bx, by + sink, bw, bh, br];
    soft(g, ...P, .3, 16, 8, 9); rr(g, ...P, C.win);
    APPS.forEach((n, i) => { const lag = t < T2 - .2 ? .035 * (4 - i) : t < T3 - .2 ? .03 * Math.abs(i - 2) + .02 : .035 * i, x = v(70 + i * 68, 720 + tile(i, 5) * 92, 720 + tile(i, 5) * 98, lag), y = v(907, 914, 882, lag * .6) + sink, s = v(46, 58, 84, lag), ps = Math.max(0, v(0, 0, 84, t < T3 - .2 ? lag : lag * .5 - .06, 2.6, .9)), up = -9 * Math.sin(Math.PI * seg(t, T2 + .12 + lag, T2 + .5 + lag)), up2 = -7 * Math.sin(Math.PI * seg(t, T3 + .1 + lag, T3 + .44 + lag));
      g.save(); g.translate(x, y + up + up2); if (n) { if (ps > 2) rr(g, -ps / 2, -ps / 2, ps, ps, ps * .24, "#303138"); icon(g, n, 0, 0, v(37, 44, 44, lag), "#b4b5bb", { lw: 1.9 }); }
      else { const hop = 1 + .1 * Math.sin(Math.PI * seg(t, OPEN - .12, OPEN + .26)); g.scale(hop, hop); rr(g, -s / 2, -s / 2, s, s, s * .24, LEMON); g.save(); g.scale(s * .55, s * .55); g.translate(0, -.535); g.fillStyle = INK; g.fill(BRAND.sign); g.restore(); } g.restore();
      if (!n) { const on = t < OPEN - .3 ? 1 - smooth(seg(t, PACK + .4, PACK + .62)) : spring(t - OPEN - .1, 2.4, .8), w = v(22, 26, 9, .06) * on; if (w > .4) rr(g, x - w / 2, v(933.5, 949, 931) + sink, w, v(4, 5, 9, .06), 5, LEMON); } });
    const cx = v(1390, 1408, 1410), cy = v(918, 925, 54, 0, 1.55, .86) + sink; txt(g, "14:05", cx, cy, 31, INK, { al: "right", w: 600, track: -.004 }); clip(g, ...P, () => txt(g, "14:05", cx, cy, 31, C.text, { al: "right", w: 600, track: -.004 }));
  }
  const thudAt = (t, T) => thud(t, T, 0, 1);
  // ---- the window: its parts, each with a middle; packed they go into the sign one after another
  const SGN = [14 + 306.005 / 760 * 108, 14.5 + 11.1 / 760 * 108, 86.73 / 760 * 108], MID = [(SH[0] - X) / S, (SH[1] - 46 - Y) / S];
  const part = (g, t, lag, x, y, fn) => { const q = gone(t, lag); if (q > .985) return; if (Math.abs(q) < 1e-4) return fn(); const e = clamp(q, -.2, 1), s = 1 - .93 * e; g.save(); g.translate(L_(x, MID[0], e), L_(y, MID[1], e)); g.scale(s, s); g.translate(-x, -y); fn(); g.restore(); };
  const lead = t => spring(t - T2 - .5, 2.2, .72) - spring(t - T3 - .06, 1.9, .85), tail = t => spring(t - T2 - .16, 1.7, .86) - spring(t - T3 - .3, 2, .85);
  const COLS = 40, HT = Array.from({ length: COLS }, (_, i) => [ENDA, ENDB].some(q => { const e = (26 + q / RT * COLS) % COLS; return i > e && i < e + NEXT / RT * COLS; }) ? .03 : .7 + .2 * Math.sin(i * TAU / COLS * 3 + .6) * Math.sin(i * TAU / COLS * 2) + .24 * (hash(i + 5) - .5)), DOWN_ = [["8.4"], [1.1, "8.9"], [2.35, "9.3"], [3.2, "8.7"], [4.1, "9.1"], [WA - .1, "0"], [WA + NEXT, "9.6"], [9.6, "8.8"], [WB - .1, "0"], [WB + NEXT, "8.4"]], UPS_ = [["↑ 639 KB/s"], [1.7, "↑ 702 KB/s"], [2.9, "↑ 688 KB/s"], [4.4, "↑ 641 KB/s"], [9.9, "↑ 657 KB/s"], [11, "↑ 639 KB/s"]];
  const slot = (g, w, t, i, f, dy) => { if (Math.abs(dy) >= RH) return; const [n, gb_, v] = ITEMS[i], done = f >= 1, T = i ? WB : WA; g.save(); g.translate(0, dy);
    say(g, n, TX, 22, 13.5, C.text, { w: 600 }); const hop = done ? 1 + .22 * Math.sin(Math.PI * seg(t, T, T + .26)) : 1; turned(g, 23, 26, 0, hop, hop, () => icon(g, done ? "fill/circle-check" : DOWN, 0, 0, 18, LEMON)); fig(g, steps(i, p => p === 100 ? `downloaded · ${gb_} GB` : `${(gb_ * p / 100).toFixed(1)} of ${gb_} GB`), t, TX, 40.6, 12, C.t2, { w: 400, d: .22 }); meterBar(g, 202, 26, 100, f, LEMON, 7); fig(g, steps(i, p => p + "%"), t, 345, 30.4, 12.6, C.text, { al: "right", w: 600, d: .22 }); fig(g, v.map(l => l.length > 1 ? [l[0], l[1] ? `↓ ${l[1]} MB/s` : "—"] : [`↓ ${l[0]} MB/s`]), t, w - 12, 30.4, 12.6, C.text, { al: "right" }); g.restore(); };
  function body(g, t) {
    const a = lead(t), b = tail(t), w = WW - 26, q = ran(t);
    if (closed(t)) return;
    { const n = named(t), z = 108 / 760; if (n < .99) [[0, 306, 1], [306, 470, -1]].forEach(([x, w_, d]) => clip(g, 14 + 72 * a + (x - 8) * z, 8, (w_ + 8) * z, 28, 0, () => { g.save(); g.translate(14 + 72 * a + d * n * (d > 0 ? 306 : 460) * z, 14.5); g.scale(z, z); g.fillStyle = "#f2f2f3"; g.fill(BRAND.name); g.restore(); })); }
    part(g, t, .03, 300, 21, () => { const x = 100 * b; rr(g, 243 + x, 18.5, 6, 6, 3, C.acc); say(g, "Connected", 255 + x, 26, 12.4, C.t2); icon(g, "settings", 337 + x, 21.5, 15, C.t2, { lw: 1.9 }); });
    part(g, t, .03, WW / 2, HEAD, () => { g.fillStyle = C.line; g.fillRect(0, 42.5, WW, 1); });
    part(g, t, .04, WW / 2, 102, () => { rr(g, 13, 55, w, 96, 15, C.card, { line: C.line, lw: 1 }); say(g, "Download", 27, 78, 13, C.text, { w: 600 }); fig(g, DOWN_, t, 27, 128, 46, C.text, { fam: "InterDisplay", w: 600, track: -.012, d: .4 }); { const m = [WA, WB].reduce((k, T) => k - io(t, T, T + .26) + io(t, T + NEXT - .04, T + NEXT + .22), 1), ux = 27 + lerp(wide(g, "0", 46, 600, "InterDisplay", -.012) * 1.02 + 9, 76, [WA, WB].reduce((k, T) => k - io(t, T + .02, T + .32) + io(t, T + NEXT - .06, T + NEXT + .2), 1)), mw = wd(g, "M", 13.6); clip(g, ux - .5, 112, 60, 24, 0, () => say(g, "MB/s", ux - mw * (1 - m), 128, 13.6, C.t2)); }
      const x0 = 160, wd_ = 278, p = wd_ / 26, off = -q / RT * COLS * p; clip(g, x0, 67, wd_, 72, 2, () => { g.save(); g.translate(x0 + off, 139); g.beginPath(); for (let i = 0; i < COLS + 27; i++) g.roundRect(i * p, -72, p * .72, 72, 1.6); g.fillStyle = C.barBg; g.fill(); g.beginPath(); for (let i = 0; i < COLS + 27; i++) { const h = 72 * clamp(HT[i % COLS], .03, .98); g.roundRect(i * p, -h, p * .72, h, 1.6); } g.fillStyle = C.bar; g.fill(); g.restore(); }); });
    const [fa, fb] = prog(t), na = t < SWA + .5 ? spring(t - SWA, 2, .88) : 1, nb = spring(t - SWB, 2, .88), lh = 2 * RH;
    part(g, t, .0, WW / 2, 213, () => { rr(g, 13, 161, w, lh, 15, C.list); clip(g, 13, 161, w, lh, 15, () => { g.save(); g.translate(13, 161); g.fillStyle = C.hov; g.fillRect(0, 0, w, RH); clip(g, 0, 0, w, RH, 0, () => { slot(g, w, t, 0, t > WA && t < SWB - .2 ? 1 : fa, t > SWA + .8 ? RH * (1 - nb) : -RH * na); slot(g, w, t, 1, fb, t > SWA + .8 ? -RH * nb : RH * (1 - na)); }); rr(g, 0, 12, 3, 28, 1.5, LEMON);
      g.fillStyle = C.card; g.fillRect(0, RH, w, RH); g.fillStyle = C.line; g.fillRect(0, RH - .5, w, 1); say(g, "Sintel 4K", TX, RH + 22, 13.5, C.text, { w: 600 }); say(g, "sent 3.1 of 8.8 GB", TX, RH + 40.6, 12, C.t2, { w: 400 }); icon(g, UPL, 23, RH + 26, 18, C.fill); meterBar(g, 202, RH + 26, 100, .355, C.fill, 7, C.line2); nums(g, "0.7×", 345, RH + 30.4, 12.6, C.t2, { al: "right" }); fig(g, UPS_, t, w - 12, RH + 30.4, 12.6, C.text, { al: "right" }); g.restore(); }); rr(g, 13.5, 161.5, w - 1, lh - 1, 14.5, null, { line: C.line, lw: 1 }); });
    const pill = t < PACK + .3 ? spring(t - 5.25, 2.4, .72) : 0, p = press(t, PR); if (pill > .02) part(g, t, -.05, 178, 21.5, () => turned(g, 178, 21.5, 0, pill * (1 - .08 * p), pill * (1 - .08 * p), () => { rr(g, -43, -14, 86, 28, 8, LEMON); icon(g, "refresh-cw", -24, 0, 15, C.onacc, { lw: 2.3 }); say(g, "Update", -10, 4.6, 13, C.onacc, { w: 600 }); }));
  }
  const buttons = (g, t) => { if (closed(t)) return; CAPS.forEach((c, i) => part(g, t, .04 + .02 * i, c.l, 21.5, () => { const [x, y, r, s, lit, a] = capAt(c, t); g.save(); g.translate(x, y); if (r > .3) { g.beginPath(); g.arc(0, 0, r, 0, TAU); g.fillStyle = mix(FACE, MACS[c.k], lit); g.fill(); } g.save(); g.rotate(a); glyph(g, c.k, s, C.t2); g.restore(); g.restore(); })); };
  // ---- the file: a sheet with a folded corner, the sign and the version on it
  const mark = (g, x, y, s) => { g.save(); g.translate(x, y); g.scale(s, s); g.fillStyle = LEMON; g.fill(BRAND.sign); g.restore(); }, MS = 172, MY = -122;
  function sheet(g, x, y, z, fold, ver, vk, sign_) {
    const [, , w, h, r] = SH; g.save(); g.translate(x, y); g.scale(z, z); const c = Math.max(r, 88 * fold), R = w / 2, B = h / 2, Q = Math.PI / 2;
    // the outline, grown by s: the shadow has the same cut corner
    const shape = (s, dy) => { const a = R + s, b = B + s, q = Math.max(3, r + s), k = Math.max(3, c + .6 * s); g.beginPath(); g.moveTo(-a + q, dy - b); g.lineTo(a - k, dy - b); g.lineTo(a, dy - b + k); g.arc(a - q, dy + b - q, q, 0, Q); g.arc(-a + q, dy + b - q, q, Q, 2 * Q); g.arc(-a + q, dy - b + q, q, 2 * Q, 3 * Q); g.closePath(); };
    for (let i = 0; i < 12; i++) { const e = (i + .5) / 12; g.save(); g.globalAlpha *= .42 * Math.exp(-Math.pow((e - .5) * 3.2, 2)) * 1.62 / 12; shape(26 * (1 - 2 * e), 14); g.fillStyle = "#1e2100"; g.fill(); g.restore(); }
    shape(0, 0); g.fillStyle = C.card; g.fill(); g.strokeStyle = "#4b4c54"; g.lineWidth = 3; g.stroke();
    if (fold > .4) { const e = 88 * fold; g.beginPath(); g.moveTo(R - e, -B); g.lineTo(R - e, -B + e - 16); g.quadraticCurveTo(R - e, -B + e, R - e + 16, -B + e); g.lineTo(R, -B + e); g.closePath(); g.fillStyle = "#43444c"; g.fill(); }
    if (sign_) mark(g, 0, MY, MS); if (vk > .01) clip(g, -130, 98, 260, 100, 0, () => txt(g, ver, 0, 178 + 100 * (1 - vk), 92, ver === "2.9" ? LEMON : C.text, { al: "center", w: 600, track: -.02 })); g.restore();
  }
  film({ title: "BoltTorrent on Linux. One window keeps downloading while the desktop around it changes: its buttons roll along the window from one end to the other and become a Mac's three lights, then the round buttons of a Linux desktop; the taskbar turns into a dock and into a slim panel. An update: the whole window packs into one file, BoltTorrent.AppImage, version 2.8 changes places with 2.9, and the window is there again.",
    w: FW, h: H, dur: D, calm: .6, tol: .34, rest: true, mtol: .6, draw(g, t) { ground(g, H, () => {
      desktop(g, t); const a = kx(t), b = ky(t), file = t > PACK + .6 && t < OPEN, R = [L_(X, SH[0] - SH[2] / 2, a), L_(Y, SH[1] - SH[3] / 2, b), L_(WW * S, SH[2], a), L_(WH_ * S, SH[3], b), L_(desk(t, 31, 22, 42), SH[4], clamp(a))];
      // the name of the file comes out from under it
      const nm = t < OPEN - .3 ? spring(t - PACK - .56, 2, .78) : 1 - into(t, OPEN - .1, OPEN + .06); if (nm > .01 && t > PACK) clip(g, 300, SH[1] + SH[3] / 2 + 6, 840, 84, 0, () => txt(g, "BoltTorrent.AppImage", SH[0], SH[1] + SH[3] / 2 + 66 - 78 * (1 - nm) + .5 * thud(t, SWAP + .3, 0, 5), 54, INK, { al: "center", w: 600, track: -.018 }));
      if (!file) { soft(g, ...R, .4, 30, 14, 18); rr(g, ...R, mix(C.win, C.card, clamp(a))); clip(g, ...R, () => inZ(g, X, Y, S, () => body(g, t))); rr(g, R[0] + 1, R[1] + 1, R[2] - 2, R[3] - 2, R[4] - 1, null, { line: C.edge, lw: 2.5 }); inZ(g, X, Y, S, () => buttons(g, t)); }
      else {
        const land = 1 + .05 * Math.sin(Math.PI * seg(t, PACK + .6, PACK + .8)) * -1 - .05 * smooth(seg(t, OPEN - .13, OPEN - .02)), fold = out(t, PACK + .6, PACK + .82) * (1 - smooth(seg(t, OPEN - .13, OPEN))), vk = spring(t - PACK - .68, 2.1, .8) * (1 - into(t, OPEN - .16, OPEN - .03)), apart = spring(t - SHOW, 1.9, .82) - spring(t - SWAP, 2.1, .9), ax = 210 * apart, th = thud(t, SWAP + .26, 0, 5);
        const A = () => sheet(g, SH[0] - ax, SH[1] + 10 * apart * (t > SWAP ? 1 : 0), land * (t > SWAP ? L_(.94, 1, apart) : 1), fold, "2.8", vk, true), B = () => sheet(g, SH[0] + ax, SH[1] + th, land * (t > SWAP ? 1 + .045 * Math.sin(Math.PI * seg(t, SWAP, SWAP + .42)) : L_(.94, 1, apart)), fold, "2.9", vk, true);
        if (t < SHOW) A(); else if (t < SWAP) { B(); A(); } else { if (t < SWAP + .6) A(); B(); }
      }
      // the sign itself goes from the name in the title bar to the sheet, and back
      if (!file) { const m = t < OPEN - .3 ? reach(seg(t, PACK + .08, PACK + .5)) : 1 - spring(t - OPEN + .02, 2.3, .84), sx = X + S * (SGN[0] + 72 * lead(t)), sy = Y + S * SGN[1], z = L_(SGN[2] * S, MS, m); mark(g, L_(sx, SH[0], m), L_(sy, SH[1] + MY, m), z); }
      const P0 = [X + S * 196, Y + S * 27]; ptr(g, t, [[4.6, 1250, 1040], [PR - .3, ...P0, .95, .16], [6.95, 1090, -130, .8, -.12]], { s: 2.9, press: [PR], show: q => q > 4.7 && q < 7 });
    }); } });
}
