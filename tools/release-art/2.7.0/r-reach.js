// fold
// A row of the page, written by rows.py: change it there.
rowFilm({ title: "Can others reach you? Nobody so far, the router is asked, and they come", dur: 24, from: 0, calm: 2, draw(g, t) { const R = o => prow(g, t, o);
  const GO = 10.5, OPEN = 12.4, BACK = 21.6;
  R({ n: "Can others reach you?", sub: "Settings, Network says it, and asks the router for you", subS: "The router is asked for you", sign: [[0, "network", C.t2], [OPEN, "network", C.acc], [BACK, "network", C.t2]], right: [["nobody so far"], [GO, PHONE ? "asking…" : "asking the router…"], [OPEN, "1 connected"], [OPEN + 1.5, "4 connected"], [OPEN + 3, "12 connected"], [OPEN + 4.8, "37 connected"], [BACK, "nobody so far"]], rc: s => s[0] === "n" ? C.amber : s[0] === "a" ? C.t2 : C.text });
} });
