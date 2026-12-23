// What lies over the page: tooltips, menus, dialogs (sheets on a phone) and the message at the bottom. How each of
// them behaves under a hand is decided here once.

// The open dialog, if there is one: what is outside of it does not answer, so a message or a tooltip goes inside.
const layer = () => [...document.querySelectorAll("dialog[open]:not([data-closing])")].pop() || document.body;
const gone = (node, ms) => setTimeout(() => node.remove(), ms);
// Over everything, dialogs too (`showPopover`); a browser before 2024 without it shows the same a layer lower.
const capped = (d, limit = 20) => d / (1.5 + Math.abs(d) / limit);

// ---- tooltips: the first waits 500 ms, the next ones come at once, until 300 ms without any ----------------
const tips = { node: null, timer: 0, last: 0, at: null };
function tipShow(at, instant) {
  tipHide();
  const key = at.dataset.key;
  const tip = el("div", { class: "tip", popover: "manual", "data-instant": instant, "aria-hidden": "true" }, at.dataset.tip, key && el("kbd", {}, key.replace("Ctrl+", MOD)));
  layer().append(tip); tip.showPopover?.();
  const a = at.getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight, up = a.bottom + 8 + h > innerHeight - 8;
  tip.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, a.left + a.width / 2 - w / 2))}px`;
  tip.style.top = `${up ? a.top - h - 8 : a.bottom + 8}px`;
  tip.style.transformOrigin = up ? "50% 100%" : "50% 0";
  Object.assign(tips, { node: tip, at });
}
function tipHide() {
  clearTimeout(tips.timer);
  if (tips.node) { tips.node.remove(); tips.node = null; tips.last = performance.now(); }
  tips.at = null;
}
document.addEventListener("pointermove", (e) => {
  if (e.pointerType !== "mouse" || e.buttons) return;
  const at = e.target.closest?.("[data-tip]");
  if (at === tips.at) return;
  const warm = tips.node || performance.now() - tips.last < 300;
  tipHide(); tips.at = at;
  if (!at || (popped && popped.anchor === at)) return;
  if (warm) tipShow(at, true); else tips.timer = setTimeout(() => at.isConnected && tipShow(at), 500);
});
document.addEventListener("focusin", (e) => { const at = e.target.closest?.("[data-tip]"); if (at && at.matches(":focus-visible")) tipShow(at, true); else tipHide(); });
for (const k of ["pointerdown", "keydown", "wheel"]) document.addEventListener(k, tipHide, { passive: true, capture: true });
document.documentElement.addEventListener("pointerleave", tipHide);

// ---- menus ----------------------------------------------------------------------------------------
let popped = null;
function unpop(back) {
  if (!popped) return;
  const p = popped; popped = null;
  p.anchor.setAttribute?.("aria-expanded", "false");
  p.dataset.closing = ""; gone(p, 120);
  if (back || p.contains(document.activeElement)) p.anchor.focus?.({ preventScroll: true });
}
const items = (box) => [...box.querySelectorAll('.mi:not(:disabled)')];
// Arrows, Home, End and typing an item's name. The mouse takes the highlight only when it really moves.
function menuKeys(box, close) {
  let typed = "", timer = 0;
  box.addEventListener("keydown", (e) => {
    if (e.target.matches("input")) { if (e.key === "Escape") { e.stopPropagation(); close(true); } return; }
    const l = items(box), at = l.indexOf(document.activeElement);
    const go = (i) => { e.preventDefault(); const x = l[(i + l.length) % l.length]; if (x) { x.focus({ preventScroll: true }); x.scrollIntoView({ block: "nearest" }); } };
    if (e.key === "ArrowDown") go(at + 1);
    else if (e.key === "ArrowUp") go(at < 0 ? l.length - 1 : at - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(l.length - 1);
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(true); }
    else if (e.key === "Tab") close(true);
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey && !(e.key === " " && !typed)) {
      typed += e.key.toLowerCase(); clearTimeout(timer); timer = setTimeout(() => { typed = ""; }, 1000);
      const q = [...typed].every((c) => c === typed[0]) ? typed[0] : typed, from = q.length === 1 ? at + 1 : Math.max(at, 0);
      for (let i = 0; i < l.length; i++) { const k = (from + i) % l.length; if (l[k].textContent.toLowerCase().startsWith(q)) { go(k); break; } }
    }
  });
  box.addEventListener("pointermove", (e) => { const x = e.pointerType === "mouse" && e.target.closest(".mi"); if (x && x !== document.activeElement && !box.querySelector("input:focus")) x.focus({ preventScroll: true }); });
}
// `at` is the button it opens from, or a point {x, y} for the right button of the mouse.
function menu(at, title, build, byKey) {
  tipHide();
  const was = popped && popped.anchor === at; unpop(was); if (was) return;
  if (phone.matches) return sheet(title, build);
  const p = el("div", { class: "pop", role: "menu", tabIndex: -1, "aria-label": title });
  p.append(...[build(unpop)].flat(9).filter(Boolean)); p.anchor = at; popped = p;
  at.setAttribute?.("aria-expanded", "true");
  document.body.append(p);
  const a = at.getBoundingClientRect ? at.getBoundingClientRect() : new DOMRect(at.x, at.y, 0, 0), w = p.offsetWidth, h = p.offsetHeight, gap = a.height ? 6 : 0;
  const fromRight = a.left > innerWidth / 2 || a.left + w > innerWidth - 8, up = a.bottom + gap + h > innerHeight - 8 && a.top - gap - h > 8;
  p.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, fromRight && a.width ? a.right - w : a.left))}px`;
  p.style.top = `${up ? a.top - h - gap : Math.max(8, Math.min(innerHeight - h - 8, a.bottom + gap))}px`;
  p.style.transformOrigin = `${fromRight && a.width ? "100%" : "0"} ${up ? "100%" : "0"}`;
  menuKeys(p, unpop);
  // Opened with the keyboard it starts on its first item and does not move in; with the mouse nothing is marked yet.
  if (byKey) { p.dataset.instant = ""; p.querySelector(".mi:not(:disabled), input")?.focus(); } else p.focus({ preventScroll: true });
  return p;
}
const byKey = (e) => e.detail === 0;
document.addEventListener("pointerdown", (e) => { if (popped && !popped.contains(e.target) && !popped.anchor.contains?.(e.target)) unpop(); });
addEventListener("blur", () => unpop()); addEventListener("resize", () => unpop());
const mi = (label, name, onclick, o = {}) => el("button", { class: `mi ${o.red ? "red" : ""}`, role: o.on === undefined ? "menuitem" : "menuitemradio", "aria-checked": o.on === undefined ? null : String(!!o.on), tabIndex: -1, type: "button", disabled: o.off, onclick }, name && icon(name, 18), el("span", { class: "cut", title: o.data ? label : null }, label), (o.k || o.on) && el("span", { class: "k" }, o.on ? icon("check", 17) : o.k));
const sep = () => el("div", { class: "sep", role: "separator" });
const mh = (word, ...k) => el("div", { class: "mh" }, el("span", {}, word), ...k);

