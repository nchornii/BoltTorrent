// story
// A long list is ready at once. The list closes like an accordion until each of its 3,170 torrents is one line, its own bar, and the whole picture is needed for them: the window's dark takes the lemon.
// In 2.7 the lines light three a second, and the clock has to go to 16:03; in 2.8 three drives light theirs at once, three waves that meet at 0:32. The clock is right in both: how many are lit follows from it.
// Beats (seconds of the film; cause -> answer -> settle):
//  0.00 the program has started, its torrents wait for their check
//  0.50 2.7, and this is real time: every 0.3 s one of them is checked and seeds                                                      a second of the film is a second
//  1.50 the rows close, first down, then across (the move of this film); 3,166 more come in from below and from the right             2.40 still: 7 lines of 3,170 are lit, one more every 0.3 s
//  3.25 the clock starts to run, 3.75 "1:00", then a minute every 0.15 s; the lines follow it, column by column      6.05 "16:03"     still
//  6.75 2.8 comes beside 2.7 and starts anew: the lines go out from the top; three drives come up on the wall (7.0)
//  7.50 all three begin at once; what is lit swells for a moment, so each wave has a crest                              9.25 "0:32", the waves have met, the wall is felt     10.2 still
// 10.25 the wall opens the way it closed, the lemon comes back round the window, and the first lines are rows that seed              11.3 still
// 12.40 the program is started once more: the beginning
{
  const D = 13, H = 960, S = 2.9, ALL = 3170, NC = 46, NR = 69, OLD = 963, NEW = 32;   // seconds until all of them seed, in 2.7 and in 2.8: docs/internal/round39-2.8/speed.md
  const GO1 = .5, SHUT = 1.5, RUN = 3.25, MIN = 3.75, STEP = .15, END1 = MIN + 15 * STEP + .05, NEXT = 6.75, GO2 = 7.5, END2 = 9.25, OPEN = 10.25, AGAIN = 12.4;
  // the wall: 46 columns of 69 lines, the last one four short. A line is 24 by 6.4
  const X0 = 33, PX_ = 30, V0 = 178, PY_ = 11, LL = 24, LH = 6.4, BACK_ = "#1e1f22", OFF = "#3b3c43", ON1 = "#ececee";
  // the window with its rows
  const CX_ = LX, CWW = LW, CY_ = 103, HD = 150, CHH = HD + 4 * RH * S, WPX = CWW / S, BX = WPX - 12 - 92 - 13 - 100;
  // 0 the window, 1 the wall: down first, across a little later; back in the same way
  const ease = (t, a, d) => smooth(Math.pow(clamp((t - a) / d), .8)), gather = (t, T) => -.02 * io(t, T - .09, T - .01) * (1 - io(t, T, T + .12)), settle = (t, T) => t < T ? 0 : Math.exp(-8 * (t - T)) * Math.sin(15 * (t - T)), ky = t => ease(t, SHUT, .72) + gather(t, SHUT) - ease(t, OPEN + .2, .74) - .026 * settle(t, OPEN + .8), kx = t => ease(t, SHUT + .22, .72) + .008 * settle(t, SHUT + .84) - ease(t, OPEN, .72), kd = t => ease(t, SHUT + .06, .8) - ease(t, OPEN + .02, .86);
  const ex = (a, b, k) => Math.exp(lerp(Math.log(a), Math.log(b), k)), sX = t => ex(100 * S / LL, 1, kx(t)), sY = t => ex(RH * S / PY_, 1, ky(t)), aX = t => lerp(CX_ + BX * S, X0, kx(t)), aY = t => lerp(CY_ + HD + RH * S / 2, V0, kd(t)), thick = t => ex(6 * S, LH, ky(t));
  // the real second of each moment
  const real = t => t < RUN ? Math.max(0, t - GO1) : t < MIN ? 2.75 + 57.25 * Math.pow((t - RUN) / (MIN - RUN), 2.6) : Math.min(OLD, 60 + (t - MIN) / STEP * 60), lit1 = t => Math.min(ALL, real(t) * ALL / OLD), fast = t => { const q = seg(t, GO2, END2); return NEW * (.45 * q * q + .55 * q); };
  // when each line lights in 2.8: every drive has the lines around it, and opens them from the nearest on, a little unevenly
  const DR = [{ n: "D:", c: 8, r: 20 }, { n: "E:", c: 23, r: 47 }, { n: "F:", c: 37.5, r: 22 }], cells = []; for (let i = 0; i < ALL; i++) { const c = Math.floor(i / NR), r = i % NR, d = DR.map(q => Math.hypot((c - q.c) * PX_, (r - q.r) * PY_ * 1.15)), k = d.indexOf(Math.min(...d)); cells.push({ i, c, r, k, d: d[k] * (1 + .22 * (hash(i * 1.7) - .5)) + 22 * hash(i + 5) }); }
  DR.forEach((q, k) => { const l = cells.filter(e => e.k === k).sort((a, b) => a.d - b.d); q.all = l.length; l.forEach((e, j) => { e.at = (j + 1) / l.length * [.93, 1, .96][k] * NEW; }); });
  const ticks = Array.from({ length: Math.round((END2 - GO2) * FPS) + 2 }, (_, i) => fast(GO2 + i / FPS)), when = s => { let i = 0; while (i < ticks.length - 1 && ticks[i] < s) i++; return i; }, SOLO = 8, groups = [];
  for (const e of cells) { e.f = when(e.at); (groups[e.f] ??= []).push(e); }
  const WALL = [2.45, OPEN - .02];
  const words = Object.entries(groups).map(([f, l]) => { const p = new Path2D(); for (const e of l) { p.moveTo(e.c * PX_, e.r * PY_); p.lineTo(e.c * PX_ + LL, e.r * PY_); } return [+f, p]; });
  // the wall in one breath: a dashed line for each of its rows, so a still wall costs a browser next to nothing. a, b: which columns
  const sheet_ = (a, b, from = 0) => { const p = new Path2D(); for (let r = from; r < NR; r++) { p.moveTo(a * PX_, r * PY_); p.lineTo((b === NC && r >= NR - 4 ? b - 1 : b) * PX_, r * PY_); } return p; }, COL0 = sheet_(0, 1, SOLO), REST = sheet_(1, NC), WHOLE_ = sheet_(0, NC), DASH = [LL, PX_ - LL], CALM = END2 + .48;
  // The recorder knows an element by the line of the source it was drawn on. Rows that run past each other would be taken for one another, so each draws through a source of its own
  const via = Array.from({ length: words.length }, (_, i) => new Function("f", `f()\n//# sourceURL=row${i}.js`));
  // figures: [moment, word]
  const mmss = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`, C1 = [["0:00"], [GO1 + 1, "0:01"], [GO1 + 2, "0:02"], [3.46, mmss(real(3.5))], ...Array.from({ length: 16 }, (_, i) => [MIN + i * STEP - .07, `${i + 1}:00`]), [END1, "16:03"], [AGAIN + .1, "0:00"]], T2 = Array.from({ length: 8 }, (_, i) => { let t = GO2; while (fast(t) < 4 * (i + 1) - .01) t += 1 / 240; return t; }), C2 = [["0:00"], ...T2.map((t, i) => [t - .08, `0:${String(4 * i + 4).padStart(2, "0")}`])];
  const N2 = s => cells.reduce((a, e) => a + (e.at <= s + .01), 0), ACT = [["0"], ...Array.from({ length: 9 }, (_, i) => [GO1 + (i + 1) * OLD / ALL, String(i + 1)]), [3.46, String(Math.floor(lit1(3.5)))], ...Array.from({ length: 16 }, (_, i) => [MIN + i * STEP - .07, String(Math.floor(lit1(MIN + i * STEP)))]), [END1, "3170"], [NEXT + .12, "0"], ...T2.map((t, i) => [t - .08, String(i === 7 ? ALL : N2(4 * i + 4))]), [AGAIN + .1, "0"]];
  const ROWS = [["Blender Open Movies 4K", "sent 230 GB · 5 peers", "2.1", "2.3"], ["Arch Linux 2026.12.01", "sent 14.2 GB · 9 peers", "1.4", "1.2"], ["Sintel 4K", "sent 3.1 GB · 3 peers", "0.6", "0.9"], ["Tears of Steel", "sent 41.7 GB · 7 peers", "1.7", "1.8"], ["OpenStreetMap", "", "1.1"], ["Nature sounds", "", "0.4"], ["Debian 12.8", "", "3.0"], ["Kdenlive", "", "0.8"], ["Freesound", "", "0.3"], ["Godot 4.5", "", "0.2"], ["Big Buck Bunny", "", "1.3"], ["LibreOffice 26.2", "", "0.5"]], one = i => GO1 + (i + 1) * OLD / ALL, two = i => GO2 + cells[i].f / FPS, wiped = (t, y) => t > NEXT + .16 + (y - V0) / 760 * .34;
  film({ title: "A list of 3,170 torrents after a start of the program. Its rows close until each is a thin line of a wall. In 2.7 the lines light three a second, column by column, and all of them seed at 16:03. In 2.8 three drives light theirs at the same time, three waves that meet at 0:32. Then the wall opens, and the first lines are rows of the list again.", w: FW, h: H, dur: D, calm: 9.9, rest: true, tol: .3, draw(g, t) { ground(g, H, () => {
    const d = kd(t), x = lerp(CX_, 0, d), y = lerp(CY_, 0, d), w = lerp(CWW, FW, d), h = lerp(CHH, H, d), r = lerp(15 * S, 28, d), cy = V0 + 34 * PY_;
    if (d < .995) shade(g, x, y, w, h, r, "40,43,0", .42 * (1 - d), 12, 5, S); rr(g, x - 2 * d, y - 2 * d, w + 4 * d, h + 4 * d, r, BACK_);   // a little over the edge once it is the whole picture, or a hair of lemon stays round it
    clip(g, x, y, w, h, r, () => { rows(g, t, x, w); wall(g, t); head(g, t, x, y, w); drives(g, t); });
  }); } });
  // ---- the lines
  function wall(g, t) {
    const sx = sX(t), sy = sY(t), ax = aX(t), ay = aY(t), lh = thick(t), top = lerp(CY_ + HD, 150, kd(t)), beat = q => t < q ? 0 : Math.exp(-8 * (t - q)) * Math.max(-.12, Math.sin(17 * (t - q))), felt = 3.2 * beat(END2 - .02) + 1.8 * beat(END1);
    g.save(); g.beginPath(); g.rect(0, top, FW, H - top); g.clip();
    // the first column stands where the rows have their bars; the others keep out of the window while it is open
    const all_ = t > WALL[0] && t < WALL[1], away = 300 * Math.pow(clamp((sx - 1) / (100 * S / LL - 1)), 1.5), lay_ = (x, fn) => { g.save(); g.translate(ax + x, ay); g.scale(sx, sy); g.lineCap = "butt"; fn(); g.restore(); }, flat = (c, w, fn) => { g.strokeStyle = c; g.lineWidth = w / sy; g.setLineDash(DASH); fn(); g.setLineDash([]); };
    if (t < CALM) { if (all_) lay_(0, () => flat(OFF, lh, () => g.stroke(WHOLE_))); else { lay_(0, () => flat(OFF, lh, () => g.stroke(COL0))); lay_(away, () => flat(OFF, lh, () => g.stroke(REST))); } }
    else if (t < AGAIN) { if (all_) lay_(0, () => flat(LEMON, lh, () => g.stroke(WHOLE_))); else { lay_(0, () => flat(LEMON, lh, () => g.stroke(COL0))); lay_(away, () => flat(LEMON, lh, () => g.stroke(REST))); } }
    // 2.8: what a drive has checked in one frame lights at once, white and thick at first; the groups are there only while the wave runs
    if (t > GO2 - .1 && t < CALM) lay_(0, () => { words.forEach(([f, p], i) => via[i](() => { const q = t - GO2 - f / FPS; if (q < -.06) return; g.strokeStyle = mix(OFF, mix("#ffffff", LEMON, io(q, .05, .3)), io(q, -.02, .04)); g.lineWidth = lh + 4.2 * io(q, -.06, .05) * (1 - io(q, .06, .42)) + felt; g.stroke(p); })); });
    // 2.7: white over the dark ones. The full columns stand behind one edge that goes to the right, the column that fills behind one that goes down; they go out from the top when 2.8 begins
    if (all_ && t < NEXT + .6) { const n = Math.floor(lit1(t)), full = Math.floor(n / NR), y0 = V0 - 8 + 776 * Math.pow(seg(t, NEXT + .16, NEXT + .5), 1.3), end = V0 + NR * PY_, white = () => flat(ON1, lh + felt, () => g.stroke(WHOLE_)); if (y0 < end) { if (full) clip(g, X0 - 1, y0, full * PX_ - 3, end - y0, 0, () => lay_(0, white)); const y1 = V0 + (n - full * NR - .5) * PY_; if (full < NC && y1 > y0) clip(g, X0 + full * PX_ - 1, y0, LL + 2, y1 - y0, 0, () => lay_(0, white)); } }
    // the first eight are bars of their own while the window is open: they are what the rows have
    if (!all_) for (let n = 0; n < SOLO; n++) via[n](() => { const i = n, Y = ay + i * PY_ * sy, W_ = LL * sx, again = t > AGAIN + .06 + i * .05, old = t < NEXT + 1 ? wiped(t, Y) ? 0 : seg(t, one(i) - .24, one(i)) : 0, q = t - two(i), nw = q > -.03 && !again ? io(q, -.03, .03) : 0, up = q > -.06 && q < .5 ? io(q, -.06, .05) * (1 - io(q, .06, .42)) : 0, drain = again ? io(t, AGAIN + .06 + i * .05, AGAIN + .36 + i * .05) : 0, bh = lh + 4.2 * up + felt, R = lerp(bh / 2, .5, clamp(ky(t))); rr(g, ax, Y - bh / 2, W_, bh, R, mix("#333439", OFF, clamp(ky(t)))); const f = again ? 1 - drain : Math.max(old, nw); if (f > .002) clip(g, ax, Y - bh / 2, W_, bh, R, () => { g.fillStyle = nw || again ? mix("#ffffff", LEMON, again ? 1 : io(q, .05, .3)) : ON1; g.fillRect(ax + (again ? W_ * drain : 0), Y - bh / 2 - 1, W_ * (again ? 1 : f), bh + 2); }); });
    g.restore();
  }
  // ---- what stands in a row besides its bar; the row closes over it
  function rows(g, t, x, w) {
    const pitch = PY_ * sY(t), ay = aY(t); if (pitch < 40) return; const flat_ = Math.min(1.03, smooth(seg(pitch, 38, RH * S * 1.02)) + Math.max(0, pitch / (RH * S) - 1)); ROWS.forEach((R_, i) => via[i](() => { const yc = ay + i * pitch, y0 = yc - pitch / 2; const [n, sub, v, v2] = ROWS[i], seeds = t < SHUT + 1 ? [[0, "text-search", C.t2], [one(i), UPL, C.fill]] : [[0, UPL, LEMON], [AGAIN + .06 + i * .05, "text-search", C.t2]], a = AGAIN + .06 + i * .05, first = t < SHUT + 1;
      g.fillStyle = mix(BACK_, C.card, seg(pitch, 42, 110)); g.fillRect(x, y0, w, pitch); { g.save(); g.translate(x, yc); g.scale(S, S * Math.max(.01, flat_)); g.translate(0, -RH / 2); const words_ = () => { sign(g, seeds, t); say(g, n, TX, 22, 13.5, C.text, { w: 600 }); fig(g, first ? [["waiting for check"], [one(i), sub || "sent 3.4 GB"]] : [[sub || "sent 3.4 GB"], [a, "waiting for check"]], t, TX, 40.6, 12, C.t2, { w: 400 }); fig(g, first ? [["—"], [one(i), `↑ ${v} MB/s`]] : [[`↑ ${v} MB/s`], ...(v2 ? [[11.6 + .13 * i, `↑ ${v2} MB/s`]] : []), [a, "—"]], t, WPX - 12, 30.4, 12.6, s => s[0] === "↑" ? C.text : C.t2, { al: "right" }); }; g.carry ? g.carry(words_) : words_(); g.restore(); if (pitch > 60) { g.fillStyle = C.line; g.fillRect(x, y0 + pitch - 1.5, w, 1.5); } } }));
  }
  // ---- over the list: which version, its clock, and the filter of the list with how many are active
  function plate(g, x, y, s, lemon_) { rr(g, x, y - 31, 112, 62, 18, lemon_ ? LEMON : C.ghost); txt(g, s, x + 56, y + 14, 40, lemon_ ? C.ink : C.text, { al: "center", fam: "Inter", w: 700, track: -.01 }); }
  function head(g, t, x, y, w) {
    const h = lerp(HD, 150, kd(t)), m = lerp(40, 33, kd(t)), yc = y + h / 2 + 1, x1 = x + m, dimmed = io(t, NEXT, NEXT + .2) * (1 - io(t, AGAIN + .1, AGAIN + .3)); g.fillStyle = BACK_; g.fillRect(x, y, w, h);
    const big = { w: 600, track: -.02, fam: "InterDisplay", d: .13, lag: .006 };
    g.save(); g.globalAlpha *= 1 - .5 * dimmed; plate(g, x1, yc, "2.7", false); g.restore(); odo(g, C1, t, x1 + 134, yc + 27, 76, mix(C.text, C.t3, dimmed), t < MIN || t > END1 - .01 ? { ...big, d: .3, lag: .03 } : big);
    // 2.8 comes up from behind the wall's upper edge and leaves the same way
    const k = spring(t - NEXT, 2, .72) - into(t, AGAIN, AGAIN + .22); if (k > .001) clip(g, x1 + 370, y, 360, h, 0, () => { g.save(); g.translate(0, (1 - k) * 128); plate(g, x1 + 384, yc, "2.8", true); odo(g, C2, t, x1 + 384 + 134, yc + 27, 76, C.text, { ...big, d: .16 }); g.restore(); });
    // the filter
    const xr = x + w - m; g.save(); g.translate(xr, yc); g.scale(S, S); const a = 94; rr(g, -a - 78, -13, 76, 26, 13, C.pill); say(g, "All", -a - 67, 4.5, 12.6, C.pillInk, { w: 600 }); nums(g, "3170", -a - 13, 4.5, 12.2, C.pillN, { al: "right" }); say(g, "Active", -a + 10, 4.5, 12.6, C.text); const fastN = t > MIN - .3 && t < END1 || t > GO2 && t < END2; odo(g, ACT, t, -34, 4.5, 12.6, C.text, { al: "left", fam: "Inter", w: 600, track: -.004, d: fastN ? .13 : .26, lag: fastN ? .006 : .02 }); g.restore();
    if (kd(t) < .5) { g.fillStyle = C.line; g.fillRect(x, y + h - 1.5, w, 1.5); }
  }
  // ---- the drives: each stands where its wave begins
  function drives(g, t) { DR.forEach((q, i) => { const a = NEXT + [.28, .42, .33][i], k = spring(t - a, 2.4, .66) * (1 - into(t, OPEN - .2 + i * .04, OPEN + i * .04)); if (k < .01) return; const p = io(t, GO2 - .09, GO2) * (1 - io(t, GO2 + .02, GO2 + .26)), x = X0 + q.c * PX_ + LL / 2, y = V0 + q.r * PY_; turned(g, x, y, 0, k * (1 - .1 * p), k * (1 - .1 * p), () => { rr(g, -84, -44, 168, 88, 24, BACK_); rr(g, -74, -34, 148, 68, 17, C.ghost); icon(g, "hard-drive", -26, 0, 44, C.text, { lw: 2 }); txt(g, q.n, 5, 14, 40, C.text, { w: 600, fam: "Inter" }); }); }); }
}
