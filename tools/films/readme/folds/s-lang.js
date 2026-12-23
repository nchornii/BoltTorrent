// The status bar, a piece of it.
{
  const w = PHONE ? 65 : 130 * PX, h = PHONE ? 34 : 38 * PX; film2({ title: "Translate", u: w, h, dur: 2, calm: 1, draw(g) { const y = h / 2 + 2; if (PHONE) say(g, "Translate", 0, y + 4.3, 12, C.t2); else { icon(g, "languages", 8, y, 14.5, C.t2); say(g, "Translate", 21, y + 4.4, 12.6, C.t2); } } });
}