// ---- dialogs; on a phone they come from the bottom and go back with a pull ----------------------------------
function opened(d) {
  tipHide(); unpop();
  let from = null;
  // A press that began inside never closes it, wherever it ends: text is selected past the edge all the time.
  d.addEventListener("pointerdown", (e) => { from = e.target; });
  d.addEventListener("click", (e) => { if (e.target === d && from === d) dismiss(d); });
  d.addEventListener("cancel", (e) => { e.preventDefault(); dismiss(d); });
  d.tabIndex = -1; document.body.append(d); d.showModal();
  // The dialog takes the focus, not its first button. A finger gets no keyboard it did not ask for.
  const first = !touch.matches && d.querySelector("[data-first]"); (first || d).focus();
  if (first && first.select && first.value) first.select();
  pull(d);
  return d;
}
function dismiss(d, ms = phone.matches ? 220 : 160) {
  if (d.dataset.closing !== undefined) return;
  d.dataset.closing = "";
  // A message said by this dialog outlives it.
  if (said && d.contains(said.node)) { layer().append(said.node); said.node.showPopover?.(); }
  setTimeout(() => { d.close(); d.remove(); }, calm.matches ? 120 : ms);
}
// Pulled by its head: it follows the finger, gives a little upwards, and goes when it was far enough or fast enough.
function pull(d) {
  const head = d.querySelector("[data-pull]"); if (!head) return;
  let id = null, y0 = 0, t0 = 0, y = 0, far = 0, moved = 0, on = false;
  const put = (v) => { d.style.transform = `translateY(${v}px)`; };
  head.addEventListener("pointerdown", (e) => { if (!phone.matches || id !== null || e.button || e.target.closest("button, input")) return; id = e.pointerId; y0 = e.clientY; t0 = e.timeStamp; y = far = 0; on = false; head.setPointerCapture(id); });
  head.addEventListener("pointermove", (e) => {
    if (e.pointerId !== id) return;
    const dy = e.clientY - y0;
    if (!on) { if (Math.abs(dy) < 10) return; on = true; y0 = e.clientY; d.style.transition = "none"; return; }
    y = dy; far = Math.max(far, y); moved = e.timeStamp; put(y > 0 ? y : capped(y));
  });
  const end = (e, kept) => {
    if (e.pointerId !== id) return; id = null; if (!on) return; on = false;
    d.style.transition = "";
    const fast = e.timeStamp - moved < 90 && y / (e.timeStamp - t0) > .4;
    if (!kept && y > 0 && far - y < 10 && (fast || y > d.offsetHeight * .25)) { d.style.transform = ""; dismiss(d); } else d.style.transform = "";
  };
  head.addEventListener("pointerup", (e) => end(e)); head.addEventListener("pointercancel", (e) => end(e, true));
}
const grab = () => el("div", { class: "grab phone", "aria-hidden": "true" });

