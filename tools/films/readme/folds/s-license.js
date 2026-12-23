// The status bar, a piece of it.
{
  const w = PHONE ? 57 : 120 * PX, h = PHONE ? 34 : 38 * PX; film2({ title: "GPL-3.0", u: w, h, dur: 2, calm: 1, draw(g) { const y = h / 2 + 2; if (PHONE) say(g, "GPL-3.0", 0, y + 4.3, 12, C.t2); else { icon(g, "file-text", 8, y, 14.5, C.t2); say(g, "GPL-3.0", 21, y + 4.4, 12.6, C.t2); } } });
}
