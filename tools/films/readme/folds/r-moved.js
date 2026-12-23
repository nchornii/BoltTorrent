// Moving from qBittorrent: everything it had is counted over.
{
  const D = 24, GO = 9, AT = [9.7, 10.3, 11, 11.8], N = [48, 112, 170, 214];
  rowFilm({ title: "Moving from qBittorrent: 214 of 214 torrents came over", dur: D, calm: 1, draw(g, t) {
    const f = t < GO + .5 ? 1 : AT.reduce((a, T, i) => a + spring(t - T, 1.7, .95) * (N[i] - (N[i - 1] || 0)) / 214, 0); prow(g, t, { n: "Moving from qBittorrent", nS: "From qBittorrent", sub: "Everything in one go, your files stay where they are", subS: "Everything in one go", sign: [[0, "folder-input", C.t2]], pc: [["100%"], [GO + .1, "0%"], ...AT.map((T, i) => [T, Math.round(N[i] / 2.14) + "%"])], right: [["214 of 214"], [GO + .1, "0 of 214"], ...AT.map((T, i) => [T, `${N[i]} of 214`])], rc: () => C.text }); rowBar(g, clamp(f), t < GO + .5 ? into(t, GO, GO + .4) : 0, C.fill);
  } });
}
