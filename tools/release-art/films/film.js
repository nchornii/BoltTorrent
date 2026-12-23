// The engine of a release film. Everything on the stage is a function of the time, so film.py can ask for any moment, and for
// the moments between two frames, which is the motion blur. A film sets FILM = { dur, still, seek(ms) } and START().
//   * seek(t) may not remember anything from another call: the frames are drawn in any order, by several browsers.
//   * the end meets the beginning: at `dur` everything is where it was at 0.
// Opened by hand the page plays by itself; ?t=1200 holds one moment, ?speed=0.3 plays slowly.
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const mix = (a, b, p) => a + (b - a) * p;
const TAU = Math.PI * 2;
// What changes at once (a typed letter) has to do it at the start of a frame, or the blur shows both states over each other.
const FRAME = 1000 / 30;

const E = {
  lin: (p) => p,
  out: (p) => 1 - (1 - p) ** 4,
  out3: (p) => 1 - (1 - p) ** 3,
  in: (p) => p ** 3,
  io: (p) => (p < 0.5 ? 8 * p ** 4 : 1 - (-2 * p + 2) ** 4 / 2),
  io3: (p) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2),
  hop: (p) => Math.sin(p * Math.PI),
};
// how far between a and b, eased
const seg = (t, a, b, e = E.lin) => e(clamp((t - a) / (b - a)));
// keys: [[ms, value], [ms, value, ease of the way there], …]; values may be numbers or arrays of them
const track = (t, keys) => {
  if (t <= keys[0][0]) return keys[0][1];
  for (let i = 1; i < keys.length; i++) {
    const [t1, v1, e] = keys[i], [t0, v0] = keys[i - 1];
    if (t < t1) {
      const p = (e || E.io3)((t - t0) / (t1 - t0));
      return Array.isArray(v0) ? v0.map((v, k) => mix(v, v1[k], p)) : mix(v0, v1, p);
    }
  }
  return keys[keys.length - 1][1];
};
// the same "random" number for the same i, every time
const rnd = (i) => { const v = Math.sin(i * 127.1 + 311.7) * 43758.5453; return v - Math.floor(v); };

const $ = (q, root = document) => root.querySelector(q);
const $$ = (q, root = document) => [...root.querySelectorAll(q)];
const make = (tag, cls, html, into) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (html != null) e.innerHTML = html;
  if (into) into.append(e);
  return e;
};
const show = (el, on) => { el.style.visibility = on ? "" : "hidden"; };

// a line of the phrase, cut into letters that rise out of a mask and leave upwards
const letters = (el, text) => [...text].map((c) => $(".c", make("span", "m", `<span class="c">${c === " " ? "&nbsp;" : c}</span>`, el)));
const rise = (cs, t, at, out, { step = 20, len = 720 } = {}) => cs.forEach((c, i) => {
  const a = seg(t, at + i * step, at + i * step + len, E.out), b = seg(t, out + i * step * 0.4, out + i * step * 0.4 + 380, E.in);
  c.style.transform = `translateY(${118 * (1 - a) - 118 * b}%)`;
});

// The card of the app: comes up softly at `at`, goes at `out`; the button `go` gives way when it is pressed at `press`
const card = (el, t, at, out, x, y) => {
  const o = seg(t, at, at + 380, E.out) * (1 - seg(t, out, out + 260, E.io3));
  show(el, o > 0);
  el.style.opacity = o;
  el.style.transform = `translate(${x}px,${y + 26 * (1 - seg(t, at, at + 480, E.out))}px) scale(${0.97 + 0.03 * o})`;
};
const pressed = (el, t, press) => {
  el.style.transform = `scale(${1 - 0.055 * seg(t, press - 110, press, E.out3) * (1 - seg(t, press + 20, press + 200, E.out3))})`;
};
// The pointer. path: [[ms, x, y], …]; it dips a little when it presses
const pointer = (into, size = 74) => {
  const el = make("div", "pointer", `<svg viewBox="-2 -2 20 26" width="${size}" height="${size * 1.3}"><path d="M0 0V18.2L4.3 14.3L7 20.8L10.2 19.5L7.5 13.1L13.3 12.7Z" fill="#0a0a0b" stroke="#fff" stroke-width="1.7" stroke-linejoin="round"/></svg>`, into);
  return (t, path, press, o = 1) => {
    const [x, y] = track(t, path.map(([ms, px, py]) => [ms, [px, py], E.io3]));
    const p = seg(t, press - 100, press, E.out3) * (1 - seg(t, press + 30, press + 240, E.out3));
    el.style.transform = `translate(${x}px,${y}px) scale(${1 - 0.14 * p})`;
    el.style.opacity = o;
  };
};

addEventListener("load", async () => {
  await Promise.all(["700 40px Display", "600 40px Display", "400 20px Text", "600 20px Text"].map((f) => document.fonts.load(f)));
  await document.fonts.ready;
  START();
  const q = new URLSearchParams(location.search);
  window.READY = true;
  if (q.has("render")) return FILM.seek(0);
  if (q.has("t")) return FILM.seek(Number(q.get("t")));
  const k = Number(q.get("speed") || 1), from = performance.now();
  const run = (now) => { FILM.seek(Math.max(0, (now - from) * k) % FILM.dur); requestAnimationFrame(run); };
  requestAnimationFrame(run);
});
