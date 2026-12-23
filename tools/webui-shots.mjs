// Pictures of the Web UI's page in both looks, on a wide and a narrow window and on a phone, in every language it has, and
// a check that its words fit.
//
//   node tools/webui-shots.mjs [--out <folder>] [--browser <exe>] [--only <text>] [--lang ru,hu]
//
// The page runs in a headless Chrome or Edge over a made-up server (tools/webui/server.mjs): no BoltTorrent is started, no
// torrent and no setting is touched. The languages are those of languages/, the dialogs and menus are read from app.js, so
// a new one is looked at by itself. The script ends with 1 when a text is cut off, leaves its box or lies over another, and
// when the page throws an error.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { ASSETS, LANGUAGES, serve } from "./webui/server.mjs";

const option = (name, usual) => { const at = process.argv.indexOf(`--${name}`); return at > 0 ? process.argv[at + 1] : usual; };
const OUT = path.resolve(option("out", path.join(os.tmpdir(), "bolttorrent-webui"))), ONLY = option("only", ""), LANGS = option("lang") ? option("lang").split(",") : LANGUAGES;

const app = fs.readFileSync(path.join(ASSETS, "app.js"), "utf8");
const OPENS = [...app.matchAll(/function (\w+(?:Dialog|Menu))\(/g)].map((m) => m[1]);
const TABS = [...app.match(/const TABS = (\[.*\]);/)[1].matchAll(/\["(\w+)"/g)].map((m) => m[1]);
// As small as the program's own window, a usual one, and a phone.
const SIZES = { wide: [1366, 820], small: [960, 640], phone: [360, 740] };
// A view: what the server is like (server.mjs), and what is done to the page then.
const VIEWS = {
  list: { view: "list" }, ...Object.fromEntries(TABS.map((k) => [k, { view: "list", tab: k }])), several: { view: "list", several: true },
  ...Object.fromEntries(OPENS.map((f) => [f, { view: "list", open: f }])),
  startup: { view: "startup" }, onetime: { view: "onetime" }, empty: { view: "empty" }, door: { view: "door" }, refused: { view: "refused" }, lost: { view: "list", lost: true }, nothing: { view: "list", query: "zzz" },
};
const jobs = [];
for (const lang of LANGS) for (const [size, [w, h]] of Object.entries(SIZES)) for (const look of ["classic", "tablo"]) for (const [name, v] of Object.entries(VIEWS)) {
  const job = { ...v, name, lang, look, size, w, h, file: `${lang}-${look}-${size}-${name}` };
  // The way in is the same in both looks.
  if ((v.view === "door" || v.view === "refused") && look === "tablo") continue;
  if (!ONLY || job.file.includes(ONLY)) jobs.push(job);
}

// ---- in the page ----------------------------------------------------------------------------------

// Brings the view about and tells what does not fit in it. Runs in the browser, beside app.js.
async function look(job) {
  /* global S, V, L, D, render, chosen, tick, popped */
  const until = async (done, what) => { for (let i = 0; i < 150; i++) { if (done()) return; await new Promise((f) => setTimeout(f, 20)); } throw new Error(`never: ${what}`); };
  const asked = job.view === "door" || job.view === "refused";
  await until(() => document.querySelector(asked ? ".door" : job.view === "empty" ? ".none" : ".row, .trow"), "the page");
  await document.fonts.ready;
  const one = () => S.all.find((x) => x.name.startsWith("Kdenlive")).hash;
  if (job.tab || job.open) { S.tab = job.tab || "general"; S.sel = new Set([one()]); S.open = Boolean(job.tab) || job.size !== "phone"; render(true); if (S.open) await until(() => D.data[S.tab], "the details"); }
  if (job.several || ["removeDialog", "categoryDialog", "tagsDialog"].includes(job.open)) { S.sel = new Set(S.all.map((x) => x.hash)); S.open = job.size !== "phone"; S.many = !S.open; render(true); }
  if (job.lost) { S.trouble = window.eval("t")("lost"); clearTimeout(S.timer); render(true); }
  if (job.query) { S.query = V.query.value = job.query; render(true); }
  if (job.open) {
    const at = job.open === "speedMenu" ? V.gauge : V.shell.querySelector(".bar1").lastElementChild, call = window.eval(job.open);
    const args = { renameFileDialog: [one(), "Kdenlive, editing lessons/01 part 1.mkv"], moreMenu: [at, chosen()], speedMenu: [at], labelMenu: [at], sortMenu: [at] }[job.open] || [];
    call(...args);
    await until(() => document.querySelector("dialog[open], .pop"), job.open);
    for (const d of document.querySelectorAll("details")) d.open = true;
  }
  await new Promise((f) => setTimeout(f, 150));

  const out = [], top = document.querySelector("dialog[open]") || document.querySelector(".pop") || document.body, scrolls = (v) => v === "auto" || v === "scroll", lines = [];
  const walk = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const text = n.data.trim(), own = n.parentElement;
    if (!text || own.closest("script, noscript, option, textarea") || !own.checkVisibility({ visibilityProperty: true })) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) {
      if (r.width < 1) continue;
      let shown = true, aside = false;
      for (let a = own; a && a !== document.documentElement; a = a.parentElement) {
        const s = getComputedStyle(a), b = a.getBoundingClientRect(), side = r.right > b.right + 1.5 || r.left < b.left - 1.5, below = r.bottom > b.bottom + 3 || r.top < b.top - 3;
        // What scrolls shows the rest when it is asked to.
        if ((scrolls(s.overflowY) && below) || (scrolls(s.overflowX) && side)) { shown = false; break; }
        if (s.display === "inline" || s.display === "contents" || !(side || below)) continue;
        if (s.overflowX === "hidden" || s.overflowX === "clip" || a.matches("button, .btn, .chip, .card, .inp, dialog, .pop, td, th")) {
          // A name too long for its place ends in "…" and has the whole of it in its hint.
          const hint = own.closest("[title]");
          if (side && s.textOverflow === "ellipsis" && hint && hint.title) aside = true;
          else if (side || !a.matches(".rows, .list, .left, .shell, .work, .body, .side, .panel, body")) out.push(`«${text}» goes out of its box (${a.tagName.toLowerCase()} ${a.className})`);
          else shown = false;
          break;
        }
      }
      if (!shown || aside) continue;
      if (r.right > innerWidth + 1 || r.left < -1) { out.push(`«${text}» goes past the side of the window`); continue; }
      // What lies under a bar or a panel is not seen.
      const x = r.left + r.width / 2, y = r.top + r.height / 2;
      if (y < 0 || y > innerHeight) continue;
      const hit = document.elementFromPoint(x, y);
      if (hit && !hit.contains(own) && !own.contains(hit)) continue;
      lines.push([text, r, n]);
    }
  }
  for (const [i, [a, x, p]] of lines.entries()) for (const [b, y, q] of lines.slice(i + 1)) {
    if (p !== q && Math.min(x.right, y.right) - Math.max(x.left, y.left) > 1 && Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top) > 4) out.push(`«${a}» and «${b}» lie over each other`);
  }
  const pen = document.createElement("canvas").getContext("2d");
  for (const e of top.querySelectorAll("input[placeholder], select")) {
    if (!e.checkVisibility()) continue;
    pen.font = getComputedStyle(e).font;
    for (const w of e.tagName === "SELECT" ? [...e.options].map((o) => o.text) : [e.placeholder]) if (pen.measureText(w).width > e.clientWidth + 1) out.push(`«${w}» is wider than its ${e.tagName.toLowerCase()}`);
  }
  if (document.documentElement.scrollWidth > innerWidth) out.push("the page is wider than the window");
  // The bars never lose their ends.
  for (const e of document.querySelectorAll(".bar1, .tools, .bar2, .status, .hero, .phead, .nums, .dfoot, .dock")) if (e.checkVisibility() && !e.closest("[inert]") && e.scrollWidth > e.clientWidth + 4 && !scrolls(getComputedStyle(e).overflowX)) out.push(`the bar ${e.className} is cut off: ${e.scrollWidth} of ${e.clientWidth}`);
  return [...new Set(out)];
}