// A dialog is a form: Enter does what its main button does, Ctrl+Enter does it from a box of several lines. `go` asks the
// server: the dialog waits for it, stays when it says no and tells why; `false` keeps it open without a word.
function dialog(title, text, body, foot, o = {}) {
  const d = el("dialog", { class: o.cls || "", "aria-label": title });
  const close = () => dismiss(d);
  const err = el("p", { class: "fault", role: "alert" });
  let busy = false;
  const f = el("form", {
    novalidate: true,
    onsubmit: async (e) => {
      e.preventDefault();
      if (busy) return;
      busy = true;
      put(err, "");
      const main = f.querySelector(".dfoot [type=submit]");
      if (main) main.disabled = true;
      try { if (!o.go || (await o.go()) !== false) close(); } catch (x) { if (x.message !== "signed out") put(err, x.message); }
      busy = false;
      if (main) main.disabled = false;
    },
    onkeydown: (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.target.matches("textarea")) { e.preventDefault(); f.requestSubmit(); } },
  },
  el("div", { "data-pull": "" }, grab(), el("div", { class: "dhead" }, el("div", { class: "grow" }, el("h2", {}, title), text && el("p", { class: "cut2", title: text }, text)), ico("x", t("close"), close, "", 18, "Esc"))),
  el("div", { class: "dbody scroll" }, body, err), foot && el("div", { class: "dfoot" }, foot(close)));
  d.append(f);
  if (o.wide) d.style.setProperty("--w", o.wide);
  return opened(d);
}
function sheet(title, build) {
  const d = el("dialog", { class: "menu", "aria-label": title });
  const close = () => dismiss(d);
  d.append(el("div", { "data-pull": "" }, grab(), el("div", { class: "dhead" }, el("h2", { class: "grow cut2", title }, title))), el("div", { class: "dbody scroll", role: "menu" }, build(close)));
  menuKeys(d, close);
  return opened(d);
}
const cancel = (close) => btn(t("cancel"), null, close);

// ---- the message at the bottom: it waits while it is read, and does not run out in a hidden tab ---------------
let said = null;
function toast(text, undo) {
  if (said) said.drop(true);
  const why = new Set(); let rest = undo ? 6000 : 4000, from = 0, timer = 0;
  const box = el("div", { class: "toast", popover: "manual", role: "status" }, el("span", { class: "cut2" }, text), undo && el("button", { type: "button", class: "press", onclick: () => { undo(); drop(); } }, t("undo")));
  const drop = (now) => { clearTimeout(timer); if (said && said.node === box) said = null; document.removeEventListener("visibilitychange", seen); if (now) box.remove(); else { box.dataset.closing = ""; gone(box, 180); } };
  const run = () => { clearTimeout(timer); if (!why.size) { from = performance.now(); timer = setTimeout(drop, rest); } };
  const hold = (k, on) => { if (on === why.has(k)) return; if (on) { if (!why.size) rest -= performance.now() - from; why.add(k); clearTimeout(timer); } else { why.delete(k); run(); } };
  const seen = () => hold("hidden", document.hidden);
  box.addEventListener("pointerenter", (e) => e.pointerType === "mouse" && hold("hover", true)); box.addEventListener("pointerleave", () => hold("hover", false));
  box.addEventListener("focusin", () => hold("focus", true)); box.addEventListener("focusout", () => hold("focus", false));
  // A swipe down puts it away: 45 px, or a quick flick.
  let y0 = null, t0 = 0, y = 0;
  box.addEventListener("pointerdown", (e) => { if (e.pointerType === "mouse") return; y0 = e.clientY; t0 = e.timeStamp; y = 0; hold("press", true); });
  box.addEventListener("pointermove", (e) => { if (y0 === null) return; y = e.clientY - y0; box.style.transition = "none"; box.style.translate = `0 ${y > 0 ? y : capped(y)}px`; });
  for (const k of ["pointerup", "pointercancel"]) box.addEventListener(k, (e) => { if (y0 === null) return; const go = k === "pointerup" && y > 8 && (y > 45 || y / (e.timeStamp - t0) > .11); y0 = null; box.style.transition = ""; if (go) drop(); else { box.style.translate = ""; hold("press", false); } });
  document.addEventListener("visibilitychange", seen);
  layer().append(box); box.showPopover?.(); said = { node: box, drop }; run(); seen();
}

// The keyboard of an iPhone covers the page instead of making it smaller: sheets stand on top of it.
if (globalThis.visualViewport) for (const k of ["resize", "scroll"]) visualViewport.addEventListener(k, () => { const kb = Math.max(0, innerHeight - visualViewport.height - visualViewport.offsetTop); document.documentElement.style.setProperty("--kb", kb > 80 ? `${kb}px` : "0px"); });
