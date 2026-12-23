// A made-up BoltTorrent for the Web UI's page: its files as http.rs serves them, a list of torrents that answers what is
// done to it, and nothing real behind it. tools/webui-shots.mjs looks at the page over it, tools/webui/press.py presses
// through it, and by hand:
//
//   node tools/webui/server.mjs [port]      then http://127.0.0.1:<port>/ru/press/x/
//
// The address of a page is /<language>/<view>/<anything>/: what the page asks for lies under it. A view has a server of its
// own, made anew each time its page is opened.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const ASSETS = path.join(HERE, "../../crates/bolttorrent_services/src/webui/assets");
const FILES = path.join(HERE, "../../languages");
// English and Russian are the page's own, every other language is a file of languages/.
export const LANGUAGES = ["en", "ru", ...fs.readdirSync(FILES).filter((f) => f.endsWith(".po")).map((f) => f.slice(0, -3))];
const read = (name) => fs.readFileSync(path.join(ASSETS, name), "utf8");

const GB = 1024 ** 3, MB = 1024 ** 2, KB = 1024, DAY = 86400, NEVER = 8640000;
const now = () => Math.floor(Date.now() / 1000);
const HASH = (i) => (0x25e6438e + i * 7919).toString(16).padStart(8, "0") + "c1f0a94be27d5583b6490ed71c3a" + String(1000 + i);

function torrents(many) {
  const n = now(), one = (name, x) => ({ name, state: "stalledUP", progress: 1, size: GB, ratio: 0, uploaded: 0, category: "", tags: "", added_on: n - 3600, eta: NEVER, dlspeed: 0, upspeed: 0, num_seeds: 0, num_leechs: 0, num_complete: 0, num_incomplete: 0, priority: 0, save_path: "D:\\Downloads", max_ratio: -1, max_seeding_time: -1, max_inactive_seeding_time: -1, trackers_count: 3, stop_reason: "", error: "", bolttorrent_kind: "intake", ...x });
  const l = [
    one("Shareware games", { state: "missingFiles", progress: 0.83, size: 2.4 * GB, ratio: 0.2, uploaded: 492 * MB, error: "D:\\Downloads\\Shareware games: 2,0 / 2,4 GB", added_on: n - 60 * DAY }),
    one("Arch Linux 2026.12.01", { state: "downloading", progress: 0.644, size: 1.3 * GB, ratio: 0.03, uploaded: 42.8 * MB, category: "Linux", tags: "iso, work", dlspeed: 5.3 * MB, upspeed: 213 * KB, eta: 90, num_leechs: 22, num_complete: 409, num_incomplete: 25, priority: 1 }),
    one("OpenStreetMap, Europe extract", { state: "downloading", progress: 0.221, size: 3.9 * GB, ratio: 0.01, uploaded: 44 * MB, dlspeed: 2 * MB, upspeed: 50 * KB, eta: 100000, num_leechs: 9, num_complete: 72, num_incomplete: 11, priority: 2 }),
    one("Kdenlive, editing lessons", { state: "forcedDL", progress: 0.07, size: 6.2 * GB, uploaded: 22 * MB, category: "Films and series", dlspeed: 1.2 * MB, eta: 4800, num_leechs: 6, num_complete: 418, num_incomplete: 15 }),
    one("Fedora Workstation 43 Live", { state: "queuedDL", progress: 0, size: 2.4 * GB, category: "Linux", priority: 3 }),
    one("Freesound, nature sounds", { state: "stoppedDL", stop_reason: "user", progress: 0.41, size: 922 * MB, ratio: 0.02, uploaded: 18 * MB }),
    one("Live recordings, 2025", { state: "checkingUP", progress: 0.424, size: 7.6 * GB, tags: "private" }),
    one("Sintel", { state: "checkingResumeData", progress: 0.3, size: 4.4 * GB, bolttorrent_waits: "check" }),
    one("Blender Open Movies 4K", { state: "uploading", size: 64 * GB, ratio: 3.6, uploaded: 230 * GB, category: "Films and series", upspeed: 2.2 * MB, num_leechs: 5, num_complete: 389, num_incomplete: 26, added_on: n - 210 * DAY, bolttorrent_kind: "air" }),
    one("MIT 18.01 Calculus lectures, 2024", { state: "uploading", size: 23.4 * GB, ratio: 1.4, uploaded: 32.8 * GB, tags: "private", upspeed: 815 * KB, num_leechs: 3, added_on: n - 95 * DAY, bolttorrent_kind: "air" }),
    one("Photo archive 2019–2023 (RAW)", { state: "uploading", size: 182 * GB, ratio: 0.38, uploaded: 69.2 * GB, tags: "private", upspeed: 624 * KB, num_leechs: 2, added_on: n - 40 * DAY, bolttorrent_kind: "air" }),
    one("Ubuntu 24.04.1 Desktop amd64", { state: "uploading", size: 5.8 * GB, ratio: 12.2, uploaded: 70.8 * GB, category: "Linux", upspeed: 316 * KB, num_leechs: 4, added_on: n - 300 * DAY }),
    one("Debian 13.2 DVD 1–3", { state: "forcedUP", size: 11.9 * GB, ratio: 1.02, uploaded: 12.1 * GB, category: "Linux", upspeed: 140 * KB, num_leechs: 1, added_on: n - 3 * DAY }),
    one("Moby-Dick, audiobook (LibriVox)", { size: 1.1 * GB, ratio: 0.6, uploaded: 676 * MB, tags: "private", added_on: n - 12 * DAY }),
    one("Tears of Steel (2012)", { state: "stoppedUP", stop_reason: "limit", size: 7 * GB, ratio: 2, max_ratio: 2, ratio_limit: -2, uploaded: 14 * GB, category: "Films and series", added_on: n - 33 * DAY }),
    one("Big Buck Bunny (2008) 2160p", { state: "stoppedDL", stop_reason: "low_disk", progress: 0.07, size: 8.8 * GB }),
  ];
  const all = many ? Array.from({ length: many }, (_, i) => ({ ...l[i % 16], name: i < 16 ? l[i].name : `${l[i % 16].name} · ${i}` })) : l;
  return Object.fromEntries(all.map((x, i) => [HASH(i), { ...x, amount_left: Math.round(x.size * (1 - x.progress)) }]));
}
const SERIES = /Kdenlive|Sintel|Blender|MIT|Moby|Photo/;

