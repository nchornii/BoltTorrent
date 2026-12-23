// story
// The cover, "BoltTorrent 2.7: ask away". The program's own box of Ctrl+P, up close; what is typed and what it answers are true. Beats (seconds of the film; cause -> answer -> settle):
//  0.00 "Ask away" stands in the box, the pointer rests beside it: the still of the cover                                            until 1.3
//  1.30 the pointer goes down and out · 1.75 the words are taken back · 2.20 "at night" is typed · 2.85 the box opens: Other limits on a schedule      3.3 still
//  4.45 "port closed" instead · 5.30 Incoming connections                                                                            6.0 still; the pointer comes back
//  6.75 it rests on the answer, 7.10 presses: the answer turns lemon, and its lemon runs together into the caret while the box closes (7.24 to 7.80, the move of this film)
//  8.00 the caret writes "Ask away" · 8.85 the pointer is at its place and turns once round itself, content                             9.65 still
{
  const D = 10, H = 480, S = 3.2, X = 60, W_ = (FW - 2 * X) / S, FH = 58, RW_ = 46, TX_ = 48, SZ = 26, BY = 37.4, GO = 7.1, RUN = GO + .14, SHUT = RUN + .56;
  const WORDS = [["Ask away", 8 - D, .072, 1.75], ["at night", 2.2, .062, 4.4], ["port closed", 4.68, .05, GO + .02], ["Ask away", 8, .072, D + 1.75]], ANS = [["Other limits on a schedule", "Settings → Speed", "gauge", 2.9, 4.42], ["Incoming connections", "Settings → Network", "network", 5.3, 99]];
  const hide = (g, x, y, w, h, fn) => { if (w <= .3 || h <= .3) return; g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); fn(); g.restore(); }, F = { w: 500, track: -.012 };
  // how many letters stand: typed one by one, taken back from the end in 0.2 s
  const count = ([s, T, d, E], t) => t < T ? 0 : t < E ? Math.min(s.length, 1 + Math.floor((t - T) / d)) : Math.max(0, s.length - 1 - Math.floor((t - E) / (.2 / s.length))), len = (g, s, n) => n ? wd(g, s.slice(0, n), SZ, 500, "Inter", -.012) : 0;
  const caretX = (g, t) => { return TX_ + WORDS.reduce((m, w) => { const n = count(w, t); return n ? len(g, w[0], n) : m; }, 0) + 1.5; };
  const open_ = t => spring(t - 2.85, 1.7, .86) - spring(t - RUN - .2, 1.8, .95), mixR = (a, b, k) => a.map((v, i) => lerp(v, b[i], k));
  film({ title: "BoltTorrent 2.7: ask away. The search box of BoltTorrent up close. “At night” is typed and it answers with other limits on a schedule, “port closed” with incoming connections. The answer is pressed, runs together into the caret, and the caret writes “Ask away”.", w: FW, h: H, dur: D, calm: .6, tol: .3, rest: true, mtol: .6, draw(g, t) { ground(g, H, () => {
    brandName(g, X, 47, 262, INK, INK); txt(g, "2.7", FW - X, 81, 47, INK, { w: 600, al: "right", track: -.02 });
    const pr = press(t, GO), hot = io(t, GO - .03, GO + .07), P0 = [7, FH + 6, W_ - 14, RW_ - 12.5, 9], o = open_(t), h = FH + RW_ * o, y0 = 277 - h * S / 2 + (o > 0 ? 8 * clamp(o) : 0); inZ(g, X, y0, S, () => {
      for (let i = 0; i < 14; i++) { const e = (i + .5) / 14, s = 11 * (1 - 2 * e); g.save(); g.globalAlpha *= .4 * Math.exp(-Math.pow((e - .5) * 3.2, 2)) * 1.62 / 14; rr(g, -s, -s + 4.5, W_ + 2 * s, h + 2 * s, 17 + s, "#1e2100"); g.restore(); }
      rr(g, 0, 0, W_, h, 17, C.card);
      clip(g, 0, 0, W_, h, 17, () => {
        const k = clamp(o); if (k > .02) { g.fillStyle = C.line; g.fillRect(0, FH - .5, W_, 1); }
        // the answer; pressed it is lemon
        if (t > 2.8 && t < RUN) turned(g, W_ / 2, P0[1] + P0[3] / 2, 0, 1 - .015 * pr, 1 - .015 * pr, () => { g.translate(-W_ / 2, -P0[1] - P0[3] / 2); rr(g, ...P0, mix("#33343a", LEMON, hot)); if (hot < .5) rr(g, P0[0] + 2.4, P0[1] + 8, 2.6, P0[3] - 16, 1.3, LEMON); });
        ANS.forEach(([a, b, ic, T, E]) => { const e = smooth(seg(t, T, T + .2)), gone = t > E ? seg(t, E, E + .05) : t > RUN - .05 ? seg(t, RUN - .05, RUN) : 0; if (e < .02 || gone >= 1) return; const m = FH + 6 + P0[3] / 2 + 7 * (1 - e), c = hot > .5; g.save(); g.globalAlpha *= e; hide(g, 0, FH + 1, W_ * (1 - gone), RW_, () => { icon(g, c ? "fill/" + ic : ic, 27, m, 16, c ? C.ink : C.text, { lw: 2 }); say(g, a, TX_, m + 5.5, 15.4, c ? C.ink : C.text, { w: 600 }); say(g, b, W_ - 19, m + 4.6, 12.6, c ? C.ink : C.t2, { al: "right" }); }); g.restore(); });
        // the field
        icon(g, "search", 28, FH / 2 + .2, 21, LEMON, { lw: 2.3 }); WORDS.forEach(w => { const n = count(w, t); if (n) hide(g, TX_ - 3, 6, len(g, w[0], n) + 3.6, FH - 12, () => say(g, w[0], TX_, BY, SZ, C.text, F)); });
        rr(g, W_ - 53, FH / 2 - 12.5, 35, 25, 7, C.up, { line: C.line2, lw: 1 }); say(g, "Esc", W_ - 35.5, FH / 2 + 4.4, 12.4, C.t2, { al: "center" });
      }); rr(g, .5, .5, W_ - 1, h - 1, 16.5, null, { line: C.edge, lw: 1 });
      // the lemon of the answer runs together into the caret
      const cx = caretX(g, t), CR = [cx, FH / 2 - 14.5, 2.8, 29, 1.4], q = io(t, RUN, SHUT); if (t >= RUN && q < 1) { const qy = io(t, RUN + .08, RUN + .4), L = lerp(P0[0], CR[0], io(t, RUN, RUN + .26)), R_ = lerp(lerp(P0[0] + P0[2], W_ - 62, io(t, RUN, RUN + .26)), CR[0] + CR[2], io(t, RUN + .22, SHUT)); rr(g, L, lerp(P0[1], CR[1], qy), R_ - L, lerp(P0[3], CR[3], qy), lerp(P0[4], CR[4], io(t, SHUT - .14, SHUT)), LEMON); }
      else { const typing = WORDS.some(([s, T, d, E]) => t > T - .3 && t < T + s.length * d + .5 || t > E - .2 && t < E + .5), on = typing || t < 1.3 || t > SHUT || Math.floor((t - 3.35) / .55) % 2 === 0; if (on && !(t > GO + .02 && t < RUN)) rr(g, ...CR, LEMON); }
    });
    const REST_ = [880, 292]; ptr(g, t, [[-1, ...REST_], [2.05, 1120, H + 130, .75, -.2], [2.2, 1300, H + 130, .1, 0], [6.75, 806, 394, .95, .22], [8.75, ...REST_, .85, .3]], { s: 3.7, press: [GO], spin: [8.85], show: v => v < 2.05 || v > 5.8 });
  }); } });
}
