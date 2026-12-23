// Flat films of the interface. A film is a function of time: draw(g, t) for the canvas, or its own passes on the graphics card.
// The frame is 1440 by 960 units. Moments of an open shutter are added up in linear light.
"use strict";
const W = 1440, H = 960, TAU = Math.PI * 2, LEMON = "#e4f21a", INK = "#0a0a0b", PAPER = "#f4f4ef";
let FILM = null, gl, cv; const film = f => { FILM = f; };
// ---- time ------------------------------------------------------------------------------------------------
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), lerp = (a, b, k) => a + (b - a) * k, seg = (t, a, b) => clamp((t - a) / (b - a));
const smooth = x => { x = clamp(x); return x * x * x * (x * (6 * x - 15) + 10); }, io = (t, a, b) => smooth(seg(t, a, b));
const eo = x => 1 - Math.pow(1 - clamp(x), 3.4), ei = x => Math.pow(clamp(x), 2.6), out = (t, a, b) => eo(seg(t, a, b)), into = (t, a, b) => ei(seg(t, a, b));
function spring(t, f = 1.8, z = .8) { if (t <= 0) return 0; if (z >= 1) { const w = TAU * f; return 1 - Math.exp(-w * t) * (1 + w * t); } const w = TAU * f, d = w * Math.sqrt(1 - z * z); return 1 - Math.exp(-z * w * t) * (Math.cos(d * t) + z * w / d * Math.sin(d * t)); }
// a value that is asked for new places one after another: [[t, value, f, z], …]; springs add up, so nothing starts or stops with a jerk
const chase = (steps, t) => { let v = steps[0][1]; for (let i = 1; i < steps.length; i++) v += (steps[i][1] - steps[i - 1][1]) * spring(t - steps[i][0], steps[i][2] || 1.8, steps[i][3] || .85); return v; };
const hash = n => { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };
// a hand: long eased moves between places, [[arrive, x, y, seconds of travel], …], along a slight arc
function hand(steps, t) { let [, x, y] = steps[0]; for (let i = 1; i < steps.length; i++) { const [T, nx, ny, d = .7, bow = .1] = steps[i], k = smooth(seg(t, T - d, T)); if (k <= 0) break; const dx = nx - x, dy = ny - y, b = Math.sin(Math.PI * k) * bow; x += dx * k - dy * b; y += dy * k + dx * b; } return [x, y]; }
const press = (t, T) => io(t, T - .1, T) * (1 - io(t, T + .06, T + .3));
// ---- colour ----------------------------------------------------------------------------------------------
const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)), mix = (a, b, k) => { const p = rgb(a), q = rgb(b); return "#" + p.map((v, i) => Math.round(lerp(v, q[i], clamp(k))).toString(16).padStart(2, "0")).join(""); };
const lin = h => rgb(h).map(v => Math.pow(v / 255, 2.2));
// ---- drawing ---------------------------------------------------------------------------------------------
const ICONS = new Map(), BRAND = {};
function parseIcon(name, svg) {
  const root = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement, list = [], n = (e, a) => +e.getAttribute(a) || 0, vb = (root.getAttribute("viewBox") || "0 0 24 24").split(/\s+/).map(Number);
  for (const e of root.querySelectorAll("path,circle,rect,line,polyline,polygon,ellipse")) {
    const p = new Path2D(), T = e.tagName; if (T === "path") p.addPath(new Path2D(e.getAttribute("d")));
    if (T === "circle") p.arc(n(e, "cx"), n(e, "cy"), n(e, "r"), 0, TAU); if (T === "ellipse") p.ellipse(n(e, "cx"), n(e, "cy"), n(e, "rx"), n(e, "ry"), 0, 0, TAU);
    if (T === "rect") p.roundRect(n(e, "x"), n(e, "y"), n(e, "width"), n(e, "height"), n(e, "rx")); if (T === "line") { p.moveTo(n(e, "x1"), n(e, "y1")); p.lineTo(n(e, "x2"), n(e, "y2")); }
    if (T[0] === "p" && T !== "path") { e.getAttribute("points").trim().split(/[\s,]+/).map(Number).reduce((a, v, i, l) => { if (i % 2) (i > 1 ? p.lineTo : p.moveTo).call(p, l[i - 1], v); return a; }, 0); if (T === "polygon") p.closePath(); }
    const at = (a, d) => { for (let x = e; x && x.getAttribute; x = x.parentElement) if (x.hasAttribute(a)) return x.getAttribute(a); return d; };
    list.push({ p, fill: at("fill", "#000") !== "none", stroke: at("stroke", "none") !== "none", w: +at("stroke-width", 2), rule: at("fill-rule", "nonzero") });
  }
  ICONS.set(name, { list, size: vb[2] });
}
const rr = (g, x, y, w, h, r, c, o = {}) => { if (w <= 0 || h <= 0) return; g.beginPath(); g.roundRect(x, y, w, h, clamp(r, 0, Math.min(w, h) / 2)); if (c) { g.fillStyle = c; g.fill(); } if (o.line) { g.strokeStyle = o.line; g.lineWidth = o.lw || 2; g.stroke(); } };
const font = (g, size, w = 600, fam = "InterDisplay", track = -.012) => { g.font = `${w} ${size}px ${fam}`; g.letterSpacing = track * size + "px"; };
const txt = (g, s, x, y, size, c, o = {}) => { font(g, size, o.w, o.fam, o.track); g.textAlign = o.al || "left"; g.textBaseline = "alphabetic"; g.fillStyle = c; const a = g.globalAlpha; if (o.a !== undefined) g.globalAlpha = a * clamp(o.a); g.fillText(s, x, y); g.globalAlpha = a; };
const wide = (g, s, size, w, fam, track) => { font(g, size, w, fam, track); return g.measureText(s).width; };
const icon = (g, name, x, y, size, c, o = {}) => { const I = ICONS.get(name); if (!I) throw Error("no icon " + name); g.save(); if (o.a !== undefined) g.globalAlpha *= clamp(o.a); g.translate(x - size / 2, y - size / 2); g.scale(size / I.size, size / I.size); g.lineCap = g.lineJoin = "round"; for (const e of I.list) { if (e.fill) { g.fillStyle = c; g.fill(e.p, e.rule); } if (e.stroke) { g.strokeStyle = c; g.lineWidth = o.lw || e.w; g.stroke(e.p); } } g.restore(); };
const clip = (g, x, y, w, h, r, fn) => { g.save(); g.beginPath(); g.roundRect(x, y, Math.max(0, w), Math.max(0, h), clamp(r, 0, Math.min(w, h) / 2)); g.clip(); fn(); g.restore(); };
const turned = (g, x, y, a, sx, sy, fn) => { g.save(); g.translate(x, y); g.rotate(a); g.scale(sx, sy); fn(); g.restore(); };
// digits that stand in columns of one width
const DIG = /[0-9]/; function num(g, s, x, y, size, c, o = {}) { font(g, size, o.w, o.fam, o.track); const d = g.measureText("0").width * 1.02; let w = 0; for (const ch of s) w += DIG.test(ch) ? d : g.measureText(ch).width; let cx = o.al === "right" ? x - w : o.al === "center" ? x - w / 2 : x; g.textAlign = "center"; g.fillStyle = c; for (const ch of s) { const k = DIG.test(ch) ? d : g.measureText(ch).width; g.fillText(ch, cx + k / 2, y); cx += k; } return w; }
// one line of words that rolls to another one behind an edge
function roll(g, a, b, k, x, y, size, c, o = {}) { k = clamp(k); const h = size * 1.25; if (k <= 0) return txt(g, a, x, y, size, c, o); if (k >= 1) return txt(g, b, x, y, size, o.c2 || c, o); g.save(); g.beginPath(); g.rect(o.al === "right" ? x - 900 : o.al === "center" ? x - 460 : x - 20, y - size * .98, 920, h); g.clip(); txt(g, a, x, y - h * k, size, c, { ...o, a: (o.a ?? 1) * (1 - .85 * k) }); txt(g, b, x, y + h * (1 - k), size, o.c2 || c, { ...o, a: (o.a ?? 1) * (.15 + .85 * k) }); g.restore(); }
const ARROW = [[0, 0], [0, 17], [4.1, 13.4], [6.9, 19.7], [9.7, 18.5], [6.9, 12.3], [12.3, 12]];
function arrow(g, x, y, s, k = 0, a = 1) { if (a <= .002) return; g.save(); g.globalAlpha *= a; g.translate(x, y); const z = s * (1 - .13 * k); g.scale(z, z); g.beginPath(); ARROW.forEach(([u, v], i) => i ? g.lineTo(u, v) : g.moveTo(u, v)); g.closePath(); g.lineJoin = "round"; g.shadowColor = "rgba(0,0,0,.45)"; g.shadowBlur = 5 * z * g.getTransform().a / s; g.shadowOffsetY = 2.4 * z; g.strokeStyle = INK; g.lineWidth = 3; g.stroke(); g.shadowColor = "transparent"; g.fillStyle = "#fff"; g.fill(); g.restore(); }
// ---- the graphics card -----------------------------------------------------------------------------------
const QUAD = `#version 300 es
void main(){ vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2); gl_Position = vec4(p * 2. - 1., 0., 1.); }`;
function program(vs, fs) { const p = gl.createProgram(); for (const [t, s] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const x = gl.createShader(t); gl.shaderSource(x, s.trim()); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(x) + s.split("\n").map((l, i) => `${i + 1} ${l}`).join("\n").slice(0, 400)); gl.attachShader(p, x); } gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p)); const u = {}; p.u = n => u[n] ??= gl.getUniformLocation(p, n); return p; }
const pass = fs => program(QUAD, `#version 300 es
precision highp float; precision highp int; out vec4 o;
${fs}`);
function tex(w, h, f = gl.RGBA16F, lin = true) { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texStorage2D(gl.TEXTURE_2D, 1, f, w, h); for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, lin ? gl.LINEAR : gl.NEAREST); for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE); t.w = w; t.h = h; return t; }
function target(w, h, f, lin) { const t = tex(w, h, f, lin); t.fbo = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, t.fbo); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); return t; }
const onto = t => { gl.bindFramebuffer(gl.FRAMEBUFFER, t ? t.fbo : null); gl.viewport(0, 0, t ? t.w : cv.width, t ? t.h : cv.height); };
const give = (p, i, name, t) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(p.u(name), i); gl.activeTexture(gl.TEXTURE0); };
const full = () => gl.drawArrays(gl.TRIANGLES, 0, 3);
class Pen { constructor(w, h, alpha = false) { this.c = document.createElement("canvas"); this.c.width = w; this.c.height = h; this.g = this.c.getContext("2d", { alpha, willReadFrequently: !!window.SOFT }); this.t = tex(w, h, gl.RGBA8); } draw(fn, k = this.c.width / W) { const g = this.g; g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, this.c.width, this.c.height); g.setTransform(k, 0, 0, k, 0, 0); g.globalAlpha = 1; g.textRendering = "geometricPrecision"; g.save(); fn(g); g.restore(); return this; } send() { gl.bindTexture(gl.TEXTURE_2D, this.t); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.c); return this.t; } }
let ACC, PEN, pAdd, pEnd;
function setup(w, h) {
  if (ACC && ACC.w === w) return; cv = document.getElementById("c"); cv.width = w; cv.height = h; gl = cv.getContext("webgl2", { antialias: false, preserveDrawingBuffer: true, alpha: false, powerPreference: "high-performance" }); for (const e of ["EXT_color_buffer_float", "OES_texture_float_linear", "EXT_float_blend"]) gl.getExtension(e); gl.bindVertexArray(gl.createVertexArray());
  ACC = target(w, h, gl.RGBA32F, false); PEN = new Pen(w, h);
  pAdd = pass(`uniform sampler2D uT; void main(){ o = vec4(pow(texelFetch(uT, ivec2(gl_FragCoord.xy), 0).rgb, vec3(2.2)), 1.); }`);
  pEnd = pass(`uniform sampler2D uT; float n(vec2 p){ return fract(52.9829189 * fract(dot(p, vec2(.06711056, .00583715)))); } void main(){ vec3 c = max(texelFetch(uT, ivec2(gl_FragCoord.xy), 0).rgb, 0.); o = vec4(pow(c, vec3(1. / 2.2)) + (n(gl_FragCoord.xy) - .5) / 255., 1.); }`);
  if (FILM.gpu) FILM.gpu(w, h);
}
const FPS = 60, SHUTTER = .5, still = t => Math.round(t * FPS) / FPS;
function frame(T, w, h, K) {
  setup(w, h); const D = FILM.dur; onto(ACC); gl.clearColor(0, 0, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT);
  for (let i = 0; i < K; i++) {
    const t = (((T + (FILM.from || 0) + SHUTTER / FPS * ((i + .5) / K - .5)) % D) + D) % D;
    if (FILM.passes) FILM.passes(t, i, K, T); else { PEN.draw(g => FILM.draw(g, t, T)).send(); }
    onto(ACC); gl.enable(gl.BLEND); gl.blendColor(1 / K, 1 / K, 1 / K, 1 / K); gl.blendFunc(gl.CONSTANT_COLOR, gl.ONE);
    if (FILM.passes) FILM.show(t); else { gl.useProgram(pAdd); give(pAdd, 0, "uT", PEN.t); full(); } gl.disable(gl.BLEND);
  }
  onto(null); gl.useProgram(pEnd); give(pEnd, 0, "uT", ACC); full();
}
async function ready() {
  const load = (fam, file, weight) => { const f = new FontFace(fam, `url("/fonts/${file}.ttf")`, { weight }); document.fonts.add(f); return f.load(); };
  await Promise.all([load("Inter", "Inter-Regular", "400"), load("Inter", "Inter-Medium", "500"), load("Inter", "Inter-SemiBold", "600"), load("Inter", "Inter-Bold", "700"), load("InterDisplay", "InterDisplay-Medium", "500"), load("InterDisplay", "InterDisplay-SemiBold", "600"), load("InterDisplay", "InterDisplay-Bold", "700")]);
  for (const [n, s] of Object.entries(await (await fetch("/icons.json")).json())) parseIcon(n, s);
  // the sign: a head over a lightning, in units of the head's width, its middle at 0,0
  const b = await (await fetch("/brand.json")).json(), [hd, sh] = b.sign.split(/(?<=Z)/i), M = new DOMMatrix().scale(1 / 86.73).translate(-306.005, -11.1);
  BRAND.head = new Path2D(); BRAND.head.addPath(new Path2D(hd), M); BRAND.bolt = new Path2D(); BRAND.bolt.addPath(new Path2D(sh), M); BRAND.sign = new Path2D(); BRAND.sign.addPath(BRAND.head); BRAND.sign.addPath(BRAND.bolt); BRAND.name = new Path2D(b.name); BRAND.full = new Path2D(b.sign);
  if (FILM.load) await FILM.load(); return { dur: FILM.dur };
}
async function send(T, w, h, K) { frame(T, w, h, K); const px = new Uint8Array(w * h * 4); gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px); await fetch("/frame", { method: "POST", body: px }); }
// for films: a JPEG of the best quality travels a dozen times faster than the bare pixels
async function sendJ(T, w, h, K) { frame(T, w, h, K); const b = await new Promise(r => cv.toBlob(r, "image/jpeg", 1)); await fetch("/frame", { method: "POST", body: b }); }
