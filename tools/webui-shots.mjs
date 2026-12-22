// Pictures of the Web UI's page in every language it has, and a check that its words fit.
//
//   node tools/webui-shots.mjs [--out <folder>] [--browser <exe>]
//
// The page (crates/bolttorrent_services/src/webui/assets) runs in a headless Chrome or Edge over a
// made-up server of this script: no BoltTorrent is started, no torrent and no setting is touched.
// The languages, the tabs and the dialogs are read from app.js, so a new one is looked at by
// itself. The script ends with 1 when a text is cut off, leaves its box or lies over another.
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const option = (name, usual) => {
  const at = process.argv.indexOf(`--${name}`);
  return at > 0 ? process.argv[at + 1] : usual;
};

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ASSETS = path.join(HERE, "../crates/bolttorrent_services/src/webui/assets");
const OUT = path.resolve(option("out", path.join(os.tmpdir(), "bolttorrent-webui")));
// As small as the program's own window, and the layout the page has for 760 and less.
const SIZES = [[960, 640], [700, 640]];

const app = fs.readFileSync(path.join(ASSETS, "app.js"), "utf8");
const LANGUAGES = Object.keys(new Function(`${app.slice(app.indexOf("const T = {"), app.indexOf("function plural("))} return T;`)());
const DIALOGS = [...app.matchAll(/function (\w+Dialog)\(/g)].map((m) => m[1]);
const TABS = JSON.parse(app.match(/const tabs = (\[[^\]]+\])/)[1]);
const VIEWS = ["login", "trouble", "startup", ...TABS, ...DIALOGS];

// ---- the server ---------------------------------------------------------------------------------

const torrent = (hash, name, more) => ({
  name, state: "stalledUP", progress: 1, size: 3.2e9, ratio: 1.43, tags: "", category: "", added_on: 1766300000, eta: 8640000, dlspeed: 0, upspeed: 0, ...more,
});
const TORRENTS = {
  a1: torrent("a1", "Fedora-Workstation-Live-43", { state: "downloading", progress: 0.432, dlspeed: 11.4e6, upspeed: 1.2e6, eta: 100000, category: "Linux", tags: "iso, work", bolttorrent_kind: "air" }),
  a2: torrent("a2", "Arch Linux 2026.12.01", { state: "uploading", upspeed: 4.1e6, ratio: 12.07, category: "Linux", tags: "iso" }),
  a3: torrent("a3", "Big Buck Bunny (2008) 2160p", { state: "stoppedDL", progress: 0.07 }),
  a4: torrent("a4", "Sintel", { state: "checkingResumeData", progress: 0.3, bolttorrent_waits: "check" }),
  a5: torrent("a5", "Tears of Steel", { state: "missingFiles", error: "D:\\Video is gone" }),
  a6: torrent("a6", "debian-13.2.0-amd64-DVD-1.iso", { state: "forcedDL", progress: 0.91, dlspeed: 220e3, eta: 700 }),
};
const HASH = "5a8062c076fa85e8056451c0d9aa04349ae27909";
const ANSWERS = {
  "app/version": () => "v5.0.0",
  "app/preferences": (v) => ({ locale: v.lang, save_path: "D:\\Downloads", max_active_downloads: 3, max_ratio_enabled: true, max_ratio: 2, listen_port: 51413, dht: true, upnp: true }),
  "sync/maindata": (v) => ({
    rid: 1, full_update: true, torrents: TORRENTS, tags: ["iso", "work"],
    categories: { Linux: {}, "Films and series": {} },
    server_state: {
      dl_info_speed: 11.6e6, up_info_speed: 5.3e6, dl_info_data: 48.2e9, up_info_data: 912.7e9, connection_status: "firewalled", dht_nodes: 1387, free_space_on_disk: 412e9,
      use_alt_speed_limits: v.view === "startup",
      bolt_startup: v.view === "startup" ? { step: "checking", done: 1250, total: 3163, progress: 0.4, eta: 700 } : undefined,
    },
  }),
  "torrents/properties": () => ({
    save_path: "D:\\Downloads\\Fedora-Workstation-Live-43", total_size: 3.2e9, pieces_have: 1322, pieces_num: 3060, piece_size: 1048576, total_uploaded: 4.6e9, total_downloaded: 1.4e9,
    share_ratio: 1.43, seeds: 48, seeds_total: 1204, peers: 17, peers_total: 260, addition_date: 1766300000, creation_date: 1761000000, comment: "https://fedoraproject.org/workstation",
  }),
  "torrents/trackers": () => [
    { url: "** [DHT] **", tier: -1, status: 2, num_seeds: -1, num_leeches: -1, msg: "" },
    { url: "https://torrent.fedoraproject.org/announce", tier: 0, status: 2, num_seeds: 1204, num_leeches: 260, msg: "" },
    { url: "udp://tracker.example.org:1337/announce", tier: 1, status: 4, num_seeds: 0, num_leeches: 0, msg: "timed out" },
  ],
  "torrents/files": () => ["waiting", "checking", "unreadable", ""].map((bolttorrent_check, index) => ({
    index, name: `Fedora-Workstation-Live-43/part ${index + 1}.iso`, size: 8e8, progress: index / 4, priority: index === 2 ? 0 : index === 3 ? 6 : 1, bolttorrent_check,
  })),
  "sync/torrentPeers": () => ({ peers: Object.fromEntries([1, 2, 3].map((n) => [n, { ip: `203.0.113.${n}`, port: 51413, client: "qBittorrent 5.1.4", connection: "μTP", progress: n / 3, dl_speed: 2.4e6 * n, up_speed: 9e4 * n }])) }),
  "transfer/getSpeedLimits": () => ({ dl_limit: 1024e4, up_limit: 2048e3, alt_dl_limit: 5e5, alt_up_limit: 5e5 }),
};

