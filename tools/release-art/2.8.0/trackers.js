// fold
// Trackers in columns. Grey sentences fall apart into columns, their words become the titles; then a title is pressed and the rows change places. Beats (seconds of the film):
//  0.00 the tab as it was: two lines for each tracker, the numbers inside a grey sentence; not all five fit                              still
//  1.25 the move of this film: two edges fall through the list, and row after row the sentences run into them. The numbers stop at the edges, their words go behind them and come up over the
//       line as the titles Seeds and Peers; the rows close up, the fifth tracker is in sight (2.3), the edges are drawn up again         2.6 still
//  3.25 "Seeds" is pressed: the largest number goes to the top, over the others                                                          4.0 still
//  5.25 "Next announce": the soonest first                                                                                              6.0 still
//  7.75 the rows go back to their places, 8.1 the columns run back into their sentences, from the last row up                             9.2 still
{
  const D = 10.25, W0 = U, T1 = 1.25, S1 = 3.25, S2 = 5.25, BACK = 8.1, SORT0 = 7.75, TOP = PHONE ? 42 : 46, HH = PHONE ? 26 : 28, RA = PHONE ? 29 : 30, RB = PHONE ? 45 : 47, H = TOP + HH + 5 * RA + (PHONE ? 5 : 6), F1 = PHONE ? 12.5 : 13.2, F2 = PHONE ? 11.6 : 12.4;
  const K = NIGHT ? { bg: "#111113", hov: "#232327", line: "#242427", text: "#f2f2f3", t2: "#a1a1aa", t3: "#85858c", on: "#26262a", amber: "#fbbf24", lift: "#2a2a2f" } : { bg: "#ffffff", hov: "#f1f1f3", line: "#e5e5e6", text: "#18181b", t2: "#52525b", t3: "#71717a", on: "#efeff1", amber: "#d97706", lift: "#f4f4f6" };
  // columns: where each ends (or begins)
  const X = PHONE ? { sg0: 18, sg: 18, n0: 32, n: 32, se: 196, pe: 235, nx: U - 13 } : { sg0: 26, sg: 208, n0: 43, n: 17, se: 440, pe: 512, nx: U - 46 }, XT = U - 24;
  const R = [{ n: ["open.stealth.si", "open.stealth.si"], s: "118", p: "9", m: "12" }, { n: ["tracker.torrent.eu.org", "torrent.eu.org"], s: "96", p: "14", m: "31" }, { n: ["bt4.example.net", "bt4.example"], silent: 1, m: "40" }, { n: ["tracker.opentrackr.org", "opentrackr.org"], s: "1204", p: "37", m: "26" }, { n: ["tracker.moeking.example", "moeking.example"], bad: 1, m: "3" }];
  const LATE = PHONE ? .13 : .07;   // the left number starts after the right one has made room
  const BY1 = [1, 2, 3, 0, 4], BY2 = [1, 3, 4, 2, 0];      // the place of each row by seeds, by the next announce
  const kr = (t, i) => spring(t - T1 - .06 - i * .09, 1.45, .86) - spring(t - BACK - (4 - i) * .05, 1.6, .92), kh = t => spring(t - T1 - .06, 1.5, .86) - spring(t - BACK - .04, 1.6, .92);
  const slot = (i, t) => chase([[0, i], [S1 + .05 + .025 * Math.abs(BY1[i] - i), BY1[i], 1.5, .8], [S2 + .05 + .025 * Math.abs(BY2[i] - BY1[i]), BY2[i], 1.5, .8], [SORT0 + .03 * (4 - i), i, 1.6, .9]], t);
  const high = (i, t) => lerp(RB, RA, kr(t, i)), topOf = (i, t) => { let y = slot(i, t) * RA; for (let j = 0; j < i; j++) y += high(j, t) - RA; return y; };   // each row closes up when its own sentence has gone
  const go = (i, t) => { const v = (slot(i, t + .02) - slot(i, t - .02)) / .04; return [clamp(Math.abs(v) / 3.2), v]; };
  const width = (g, s, f = F2, w = 500) => wd(g, s, f, w, "Inter", -.004), q01 = clamp, bez = (a, b, k, late = 1.7) => [lerp(a[0], b[0], k), lerp(a[1], b[1], k <= 0 || k >= 1 ? k : Math.pow(k, late))];
  const wiped = (g, x, y, w, k, fn, right) => { if (k <= .01 || w <= 0) return; clip(g, right ? x + w * (1 - k) : x - 1, y - 14, w * k + 2, 19, 0, fn); };
  function rowOf(g, t, i, rh) {
    const r = R[i], k = kr(t, i), c = q01(k), mid = rh / 2 + 4.5, L2 = 36.6, name = r.n[PHONE ? 1 : 0], [mv, v_] = go(i, t);
    if (t > S1 && t < SORT0 + .7) { g.fillStyle = mix(K.bg, K.lift, v_ < 0 ? mv : 0); g.fillRect(0, 0, W0, rh); } g.fillStyle = K.line; g.fillRect(PHONE ? 12 : 16, rh - .5, W0 - (PHONE ? 24 : 32), 1);
    // the sign leaves its place before the name and comes up in its own column
    const sgn = (x, y, z) => { if (z > .03) turned(g, x, y, 0, z, z, () => icon(g, r.bad ? "fill/triangle-alert" : "circle-check", 0, 0, PHONE ? 14 : 15, r.bad ? K.amber : K.t2, { lw: 2 })); }; if (PHONE) sgn(X.sg, lerp(15, rh / 2, k), 1); else { sgn(X.sg0, lerp(15, rh / 2, k), 1 - smooth(seg(c, 0, .34))); if (!r.bad) sgn(X.sg, mid - 4.5, k > .5 ? spring(k * .5 - .25, 3, .7) + (1 - spring(.25, 3, .7)) * seg(c, .5, 1) : 0); }
    say(g, name, lerp(X.n0, X.n, k), lerp(19.6, mid, k), F1, K.text);
    const [nx, ny] = bez([W0 - (PHONE ? 13 : 16), PHONE ? 19.6 : L2], [X.nx, mid], k, 1), mw = (PHONE ? "" : "in ") + r.m + " min"; say(g, mw, nx, ny, F2, K.t2, { al: "right" }); if (!PHONE) icon(g, "trash", XT, lerp(15, rh / 2, k), 14.5, K.t3, { lw: 1.9 });
    const words = 1 - smooth(q01(c * 2.6)), later = smooth(seg(c, .62, 1));
    if (r.bad) { const s = "The tracker did not answer in time"; if (PHONE) { wiped(g, X.n0, L2, width(g, s) + 4, words, () => say(g, s, X.n0, L2, F2, K.t2)); } else { const [x, y] = bez([X.n0, L2], [X.sg + 14, mid], k, 3); sgn(x - 14, y - 4.5, smooth(seg(c, .62, .95))); say(g, s, x, y, F2, mix(K.t2, K.text, c)); } for (const e of [X.se, X.pe]) if (later > .02) turned(g, e - 6, mid, 0, later, 1, () => say(g, "—", 6, 0, F2, K.t3, { al: "right" })); return; }
    if (!PHONE) { const w = width(g, "Working"); wiped(g, X.sg + 14, mid, w + 2, later, () => say(g, "Working", X.sg + 14, mid, F2, K.text)); }
    if (r.silent) { const s = "replied 20 min ago", a = "doesn't report", b = "sent 12"; wiped(g, X.n0, L2, width(g, s) + 4, words, () => say(g, s, X.n0, L2, F2, K.t2)); wiped(g, X.se - width(g, a), mid, width(g, a), later, () => say(g, a, X.se, mid, F2, K.t3, { al: "right" }), 1); wiped(g, X.pe - width(g, b), mid, width(g, b), PHONE ? 0 : later, () => say(g, b, X.pe, mid, F2, K.t3, { al: "right" }), 1); if (PHONE && later > .02) turned(g, X.pe - 6, mid, 0, later, 1, () => say(g, "12", 6, 0, F2, K.t3, { al: "right" })); return; }
    // two halves of the sentence, the right one first. A number stops at its edge, the word behind it goes on and is lost behind the edge; the comma of 1,204 takes its room on the way
    const col = mix(K.t2, K.text, c), half = (T_, x0, v, word, xe) => { const q = spring(t - T1 - .06 - i * .09 - T_, 1.45, .86) - spring(t - BACK - (4 - i) * .05 - (LATE - T_), 1.6, .92), w = width(g, v), [x, y] = bez([x0 + w, L2], [xe, mid], q, 2.4), qc = q01(q), lost = x + 3.6 + 12 * qc; if (lost < xe + 8) clip(g, 0, y - 13, xe + 9, 18, 0, () => say(g, word, lost, y, F2, K.t2)); if (v.length > 3) { const tail = v.slice(1), wt = width(g, tail), l = smooth(seg(qc, .7, 1)), cw = width(g, ",") * l; say(g, tail, x, y, F2, col, { al: "right", track: -.004 }); if (l > .05) turned(g, x - wt - cw, y, 0, l, l, () => say(g, ",", 0, 0, F2, col)); say(g, v[0], x - wt - cw, y, F2, col, { al: "right", track: -.004 }); } else say(g, v, x, y, F2, col, { al: "right", track: -.004 }); };
    half(LATE, X.n0, r.s, "seeding ·", X.se); half(0, X.n0 + width(g, r.s + " seeding · "), r.p, "downloading", X.pe);
  }
  const HAND = [[S1 - .95, U * .6, H + 40], [S1 - .35, X.se + (PHONE ? 3 : 10), TOP + HH / 2 + 3, .75, .16], [S2 - .35, X.nx + (PHONE ? -19 : 4), TOP + HH / 2 + 6, .8, -.14], [7.4, U * .84, H + 44, .7, .2]];
  inner({ title: "Classic's Trackers tab. Grey sentences, 118 seeding and 9 downloading, come apart: the numbers run into columns, their words become the titles Seeds and Peers, and all five trackers fit. Seeds is pressed, and the tracker with 1,204 of them goes to the top. Next announce is pressed, and the soonest is first.", dur: D, calm: 4.6, h: H, draw(g, t, W_) {
    const k = kh(t), hh = HH * k, y0 = TOP + hh; clip(g, 0, 0, W_, H, 15, () => {
      g.fillStyle = K.bg; g.fillRect(0, 0, W_, H);
      const order = R.map((_, i) => i).sort((a, b) => (go(b, t)[1] < -.3 ? 0 : 1) - (go(a, t)[1] < -.3 ? 0 : 1) || a - b); clip(g, 0, y0, W_, H - y0, 0, () => order.forEach(i => { const y = y0 + topOf(i, t); if (y > H + 2) return; g.save(); g.translate(0, y); rowOf(g, t, i, high(i, t)); g.restore(); }));
      // the line of titles: it opens between the first row and what stands over it
      g.fillStyle = K.bg; g.fillRect(0, 0, W_, y0); g.fillStyle = K.line; g.fillRect(PHONE ? 12 : 16, y0 - .5, W_ - (PHONE ? 24 : 32), 1); const hy = TOP + HH / 2 + 4.4, on1 = io(t, S1, S1 + .14) - io(t, S2, S2 + .14), on2 = io(t, S2, S2 + .14) - io(t, SORT0, SORT0 + .14), p1 = tap(t, S1), p2 = tap(t, S2), h1 = hover(t, S1) * (1 - io(t, S2 - .9, S2 - .7)), h2 = hover(t, S2) * (1 - io(t, 6.8, 7));
      const put = (s, x, on, p, h, al, a = 1) => { const w = width(g, s, F2, 500), sh = 14 * on; if (h > .02) rr(g, x - w - sh - 7, hy - 15, w + sh + 14, 21, 6, mix(K.bg, K.on, h * a)); turned(g, x - w / 2 - sh, hy - 4.4, 0, 1 - .07 * p, 1 - .07 * p, () => say(g, s, w / 2, 4.4, F2, mix(K.t2, K.text, on), { al: "right", a })); if (on > .05) turned(g, x - 4.5, hy - 4, 0, on, on, () => icon(g, s === "Seeds" ? "chevron-down" : "chevron-up", 0, 0, 11, K.text, { lw: 2.5 })); };
      clip(g, 0, TOP, W_, Math.max(0, hh), 0, () => { const e = kr(t, 1), dy = -16 * (1 - q01(e)); g.save(); g.translate(0, dy); say(g, "Tracker", PHONE ? 32 : 17, hy, F2, K.t2); if (!PHONE) say(g, "Status", X.sg - 8, hy, F2, K.t2); g.restore(); g.save(); g.translate(0, dy * 1.2); put(PHONE ? "Next" : "Next announce", X.nx, on2, p2, h2); g.restore(); });
      // the words that went behind the edges come up over the line as titles
      clip(g, 0, TOP, W_, Math.max(0, hh), 0, () => [["Seeds", X.se, .42, on1, p1, h1], ["Peers", X.pe, .34, 0, 0, 0]].forEach(([b, xe, d, on, p, h]) => { const e = spring(t - T1 - d, 1.9, .8) - spring(t - BACK - .02, 2, .95); if (e < .02) return; g.save(); g.translate(0, hh - HH + 20 * (1 - e)); put(b, xe, on, p, h); g.restore(); }));
      // the edges
      (PHONE ? [X.se + 5, X.pe + 6] : [X.se + 9, X.pe + 9]).forEach((x, j, l) => { const d = (l.length - 1 - j) * .05, a = eo(seg(t, T1 - .06 + d, T1 + .3 + d)), b = smooth(seg(t, T1 + .98 + d, T1 + 1.3 + d)), h = H - TOP - 8; if (a > 0 && b < 1) { g.fillStyle = NIGHT ? "#6b6b73" : "#a1a1aa"; g.fillRect(x - .6, TOP + 4, 1.2, h * a * (1 - b)); } });
      say(g, "4 of 5 trackers respond.", PHONE ? 13 : 17, TOP / 2 + 6, PHONE ? 13 : 13.8, K.text, { w: 600 }); const bw = PHONE ? 34 : 133; rr(g, W_ - bw - (PHONE ? 10 : 14), TOP / 2 - 12.5, bw, 27, 7, K.on); icon(g, "megaphone", W_ - bw - (PHONE ? 10 : 14) + 17, TOP / 2 + 1, 15, K.text, { lw: 2 }); if (!PHONE) say(g, "Announce now", W_ - 118, TOP / 2 + 5.7, 13, K.text, { w: 600 });
    }); rr(g, .5, .5, W_ - 1, H - 1, 14.5, null, { line: C.line, lw: 1 });
    if (t > S1 - .95 && t < 7.4) clip(g, 0, -FT, W_, H + FT, 0, () => ptr(g, t, HAND, { s: PS, press: [S1, S2] }));
  } });
  Object.assign(FILM, { tol: .3, rest: true, mtol: .5 });
}
