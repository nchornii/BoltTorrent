// fold
// New trophies: the program's own files, moving as they do there (tools/films/trophy.py). Beats, a round of 15 s:
//  0     the rocket lives in the large place; Old-timer has one day to go: its top still lies in the shade
//  1.20  the day is over: the colour climbs to the top of the tree (0.55), "1 day to go" turns into the date
//  2.40  the tree draws together into a seed, the seed jumps to the large place (the move of this film, 0.75); the rocket makes room and goes to Earlier, the row moves up
//  3.00  the seed is down: the tree grows, blossoms, turns green, an owl looks out: its own arrival, 3 s, untouched. 25 becomes 26, the words come
//  6.00  it lives. Still
//  8.15  the pointer rests on the rocket. 9.00 the tree has ended its loop and rests, the rocket lives (one of the row lives while the pointer is on it, the large one waits)
//  12.00 the pointer goes. 12.9 the page is scrolled on: the card of the beginning comes from below
{
  const D = 15, DAY = 1.2, SEED = 2.4, GROW = 3, REST = 9, BACK = 12.9, H = PHONE ? 294 : 212, LG = PHONE ? 112 : 150, LX = PHONE ? 8 : 14, LY = PHONE ? 38 : 44, WX = LX + LG + (PHONE ? 12 : 18), S = PHONE ? 68 : 80, CW = PHONE ? 92 : 98, RX = PHONE ? 12 : U - 14 - 3 * CW - 18, RY = PHONE ? 158 : 40, GAPS = PHONE ? 0 : 18;
  const cx = i => RX + CW * (i + .5) + (i > 0 ? GAPS : 0), sy = RY + 20, tro = (g, ref, x, y, s) => { g.save(); g.translate(x, y); g.scale(s / 100, s / 100); g.drawImage({ href: "trophy:" + ref }, 0, 0, 100, 100); g.restore(); }, GR = C.card.slice(1), rise = t => .06 + .88 * lerp(.86, 1.06, io(t, DAY, DAY + .55));
  // a trophy on its way: in its colours as high as it has come, the rest in the shade
  const ahead = (g, key, x, y, s, lit) => { const h = s * clamp(lit); if (h < s) clip(g, x, y - 2, s, s - h + 2, 0, () => tro(g, `${key}~${GR}`, x, y, s)); if (h > 0) clip(g, x, y + s - h, s, h + 2, 0, () => tro(g, key, x, y, s)); };
  const place = (g, t, x, name, foot, o = {}) => { say(g, name, x, sy + S + 15, 12, o.next ? C.t2 : C.text, { al: "center", w: 600 }); fig(g, foot, t, x, sy + S + 30, 11.5, o.next ? C.text : C.t3, { al: "center", w: o.next ? 500 : 400 }); };
  const large = (g, t, list, y = 0) => list.forEach(([s, x, yy, size, c, o], i) => fig(g, s, t - i * .05, WX + x, LY + yy + y, size, c, { track: -.006, ...o }));
  inner({ title: "The awards of Statistics. Old-timer has one day to go; its colour climbs to the top, it draws together into a seed, jumps to the large place and grows there as a tree with blossoms, leaves and an owl", dur: D, calm: 7.2, h: H, draw(g, t, W_) {
    card(g, 0, 0, W_, H); say(g, "Awards", 14, 25, 13.5, C.text, { w: 600 }); fig(g, [["25 of 64"], [GROW + .1, "26 of 64"], [BACK + .1, "25 of 64"]], t, 14 + wd(g, "Awards", 13.5, 600) + 9, 25, 12.4, C.t2); if (!PHONE) say(g, "All awards →", W_ - 14, 25, 12.4, C.t2, { al: "right" });
    clip(g, 1, 33, W_ - 2, H - 34, 14, () => {
      const up = io(t, BACK, BACK + .75), first = t < BACK + .8 ? 0 : 1; g.save(); g.translate(0, -(H - 20) * up); if (up < 1) scene(g, t); g.restore(); if (up > 0) { g.save(); g.translate(0, (H - 20) * (1 - up)); scene(g, t - D); g.restore(); }
    });
    function scene(g, t) {
      const go = io(t, SEED + .02, SEED + .62), mv = i => give(t, SEED + .1, i, 1.7, .88), was = t < SEED + .7;
      // the large place
      if (t < GROW) { const k = 1 - into(t, SEED - .02, SEED + .16); if (k > .01) { g.save(); g.globalAlpha *= k; clip(g, WX - 4, LY, 220, LG, 0, () => words(g, t, ["Sharing", "Terabyte", ["Upload 1 TB in all"], "17 Dec 2026"], -14 * (1 - k), 0)); g.restore(); } }
      else words(g, t, ["Constancy", "Old-timer", PHONE ? ["A year since the first day", "in the history"] : ["A year since the first day", "in the history"], "22 Dec 2026"], 0, GROW + .25);
      if (t >= GROW && t < GROW + 3) tro(g, "veteran_in@3", LX, LY, LG); if (t >= GROW + 3 && t < REST) tro(g, "veteran@6", LX, LY, LG); if (t >= REST) tro(g, "veteran", LX, LY, LG);
      // the row: Earlier and Ahead
      const E0 = into(t, SEED, SEED + .24); say(g, "Earlier", RX + 6, RY + 9, 11.5, C.t3); say(g, "Ahead", RX + CW + GAPS + 6, RY + 9, 11.5, C.t3);
      clip(g, RX - 4, RY + 12, 3 * CW + GAPS + 8, H, 0, () => {
        if (E0 < 1) { g.save(); g.translate(0, 130 * E0); tro(g, "full_moon", cx(0) - S / 2, sy, S); place(g, t, cx(0), "Full moon", "27 Nov 2026"); g.restore(); }
        const m1 = mv(0), m2 = mv(2), x1 = lerp(cx(2), cx(1), m1); ahead(g, "streak_30", x1 - S / 2, sy, S, .8); place(g, t, x1, "Marathon", "7 days to go", { next: 1 });
        if (t > SEED) { const x2 = lerp(cx(2) + CW + 10, cx(2), m2); ahead(g, "night_owl", x2 - S / 2, sy, S, .62); place(g, t, x2, "Night owl", "11 nights to go", { next: 1 }); }
        // Old-timer: its last bit of colour, and the seed it becomes
        if (t < SEED + .16) { const k = 1 - io(t, SEED - .06, SEED + .15), q = tap(t, SEED - .1), done = io(t, DAY + .3, DAY + .6); g.save(); g.translate(cx(1), sy + S * .93); g.scale(k * (1 + .05 * q), k * (1 - .07 * q)); g.translate(-S / 2, -S * .93); const lit = rise(t); if (k > .02) ahead(g, "veteran", 0, 0, S, lit > .985 ? 1 : lit); g.restore(); const f = 1 - into(t, SEED - .06, SEED + .1); if (f > .02) { g.save(); g.globalAlpha *= f; say(g, "Old-timer", cx(1), sy + S + 15, 12, mix(C.t2, C.text, done), { al: "center", w: 600 }); fig(g, [["1 day to go"], [DAY + .3, "22 Dec 2026"]], t, cx(1), sy + S + 30, 11.5, mix(C.text, C.t3, done), { al: "center", w: 500 }); g.restore(); } }
        if (t > GROW) { const p = t > 7.9 ? io(t, 8.3, 8.45) * (1 - io(t, 12.02, 12.2)) : 0; if (p > 0) rr(g, cx(0) - CW / 2 + 2, sy - 5, CW - 4, S + 42, 12, C.up); const k = io(t, GROW, GROW + .3); g.save(); g.globalAlpha *= k; place(g, t, cx(0), "Terabyte", "17 Dec 2026"); g.restore(); }
      });
      // the rocket goes from the large place to Earlier; there it rests until the pointer is on it
      const fx = lerp(LX, cx(0) - S / 2, go), fy = lerp(LY, sy, go) - Math.sin(Math.PI * go) * 16, fs = lerp(LG, S, go), alive = t < SEED + .62 || t >= REST && t < 12; tro(g, alive ? "up_1t@0" : "up_1t", fx, fy, fs);
      // the seed: over the row and the words, on one arc
      const q = io(t, SEED + .1, GROW), a = t > SEED + .06 && t < GROW + .3 ? 1 : 0; if (a) { const x0 = cx(1), y0 = sy + S * .93, x1 = LX + LG / 2, y1 = LY + LG * .9, x = lerp(x0, x1, q), y = lerp(y0, y1, q) - Math.sin(Math.PI * q) * (PHONE ? 96 : 104), v = Math.sin(Math.PI * q), z = 1 - io(t, GROW + .04, GROW + .28), r = 4.6 * Math.min(1, spring(t - SEED - .06, 4, .8)) * z; if (r > .1) { rr(g, x - r, y - r, 2 * r, 2 * r, r, C.acc); for (let i = 1; i < 4; i++) { const w = clamp(q - i * .035); if (v > .15 && q < 1) { const X = lerp(x0, x1, w), Y = lerp(y0, y1, w) - Math.sin(Math.PI * w) * (PHONE ? 96 : 104), R = r * (1 - i * .22); rr(g, X - R, Y - R, 2 * R, 2 * R, R, mix(C.card, C.acc, .55 - i * .13)); } } } }
      if (t > 7.4 && t < 13) ptr(g, t, [[7.5, W_ * .72, H + 26], [8.45, cx(0) + 12, sy + S * .62, .92, -.18], [12.9, W_ * .8, H + 30, .92, .18]], { s: PS });
    }
    function words(g, t, [k, n, rule_, when], dy, T) { const s = i => T ? [[""], [T + i * .06, ""]] : 0, put = (i, str, y, size, c, o = {}) => { if (!T) return say(g, str, WX, LY + y + dy, size, c, o); const b = eo(seg(t, T + i * .07, T + .34 + i * .07)); if (b <= 0) return; g.save(); g.globalAlpha *= b; say(g, str, WX, LY + y + 16 * (1 - b), size, c, o); g.restore(); }, y0 = PHONE ? 22 : 40;
      put(0, k, y0, 12, C.t3); put(1, n, y0 + 24, PHONE ? 18 : 21, C.text, { w: 600, fam: "InterDisplay", track: -.014 }); rule_.forEach((r, i) => put(2 + i, r, y0 + 46 + i * 18, PHONE ? 11.8 : 13, C.t2, { w: 400 })); put(4, when, y0 + 46 + rule_.length * 18 + 4, 12, C.t3, { w: 400 }); }
  } });
}