const TYPES = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".html": "text/html" };
const faults = [];
const seen = new Set();

// The address of a page is /<language>/<view>/<size>/: what the page asks for lies under it.
const server = http.createServer(async (req, res) => {
  const [, lang, view, size, ...rest] = decodeURIComponent(new URL(req.url, "http://localhost").pathname).split("/");
  const name = rest.join("/") || "index.html";
  const send = (status, type, body) => { res.writeHead(status, { "content-type": `${type}; charset=utf-8` }); res.end(body); };
  if (name === "told") {
    let body = "";
    for await (const part of req) body += part;
    seen.add(`${lang}/${view}/${size}`);
    for (const f of JSON.parse(body)) faults.push(`${lang}, ${view}, ${size}: ${f}`);
    return send(200, "text/plain", "");
  }
  if (name === "look.js") {
    return send(200, "text/javascript", `(${look})(${JSON.stringify({ view, tabs: TABS })});`);
  }
  if (name.startsWith("api/v2/")) {
    const what = name.slice("api/v2/".length);
    if (view === "login") return send(403, "text/plain", "Forbidden");
    if (view === "trouble") return send(401, "text/plain", "Unauthorized");
    const answer = ANSWERS[what] ? ANSWERS[what]({ lang, view }) : "Ok.";
    return typeof answer === "string" ? send(200, "text/plain", answer) : send(200, "application/json", JSON.stringify(answer).replaceAll('"a1"', `"${HASH}"`));
  }
  const file = path.join(ASSETS, path.basename(name));
  if (!fs.existsSync(file)) return send(404, "text/plain", "");
  const body = fs.readFileSync(file, "utf8");
  send(200, TYPES[path.extname(file)], name === "index.html" ? body.replace("</head>", '<script src="look.js" defer></script></head>') : body);
});

// ---- in the page ----------------------------------------------------------------------------------

