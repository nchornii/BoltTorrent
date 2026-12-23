// The status bar, a piece of it.
{
  const w = PHONE ? 75 : 138 * PX, h = PHONE ? 34 : 38 * PX; film2({ title: "What’s new", u: w, h, dur: 2, calm: 1, draw(g) { const y = h / 2 + 2; if (PHONE) say(g, "What’s new", 0, y + 4.3, 12, C.t2); else { icon(g, "scroll-text", 8, y, 14.5, C.t2); say(g, "What’s new", 21, y + 4.4, 12.6, C.t2); } } });
}
