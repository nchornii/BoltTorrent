// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "A complete torrent stays complete: its files are not found, it stands and waits, they are found and it seeds on. The bar is full all the time", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const LOST = 6.5, OK = 12.5, w = PHONE ? "not found" : "files not found";
  R({ n: "A complete torrent stays complete", nS: "Stays complete", sub: "It never downloads again by itself", subS: "Never downloaded again", sign: [[0, UPL, C.fill], [LOST, "fill/triangle-alert", C.red], [OK, UPL, C.fill]], pc: "100%", right: [["↑ 4.2 MB/s"], [LOST, w], [OK, "↑ 1.6 MB/s"], [OK + 1.6, "↑ 4.2 MB/s"]], rc: s => s === w ? C.red : C.text }); rowBar(g, 1, 0, mix(C.fill, C.t2, io(t, LOST, LOST + .3) * (1 - io(t, OK, OK + .3))));
} });