function world(lang, view) {
  const many = Number((view.match(/^many(\d+)/) || [])[1]) || 0;
  return {
    lang, view, signed: !["login", "door"].includes(view), rid: 0, files: {}, limits: { dl_limit: 0, up_limit: 0, alt_dl_limit: 2048 * KB, alt_up_limit: 512 * KB }, quiet: false,
    torrents: view === "empty" ? {} : torrents(many), categories: { Linux: {}, "Films and series": { ratio_limit: 2 } }, tags: ["iso", "private", "work"], calls: [],
    prefs: { locale: lang, save_path: "D:\\Downloads", max_active_downloads: 3, max_ratio_enabled: true, max_ratio: 2, listen_port: 51413, dht: true, lsd: true, upnp: true, add_stopped_enabled: false, web_ui_username: "admin", bolttorrent_one_time_password: view === "onetime" },
  };
}
const filesOf = (w, h) => (w.files[h] ||= SERIES.test(w.torrents[h].name)
  ? Array.from({ length: 9 }, (_, i) => ({ index: i, name: `${w.torrents[h].name}/${String(i + 1).padStart(2, "0")} part ${i + 1}.mkv`, size: w.torrents[h].size / 9, progress: w.torrents[h].progress >= 1 ? 1 : i / 9, priority: i === 8 ? 0 : i === 0 ? 6 : 1, bolttorrent_check: { 2: "waiting", 3: "checking", 4: "unreadable" }[w.torrents[h].name === "Kdenlive, editing lessons" ? i : -1] || "" }))
  : [{ index: 0, name: `${w.torrents[h].name}.iso`, size: w.torrents[h].size, progress: w.torrents[h].progress, priority: 1 }]);

