// story
"use strict";
// The cover, "BoltTorrent 2.8: at home everywhere". One dark thing that is the window of a Linux desktop and the box on a shelf at once: round buttons above, feet below, and the light that is a download.
// Beats (seconds of the film; cause -> answer -> settle):
//  0.00 At home everywhere: it stands on the shelf with its buttons, the still of the cover                                        until 1.5
//  1.50 "on Linux": it lifts off its feet and widens into a window, books and plant sink away, the shelf thickens into a slim panel 2.30 still
//  4.75 the download is whole, its light runs out to the right and the next one begins · 5.00 "on a server": the panel thins into the shelf, the buttons go in one after another, it draws together, lands on its feet, and what stands there feels it   5.90 still
//  8.00 "everywhere": the buttons come back one after another                                                                      8.60 still
{
  const D = 10, H = 480, L_ = lerp, T1 = 1.5, T2 = 5, T3 = 8, WHOLE = 4.75, LANDS = T2 + .3, OLIVE = ["#c5d10f", "#98a30f", "#6c7410"], SZ = 93, F = { w: 600, track: -.026 };
  const st = (t, e, l, s, lag = 0, f = 1.6, z = .84) => chase([[-9, e], [T1 + lag, l, f, z], [T2 + lag, s, f, z], [T3 + lag, e, f, z]], t);
  const hide = (g, x, y, w, h, fn) => { if (w <= .3 || h <= .3) return; g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); fn(); g.restore(); };
  const soft = (g, x, y, w, h, r, a, blur, dy, n = 16) => { if (a < .01) return; for (let i = 0; i < n; i++) { const e = (i + .5) / n, s = blur * (1 - 2 * e); g.save(); g.globalAlpha *= a * Math.exp(-Math.pow((e - .5) * 3.2, 2)) * 1.62 / n; rr(g, x - s, y - s + dy, w + 2 * s, h + 2 * s, Math.max(2, r + s), "#1e2100"); g.restore(); } };
  const jolt = (t, lag, amp, f = 23) => { const q = t - LANDS - lag; return q <= 0 ? 0 : amp * Math.exp(-6.5 * q) * Math.sin(f * q); };
  // ---- the words: "At home" stands, the rest turns letter by letter behind an edge
  const TAILS = [["everywhere", T3, T1], ["on Linux", T1, T2], ["on a server", T2, T3]];   // when each comes and goes; the first stands over the seam, one and the same letters
  function words(g, t, x, y) {
    txt(g, "At home", x, y, SZ, C.text, F); const x0 = x + wide(g, "At home ", SZ, F.w, "InterDisplay", F.track), h = SZ * 1.16; hide(g, x0 - 6, y - SZ * .86, 760, SZ * 1.14, () => TAILS.forEach(([s, T, E], i) => { const back = !i && t < T, end = !i && !back ? 99 : E; if (!back && t < T || t > end + .6) return;
      [...s].forEach((ch, j) => { if (ch === " ") return; const a = back ? 0 : 1 - out(t, T + .1 + j * .022, T + .52 + j * .022), b = into(t, end + j * .012, end + .2 + j * .012), dy = h * a - h * b; if (Math.abs(dy) > h * .99) return; txt(g, ch, x0 + wide(g, s.slice(0, j), SZ, F.w, "InterDisplay", F.track), y + dy, SZ, LEMON, F); }); }));
  }
  // ---- the light: it fills through the whole round; when it is full it runs out to the right, and the next one follows it
  function light(g, x, y, w, h, t) {
    const full_ = D - .5, q = ((t - WHOLE - .1) % D + D) % D, b = clamp(q / full_), a = t > WHOLE && t < WHOLE + .6 ? smooth(seg(t, WHOLE, WHOLE + .42)) : 1; rr(g, x, y, w, h, h / 2, "#0f1012"); clip(g, x, y, w, h, h / 2, () => { g.fillStyle = LEMON; g.fillRect(x, y, w * (t > WHOLE - .4 && t < WHOLE + .1 ? 1 : b), h); if (a < 1) g.fillRect(x + w * a, y, w * (1 - a), h); });
  }
  const glyph = (g, k, c) => { g.strokeStyle = c; g.lineWidth = 3.4; g.lineCap = "round"; g.lineJoin = "round"; g.beginPath(); if (!k) { g.moveTo(-8, 0); g.lineTo(8, 0); } else if (k === 1) g.roundRect(-7.5, -7.5, 15, 15, 1); else { g.moveTo(-7.2, -7.2); g.lineTo(7.2, 7.2); g.moveTo(7.2, -7.2); g.lineTo(-7.2, 7.2); } g.stroke(); };
  film({ title: "BoltTorrent 2.8: at home everywhere. One dark box with a lemon light stands on a shelf. It widens into a window over the panel of a Linux desktop, “At home on Linux”, then draws together, lands on its feet and is a server on the shelf, “At home on a server”, while its light goes on filling.",
    w: FW, h: H, dur: D, calm: .6, tol: .3, rest: true, mtol: .6, draw(g, t) { ground(g, H, () => {
      brandName(g, 60, 47, 262, INK, INK); txt(g, "2.8", FW - 60, 81, 47, INK, { w: 600, al: "right", track: -.02 });
      const v = (e, l, s, lag, f, z) => st(t, e, l, s, lag, f, z), P = [v(-20, 24, -20, .04), v(434, 420, 434, .02), v(1480, 1392, 1480, .04), v(18, 48, 18, .02), Math.max(0, v(0, 15, 0, .04))], up = lag => chase([[-9, 1], [T1 - .04 + lag * .4, 0, 2.7, .95], [T2 + lag, 1, 1.9, .76]], t), pan = clamp(v(0, 1, 0, .1, 1.8, .9));
      // what stands on the shelf
      hide(g, 1090, 150, 350, P[1] - 150 + 1, () => {
        [[1128, 32, 118, OLIVE[2]], [1164, 42, 136, C.win], [1210, 30, 108, PAPER]].forEach(([x, w, h, c], i) => { const y = P[1] - h * up(.12 + .03 * i) - Math.max(0, jolt(t, .02 * i, 15)); rr(g, x, y, w, h + 60, 5, c); rr(g, x + w * .28, y + 18, w * .44, 5, 2.5, i === 1 ? LEMON : i ? OLIVE[1] : INK); });
        const y = P[1] + 236 * (1 - up(.16)) - Math.max(0, jolt(t, .03, 13)), sway = .022 * Math.sin(TAU * t / D * 2); [[-.98, 80, 0], [.98, 82, 0], [-.52, 112, 1], [.54, 106, 1], [0, 128, 2]].forEach(([a, l, c], i) => { g.save(); g.translate(1326, y - 66); g.rotate(a + sway * (1 + i * .3) + jolt(t, .05 + .02 * i, .11) * (a > 0 ? 1 : -1)); g.beginPath(); g.moveTo(0, 6); g.quadraticCurveTo(-l * .27, -l * .5, 0, -l); g.quadraticCurveTo(l * .27, -l * .5, 0, 6); g.closePath(); g.fillStyle = ["#6c7410", "#4d530f", "#2c3009"][c]; g.fill(); g.restore(); });
        g.beginPath(); g.moveTo(1280, y - 72); g.lineTo(1372, y - 72); g.lineTo(1361, y + 4); g.lineTo(1291, y + 4); g.closePath(); g.fillStyle = PAPER; g.fill(); rr(g, 1273, y - 81, 106, 19, 5, "#dcdcd2");
      });
      // the shelf, and the slim panel it is on a Linux desktop
      rr(g, ...P, C.win); if (pan > .01) clip(g, ...P, () => { const y = P[1] + P[3] / 2 + 46 * (1 - pan); ["folder", "globe", null, "square-terminal", "music"].forEach((n, i) => { const x = 58 + i * 52; if (n) icon(g, n, x, y, 26, "#b4b5bb", { lw: 1.9 }); else { rr(g, x - 16, y - 16, 32, 32, 8, LEMON); g.save(); g.translate(x, y); g.scale(17.6, 17.6); g.translate(0, -.535); g.fillStyle = INK; g.fill(BRAND.sign); g.restore(); } }); txt(g, "14:05", 1394, y + 9, 25, C.text, { al: "right", w: 600, track: -.004 }); });
      // the thing itself: a window and a box
      const sq = jolt(t, 0, 5), R = [60, v(186, 166, 186, 0, 1.75, .74) + sq, chase([[-9, 1024], [T1 + .1, 1320, 1.6, .84], [T2 + .03, 1024, 1.6, .86]], t), 238 - sq, v(34, 30, 34)], feet = clamp(v(1, 0, 1, -.02, 2.2, .9)); [150, R[0] + R[2] - 150].forEach(x => rr(g, x - 27, R[1] + R[3] - 16, 54, 16 + 10.5 * feet, 6, "#0d0e0f"));
      soft(g, ...R, .36, 20, 8); rr(g, ...R, C.card); rr(g, R[0] + 1.2, R[1] + 1.2, R[2] - 2.4, R[3] - 2.4, R[4] - 1, null, { line: C.edge, lw: 2.8 });
      [0, 1, 2].forEach(i => { const k = chase([[-9, 1], [T2 + .05 + .06 * i, 0, 2.6, .95], [T3 + .06 + .08 * i, 1, 2.3, .62]], t); if (k < .02) return; g.save(); g.translate(R[0] + R[2] - 48 - 58 * (2 - i), R[1] + 45); g.scale(k, k); g.beginPath(); g.arc(0, 0, 22, 0, TAU); g.fillStyle = "#34353c"; g.fill(); glyph(g, i, "#c4c5cb"); g.restore(); });
      words(g, t, R[0] + 48, R[1] + 151); light(g, R[0] + 52, R[1] + 189, R[2] - 104, 17, t);
    }); } });
}
