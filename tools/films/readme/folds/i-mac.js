// Install, the foot: the button for a Mac.
{
  const PW = PHONE ? 300 : 232 * PX, HH = PHONE ? 46 : 56 * PX, D = 12, T = 6; film2({ title: "Download for macOS, Apple silicon", u: PW, h: HH, dur: D, from: 1.2, calm: 3, draw(g, t) {
    const x = PHONE ? 0 : 6 * PX, bw = PHONE ? 300 : 220 * PX, bh = PHONE ? 38 : 40 * PX, y = PHONE ? 4 : 14 * PX, k = io(t, T, T + .5); rr(g, x, y, bw, bh, 9, C.ghost); const s = "macOS, Apple silicon", tw = wd(g, s, 13.4, 600), ix = x + bw / 2 - (tw + 21) / 2 + 7; say(g, s, ix + 14, y + bh / 2 + 4.8, 13.4, C.text, { w: 600 });
    clip(g, ix - 9, y + bh / 2 - 10, 18, 20, 0, () => { if (k > 0 && k < 1) icon(g, "arrow-down", ix, y + bh / 2 - 21 * (1 - k), 14.5, C.text, { lw: 2.5 }); icon(g, "arrow-down", ix, y + bh / 2 + (k < 1 ? 21 * k : 0), 14.5, C.text, { lw: 2.5 }); });
  } });
}