function state(w) {
  const l = Object.values(w.torrents), sum = (k) => l.reduce((n, x) => n + x[k], 0), start = w.view === "startup";
  return {
    dl_info_speed: sum("dlspeed"), up_info_speed: sum("upspeed"), dl_info_data: 9.8 * GB, up_info_data: 912.7 * GB, dht_nodes: 1387, free_space_on_disk: 412 * GB, connection_status: start ? "firewalled" : "connected",
    use_alt_speed_limits: w.quiet || start, dl_rate_limit: w.quiet ? w.limits.alt_dl_limit : w.limits.dl_limit, up_rate_limit: w.quiet ? w.limits.alt_up_limit : w.limits.up_limit,
    bolt_startup: start ? { step: "checking", done: 1250, total: 3163, progress: 0.4, eta: 700, current: "Ubuntu 24.04.1", waiting_for_check: 1913, seeding: 986 } : null,
  };
}
const READS = {
  "app/version": () => "v5.3.1",
  "app/preferences": (w) => w.prefs,
  "app/windowLook": () => ({ tablo_dark: "graphite", tablo_light: "chalk", tablo_accent: "#e4f21a" }),
  "sync/maindata": (w) => ({ rid: ++w.rid, full_update: true, torrents: w.torrents, categories: w.categories, tags: w.tags, server_state: state(w) }),
  "torrents/properties": (w, q) => { const x = w.torrents[q.get("hash")]; return x && { save_path: `${x.save_path}\\${x.name}`, total_size: x.size, pieces_have: Math.round(x.size * x.progress / 4 / MB), pieces_num: Math.round(x.size / 4 / MB), piece_size: 4 * MB, total_uploaded: x.uploaded, total_downloaded: x.size * x.progress, share_ratio: x.ratio, creation_date: now() - 400 * DAY, comment: "https://example.org/about" }; },
  "torrents/trackers": () => [
    { url: "** [DHT] **", tier: -1, status: 2, num_seeds: -1, num_leeches: -1, msg: "" },
    { url: "https://tracker.example.org/announce", tier: 0, status: 2, num_seeds: 1204, num_leeches: 260, msg: "" },
    { url: "udp://open.example.net:1337/announce", tier: 0, status: 3, num_seeds: 18, num_leeches: 4, msg: "" },
    { url: "udp://tracker.example.com:6969/announce", tier: 1, status: 4, num_seeds: -1, num_leeches: -1, msg: "" },
    { url: "https://second.example.com/announce", tier: 2, status: 1, num_seeds: -1, num_leeches: -1, msg: "" },
  ],
  "torrents/files": (w, q) => w.torrents[q.get("hash")] && filesOf(w, q.get("hash")),
  "sync/torrentPeers": (w, q) => ({ peers: Object.fromEntries(Array.from({ length: (w.torrents[q.get("hash")] || {}).num_leechs || 0 }, (_, i) => [i, { ip: `203.0.113.${17 + i * 9}`, port: 6881 + i, client: ["qBittorrent 5.1.4", "Transmission 4.1", "libtorrent 2.0.11", "BoltTorrent 2.7"][i % 4], connection: i % 3 ? "μTP" : "BT", progress: [1, 0.93, 0.4, 1, 0.71][i % 5], dl_speed: 2.4e5 - i * 9e3, up_speed: i % 2 ? 9e4 : 0 }])) }),
  "transfer/getSpeedLimits": (w) => w.limits,
  "transfer/speedHistory": () => ({ step: 15, down: Array.from({ length: 120 }, (_, i) => (i < 24 ? 3e5 : 6e6 + 2.2e6 * Math.sin(i / 5) * Math.cos(i / 11))), up: Array.from({ length: 120 }, (_, i) => 4e6 + 1.6e6 * Math.sin(i / 7 + 2)) }),
};
const each = (w, p, f) => { for (const h of (p.get("hashes") || p.get("hash") || "").split("|")) if (w.torrents[h]) f(w.torrents[h], h); };
const words = (p) => (p.get("tags") || "").split(",").filter(Boolean);
const WRITES = {
  "auth/login": (w, p) => { if (p.get("password") !== "right-one") return null; w.signed = true; return "Ok."; },
  "auth/logout": (w) => { w.signed = false; },
  "torrents/stop": (w, p) => each(w, p, (x) => { x.was = [x.state, x.dlspeed, x.upspeed]; x.state = x.progress < 1 && !x.state.startsWith("checking") ? "stoppedDL" : "stoppedUP"; x.stop_reason = "user"; x.dlspeed = x.upspeed = 0; }),
  "torrents/start": (w, p) => each(w, p, (x) => { [x.state, x.dlspeed, x.upspeed] = x.was || (x.progress < 1 ? ["downloading", 1.6 * MB, 0] : ["uploading", 0, 180 * KB]); x.stop_reason = ""; }),
  "torrents/recheck": (w, p) => each(w, p, (x) => { Object.assign(x, { state: "checkingUP", progress: 0.02, dlspeed: 0, upspeed: 0, error: "" }); }),
  "torrents/delete": (w, p) => each(w, p, (x, h) => { delete w.torrents[h]; }),
  "torrents/setCategory": (w, p) => each(w, p, (x) => { x.category = p.get("category"); }),
  "torrents/addTags": (w, p) => { for (const g of words(p)) if (!w.tags.includes(g)) w.tags.push(g); each(w, p, (x) => { x.tags = [...new Set([...x.tags.split(", ").filter(Boolean), ...words(p)])].join(", "); }); },
  "torrents/removeTags": (w, p) => each(w, p, (x) => { x.tags = x.tags.split(", ").filter((g) => !words(p).includes(g)).join(", "); }),
  "torrents/rename": (w, p) => { w.torrents[p.get("hash")].name = p.get("name"); },
  "torrents/createCategory": (w, p) => { w.categories[p.get("category")] = {}; },
  "torrents/filePrio": (w, p) => { for (const i of p.get("id").split("|")) filesOf(w, p.get("hash"))[i].priority = Number(p.get("priority")); },
  "torrents/renameFile": (w, p) => { filesOf(w, p.get("hash")).find((f) => f.name === p.get("oldPath")).name = p.get("newPath"); },
  "torrents/searchDht": (w, p) => Object.fromEntries(p.get("hashes").split("|").map((h) => [h, { result: "too_soon", wait_secs: 9 }])),
  "torrents/add": (w, p) => { const name = decodeURIComponent((p.get("urls") || "").match(/dn=([^&\n]+)/)?.[1] || "New torrent").replaceAll("+", " "), stop = p.get("stopped") === "true", i = Object.keys(w.torrents).length + 100; w.torrents[HASH(i)] = { ...Object.values(torrents())[1], name, category: p.get("category") || "", tags: "", state: stop ? "stoppedDL" : "downloading", stop_reason: stop ? "user" : "", progress: 0.001, dlspeed: stop ? 0 : 3.4 * MB, eta: 930, added_on: now() }; },
  "app/setPreferences": (w, p) => { const j = JSON.parse(p.get("json")); Object.assign(w.prefs, j); if (j.web_ui_password || j.web_ui_username) w.signed = false; delete w.prefs.web_ui_password; },
  "transfer/toggleSpeedLimitsMode": (w) => { w.quiet = !w.quiet; },
  "transfer/setSpeedLimits": (w, p) => { for (const [k, v] of p) w.limits[k] = Number(v); },
};

