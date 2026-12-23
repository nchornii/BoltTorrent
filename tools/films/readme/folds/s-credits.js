// The status bar, its right end: it takes what the other pieces leave of the line.
{
  const w = PHONE ? 300 - 57 - 75 - 65 : (830 - 120 - 140 - 130) * PX, h = PHONE ? 34 : 38 * PX; film2({ title: "Credits", u: w, h, dur: 2, calm: 1, draw(g) { const y = h / 2 + 2, z = PHONE ? 12 : 12.6; say(g, "Credits", w, y + 4.4, z, C.t2, { al: "right" }); if (!PHONE) icon(g, "users", w - wd(g, "Credits", z) - 14, y, 14.5, C.t2); } });
}
