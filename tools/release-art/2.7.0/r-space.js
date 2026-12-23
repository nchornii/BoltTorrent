// fold
// As in the README (tools/films/readme/folds/r-space.js), copied by rows.py.
// Free up space: the bar is the disk. It is nearly full, the biggest go, it is half empty.
{
  const D = 24, GO = 8, BACK = 16.5;
  rowFilm({ title: "Free up space: a disk with 8 GB left gets 118 GB", dur: D, calm: 1, draw(g, t) {
    const k = spring(t - GO, 1.3, .95) - io(t, BACK, BACK + 4.6), f = lerp(.97, .54, k), full = 1 - clamp(k * 3); prow(g, t, { n: "Free up space", sub: "What takes the most stands first", subS: "The biggest stand first", sign: [[0, "hard-drive", C.t2]], pc: [["97%"], [GO + .1, "54%"], [BACK + 1.7, "63%"], [BACK + 2.4, "78%"], [BACK + 3.1, "91%"], [BACK + 3.9, "97%"]], right: [["8 GB free"], [GO + .1, "118 GB free"], [BACK + 1.7, "95 GB free"], [BACK + 2.4, "56 GB free"], [BACK + 3.1, "23 GB free"], [BACK + 3.9, "8 GB free"]], rc: s => s[0] === "8" && s[1] === " " ? C.amber : C.text }); rowBar(g, f, 0, mix(C.fill, C.amber, full));
  } });
}