// ---- the browser ----------------------------------------------------------------------------------

function browser() {
  const given = option("browser");
  const files = given ? [given] : [
    ...[process.env.ProgramFiles, process.env["ProgramFiles(x86)"]].filter(Boolean)
      .flatMap((p) => [`${p}\\Google\\Chrome\\Application\\chrome.exe`, `${p}\\Microsoft\\Edge\\Application\\msedge.exe`]),
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/usr/bin/google-chrome", "/usr/bin/chromium",
  ];
  const found = files.find((f) => fs.existsSync(f));
  if (!found) throw new Error("no Chrome and no Edge here: name one with --browser");
  return found;
}

// One page of the browser, told what to do over its own WebSocket.
async function tab(port) {
  const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  const ws = new WebSocket(webSocketDebuggerUrl), waiting = new Map(), errors = [];
  let id = 0;
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { const [ok, no] = waiting.get(m.id); waiting.delete(m.id); if (m.error) no(new Error(m.error.message)); else ok(m.result); }
    if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
  };
  const send = (method, params = {}) => new Promise((ok, no) => { waiting.set(++id, [ok, no]); ws.send(JSON.stringify({ id, method, params })); });
  await send("Page.enable"); await send("Runtime.enable");
  return { send, errors };
}

fs.mkdirSync(OUT, { recursive: true });
const server = serve(), profile = fs.mkdtempSync(path.join(os.tmpdir(), "bolttorrent-webui-")), begun = Date.now(), total = jobs.length;
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const chrome = spawn(browser(), ["--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars", "--no-proxy-server", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: "ignore", windowsHide: true });
const told = path.join(profile, "DevToolsActivePort"), faults = [];
for (let i = 0; i < 200 && !(fs.existsSync(told) && fs.readFileSync(told, "utf8").includes("\n")); i++) await new Promise((r) => setTimeout(r, 100));
const port = fs.readFileSync(told, "utf8").split("\n")[0];
try {
  await Promise.all(Array.from({ length: Math.min(8, os.availableParallelism(), total) }, async (_, n) => {
    const { send, errors } = await tab(port);
    for (let j = jobs.shift(); j; j = jobs.shift()) {
      const mobile = j.size === "phone";
      errors.length = 0;
      await send("Emulation.setDeviceMetricsOverride", { width: j.w, height: j.h, deviceScaleFactor: mobile ? 1.5 : 1, mobile });
      await send("Emulation.setTouchEmulationEnabled", { enabled: mobile });
      await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: ["ru", "hu"].includes(j.lang) ? "light" : "dark" }, { name: "prefers-reduced-motion", value: "reduce" }] });
      await send("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)", acceptLanguage: j.lang });
      // Each picture has an address, and so a server, of its own; the look is kept for all of them, so it is asked for in time.
      const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", { source: `localStorage.setItem("bt-look", "${j.look}")` });
      await send("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/${j.lang}/${j.view}/${n}-${j.file}/` });
      try {
        for (let i = 0; i < 100; i++) { const { result } = await send("Runtime.evaluate", { expression: `location.pathname.includes(${JSON.stringify(j.file)}) && document.readyState === "complete"` }); if (result.value) break; await new Promise((r) => setTimeout(r, 20)); }
        const { result, exceptionDetails } = await send("Runtime.evaluate", { expression: `(${look})(${JSON.stringify(j)})`, awaitPromise: true, returnByValue: true });
        if (exceptionDetails) throw new Error(exceptionDetails.exception?.description?.split("\n")[0] || exceptionDetails.text);
        for (const f of result.value) faults.push(`${j.file}: ${f}`);
        fs.writeFileSync(path.join(OUT, `${j.file}.png`), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64"));
      } catch (e) { faults.push(`${j.file}: NOT TAKEN: ${e.message}`); }
      for (const e of errors) faults.push(`${j.file}: an error of the page: ${e.split("\n").slice(0, 2).join(" ")}`);
      await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
    }
  }));
} finally {
  chrome.kill();
  server.close(); server.closeAllConnections();
  await new Promise((r) => { chrome.once("exit", r); setTimeout(r, 5000); });
  try { fs.rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch { /* the browser holds it a little longer: it is in the temporary folder */ }
}
console.log(`${total} pictures of the Web UI (${LANGS.join(", ")}) in ${OUT}, ${Math.round((Date.now() - begun) / 1000)} s`);
for (const f of faults.sort()) console.log(f);
process.exit(faults.length ? 1 : 0);
