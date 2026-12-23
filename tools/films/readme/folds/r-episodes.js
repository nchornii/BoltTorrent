// New episodes: one more is out, and it comes by itself.
{
  const D = 24, N = [[4.4, 7.6, "E05"], [15.6, 18.8, "E06"]];
  rowFilm({ title: "New episodes by themselves: episode five is out and downloads, then episode six", dur: D, calm: 1, draw(g, t) {
    let f = 1, off = 0; for (const [a, b] of N) { if (t >= a && t < a + .5) off = into(t, a, a + .4); if (t >= a + .5 && t < b + .4) f = smooth(seg(t, a + .6, b)) * .6 + seg(t, a + .6, b) * .4; }
    prow(g, t, { n: "New episodes by themselves", nS: "New episodes", sub: "Asked for once, then they come as they are out", subS: "Asked for once", sign: [[0, "rss", C.t2]], pc: [["E04"], ...N.map(([a, , n]) => [a, n]), [D - .9, "E04"]], right: [["Downloaded"], ...N.flatMap(([a, b], i) => [[a, i ? "↓ 24.6 MB/s" : "↓ 18.2 MB/s"], [b, "Downloaded"]])] }); rowBar(g, f, off, C.fill);
  } });
}