// What the server makes of a translation for the page (`words` in http.rs): the texts of the file that have words, looked up
// by the English ones.
function translated(lang) {
  const said = new Map(), many = new Map();
  for (const entry of fs.readFileSync(path.join(FILES, `${lang}.po`), "utf8").split(/\r?\n\r?\n/)) {
    const field = (name) => entry.match(new RegExp(`^${name} (".*")$`, "m"));
    const text = (name) => { const m = field(name); return m ? JSON.parse(m[1]) : undefined; };
    if (/^#, .*fuzzy/m.test(entry) || /^#~/m.test(entry)) continue;
    const forms = [0, 1, 2, 3, 4, 5].map((i) => text(`msgstr\\[${i}\\]`)).filter((s) => s !== undefined), own = forms.length ? forms : text("msgstr");
    const into = forms.length ? many : said;
    if (text("msgid") && own && own.length && [own].flat().every(Boolean) && !into.has(text("msgid"))) into.set(text("msgid"), own);
  }
  const words1 = Object.fromEntries(Object.entries(JSON.parse(read("words.json"))).map(([name, table]) => [name, Object.fromEntries(Object.entries(table).map(([k, [en]]) => [k, (Array.isArray(en) ? many.get(en[0]) : said.get(en)) || en]))]));
  return { lang, forms: "0" + "0" + "1".repeat(198), words: words1 };
}

const TYPES = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".html": "text/html", ".woff2": "font/woff2" };
// As http.rs puts them together.
export const script = () => `"use strict";\nconst WORDS = ${read("words.json")};\n${["icons.js", "base.js", "layers.js", "app.js"].map(read).join("")}`;
const style = () => read("themes.css") + read("app.css");

