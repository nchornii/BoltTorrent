// Take it back: the row is thrown out of the list and comes back to its place.
{
  const D = 24, OUT = 13, KEY = 15.9;
  rowFilm({ title: "Take it back: the row leaves the list, Ctrl+Z, and it is back in its place", dur: D, calm: 1, draw(g, t) {
    string(g, passed(t)); clip(g, -2, 2 * PX, UR + 2, RHh - 2 * PX, 0, () => {
      const gone = into(t, OUT, OUT + .36) - spring(t - KEY - .04, 1.7, .86), x = gone * (UR + 20), n = spring(t - OUT - .3, 2, .86) - into(t, KEY + .06, KEY + .24), y = RC;
      if (x < UR + 10) { g.save(); g.translate(x, 0); prow(g, t, { noline: 1, n: "Take it back", sub: "To its old place, without another check", subS: "Back to its old place", sign: [[0, UPL, C.fill]], f: .71, tr: PHONE ? C.track : C.line2, pc: "1.4×", right: [["↑ 2.6 MB/s"], [6.2, "↑ 3.8 MB/s"], [20.4, "↑ 2.6 MB/s"]] }); g.restore(); }
      if (n > .01) { g.save(); g.translate(0, (1 - n) * 48); icon(g, "undo-2", 10, y, 17, C.t2); const p = io(t, KEY - .07, KEY) * (1 - io(t, KEY + .08, KEY + .2)), s = PHONE ? "Removed" : "Removed by mistake", x0 = 33 + wd(g, s, 13.5) + 16; say(g, s, 33, y + 4.7, 13.5, C.t2); [["Ctrl", 0, 46], ["Z", 52, 28]].forEach(([k, dx, bw]) => { rr(g, x0 + dx, y - 10, bw, 23, 6.5, NIGHT ? "#45464c" : "#c9c6bd"); rr(g, x0 + dx, y - 13 + 2.6 * p, bw, 23, 6.5, mix(C.up, C.acc, p)); say(g, k, x0 + dx + bw / 2, y + 3.4 + 2.6 * p, 12.6, mix(C.text, C.onacc, p), { al: "center", w: 600 }); }); g.restore(); }
    });
  } });
}
