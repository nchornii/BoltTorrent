// Search: the sources answer one after another.
{
  const D = 24, GO = 5, AT = [6.1, 6.9, 8.2, 9.6], N = [38, 97, 160, 214];
  rowFilm({ title: "Search from the first minute: four sources answer, 214 found", dur: D, calm: 1, draw(g, t) {
    const f = t < GO + .5 ? 1 : AT.reduce((a, T) => a + spring(t - T, 1.7, .95) / 4, 0); prow(g, t, { n: "Search from the first minute", nS: "Search at once", subS: "Internet Archive built in", sub: "The Internet Archive is built in", sign: [[0, "telescope", C.t2]], pc: [["4 of 4"], [GO + .1, "0 of 4"], ...AT.map((T, i) => [T, `${i + 1} of 4`])], right: [["214 found"], [GO, "looking"], ...AT.map((T, i) => [T, `${N[i]} found`])], rc: s => s[0] === "l" ? C.t2 : C.text }); rowBar(g, clamp(f), t < GO + .5 ? into(t, GO, GO + .4) : 0, C.fill);
  } });
}