// `extra(name, page, request)` may answer first: [type, body]. `page` is what the address says.
export function serve(extra = () => null) {
  const worlds = new Map();
  return http.createServer(async (req, res) => {
    const url = new URL(req.url, "http://localhost"), [, lang, view, size, ...rest] = decodeURIComponent(url.pathname).split("/"), name = rest.join("/") || "index.html", key = `${lang}/${view}/${size}`;
    const send = (status, type, body) => { res.writeHead(status, { "content-type": type.startsWith("font") ? type : `${type}; charset=utf-8`, "cache-control": "no-store" }); res.end(body); };
    let body = Buffer.alloc(0);
    for await (const part of req) body = Buffer.concat([body, part]);
    const own = extra(name, { lang, view, size, key }, body.toString());
    if (own) return send(200, ...own);
    if (name === "index.html") worlds.set(key, world(lang, view));
    const w = worlds.get(key);
    if (!w) return send(404, "text/plain", "");
    if (name.startsWith("api/v2/")) {
      const what = name.slice(7);
      if (view === "down") return req.socket.destroy();
      if (view === "refused") return send(401, "text/plain", "Unauthorized");
      if (!w.signed && what !== "auth/login") return send(403, "text/plain", "Forbidden");
      if (req.method === "POST") {
        const type = req.headers["content-type"] || "", p = type.includes("multipart") ? await new Response(body, { headers: { "content-type": type } }).formData() : new URLSearchParams(body.toString());
        w.calls.push(what);
        const answer = WRITES[what] ? WRITES[what](w, p) : undefined;
        return answer === null ? send(401, "text/plain", "Fails.") : typeof answer === "object" ? send(200, "application/json", JSON.stringify(answer)) : send(200, "text/plain", "Ok.");
      }
      const answer = READS[what] && READS[what](w, url.searchParams);
      return answer === undefined ? send(404, "text/plain", "Not Found") : typeof answer === "string" ? send(200, "text/plain", answer) : send(200, "application/json", JSON.stringify(answer));
    }
    if (name === "words") return ["en", "ru"].includes(lang) ? send(404, "text/plain", "") : send(200, "application/json", JSON.stringify(translated(lang)));
    if (name === "app.js") return send(200, TYPES[".js"], script());
    if (name === "app.css") return send(200, TYPES[".css"], style());
    const file = path.join(ASSETS, name.startsWith("fonts/") ? "fonts" : "", path.basename(name));
    if (!fs.existsSync(file) || !TYPES[path.extname(file)]) return send(404, "text/plain", "");
    return send(200, TYPES[path.extname(file)], fs.readFileSync(file));
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const port = Number(process.argv[2]) || 18082;
  serve().listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}/ru/press/x/`));
}