// Opens the view and tells what does not fit in it. Runs in the browser, beside app.js.
async function look({ view, tabs }) {
  /* global S, render, renderDetails */
  const until = async (done) => {
    for (let i = 0; i < 200 && !done(); i++) await new Promise((f) => setTimeout(f, 20));
  };
  const asked = view === "login" || view === "trouble";
  await until(() => document.querySelector(asked ? ".login" : "tbody tr"));
  if (!asked) {
    if (tabs.includes(view)) S.tab = view;
    const all = Object.keys(S.torrents);
    const hash = all.find((h) => h.length > 10);
    const several = ["removeDialog", "categoryDialog", "tagsDialog"].includes(view);
    S.selected = new Set(several ? all : [hash]);
    render();
    renderDetails();
    await until(() => several || document.querySelector(".pane").children.length);
    if (view.endsWith("Dialog")) {
      window.eval(view)(hash, "Fedora-Workstation-Live-43/part 1.iso");
      await until(() => document.querySelector(".dialog"));
    }
  }
  await document.fonts.ready;

  const out = [];
  const top = document.querySelector(".veil") || document.body;
  const boxed = (s) => s.borderTopWidth !== "0px" && s.borderLeftWidth !== "0px";
  const scrolls = (v) => v === "auto" || v === "scroll";
  const lines = [];
  const walk = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const text = n.data.trim();
    const own = n.parentElement;
    if (!text || own.closest("script, noscript, option, textarea") || !own.checkVisibility()) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) {
      let shown = true;
      let sideways = false;
      for (let a = own; a && a !== document.documentElement; a = a.parentElement) {
        const s = getComputedStyle(a);
        const b = a.getBoundingClientRect();
        const aside = r.right > b.right + 1 || r.left < b.left - 1;
        const below = r.bottom > b.bottom + 1 || r.top < b.top - 1;
        // What scrolls shows the rest when it is asked to.
        if (scrolls(s.overflowY) && below) { shown = false; break; }
        if (scrolls(s.overflowX) && aside) { sideways = true; break; }
        if (s.display === "inline" || !(aside || below)) continue;
        if (boxed(s) || s.overflowX === "hidden") {
          out.push(`«${text}» goes out of its box (${a.tagName.toLowerCase()} ${a.className})`);
          break;
        }
      }
      if (!shown || sideways) continue;
      if (r.right > innerWidth + 1 || r.left < -1) out.push(`«${text}» goes past the side of the window`);
      if (document.querySelector(".shell") && r.bottom > innerHeight + 1) out.push(`«${text}» goes past the bottom of the window`);
      lines.push([text, r]);
    }
  }
  for (const [i, [a, x]] of lines.entries()) {
    for (const [b, y] of lines.slice(i + 1)) {
      const over = Math.min(x.right, y.right) - Math.max(x.left, y.left) > 1 && Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top) > 3;
      if (over) out.push(`«${a}» and «${b}» lie over each other`);
    }
  }
  const pen = document.createElement("canvas").getContext("2d");
  for (const e of top.querySelectorAll("input[placeholder], select")) {
    const s = getComputedStyle(e);
    pen.font = s.font;
    // A list keeps room for its arrow.
    const room = e.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) - (e.tagName === "SELECT" ? 16 : 0);
    const words = e.tagName === "SELECT" ? [...e.options].map((o) => o.text) : [e.placeholder];
    for (const w of words) if (pen.measureText(w).width > room + 1) out.push(`«${w}» is wider than its ${e.tagName.toLowerCase()}`);
  }
  await fetch("told", { method: "POST", body: JSON.stringify([...new Set(out)]) });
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

const shoot = (exe, profile, url, [w, h], png) => new Promise((done, failed) => {
  const args = ["--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars", "--force-device-scale-factor=1",
    `--user-data-dir=${profile}`, `--window-size=${w},${h}`, "--virtual-time-budget=6000", `--screenshot=${png}`, url];
  const p = spawn(exe, args, { stdio: "ignore", windowsHide: true });
  const late = setTimeout(() => p.kill(), 60_000);
  p.on("error", failed);
  p.on("exit", () => { clearTimeout(late); done(); });
});

fs.mkdirSync(OUT, { recursive: true });
const exe = browser();
const profiles = fs.mkdtempSync(path.join(os.tmpdir(), "bolttorrent-webui-"));
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const jobs = LANGUAGES.flatMap((lang) => SIZES.flatMap(([w, h]) => VIEWS.map((view) => ({ lang, view, size: [w, h] }))));
const count = jobs.length;
const missing = [];
await Promise.all(Array.from({ length: Math.min(6, os.availableParallelism()) }, async (_, n) => {
  for (let j = jobs.shift(); j; j = jobs.shift()) {
    const size = j.size.join("x");
    const png = path.join(OUT, `${j.lang}-${size}-${j.view}.png`);
    fs.rmSync(png, { force: true });
    await shoot(exe, path.join(profiles, String(n)), `http://127.0.0.1:${server.address().port}/${j.lang}/${j.view}/${size}/`, j.size, png);
    if (!fs.existsSync(png) || !seen.has(`${j.lang}/${j.view}/${size}`)) missing.push(`${j.lang}, ${j.view}, ${size}`);
  }
}));
server.close();
fs.rmSync(profiles, { recursive: true, force: true, maxRetries: 5 });

console.log(`${count} pictures of the Web UI (${LANGUAGES.join(", ")}) in ${OUT}`);
for (const m of missing) console.log(`NOT TAKEN: ${m}`);
for (const f of faults.sort()) console.log(f);
process.exit(faults.length || missing.length ? 1 : 0);
