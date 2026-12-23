// Checks of the built-in page (assets/app.js and what goes in front of it) over a tiny made-up DOM and server: run by the
// test `the_built_in_page_does_what_it_shows` when Node is installed, or by hand with `node app_test.js`. How the page
// looks and answers in a real browser: tools/webui-shots.mjs and tools/webui/press.py.
"use strict";

const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// ---- a DOM with just what the page uses -------------------------------------------------------

class Node {
  get nextSibling() { const l = this.parent ? this.parent.kids : []; return l[l.indexOf(this) + 1] || null; }
  get parentNode() { return this.parent || null; }
  remove() { if (this.parent) this.parent.kids = this.parent.kids.filter((k) => k !== this); this.parent = null; }
}
class Text extends Node {
  constructor(text) { super(); this.text = String(text); }
  get textContent() { return this.text; }
}
const kebab = (k) => `data-${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
// One part of a selector: a name, classes, attributes, `:not(…)`.
function compound(e, text) {
  let rest = text;
  const take = (re) => { const m = rest.match(re); if (m) rest = rest.slice(m[0].length); return m; };
  const tag = take(/^[\w-]+|^\*/);
  if (tag && tag[0] !== "*" && tag[0] !== e.tag) return false;
  while (rest) {
    let m;
    if ((m = take(/^\.([\w-]+)/))) { if (!e.classList.contains(m[1])) return false; }
    else if ((m = take(/^\[([\w-]+)(?:="?([^"\]]*)"?)?\]/))) { const v = e.getAttribute(m[1]); if (v === null || (m[2] !== undefined && v !== m[2])) return false; }
    else if ((m = take(/^:not\(((?:[^()]|\([^()]*\))*)\)/))) { if (e.matches(m[1])) return false; }
    else if ((m = take(/^:disabled/))) { if (!e.disabled) return false; }
    else if (take(/^:[\w-]+/)) return false;
    else throw new Error(`a selector this DOM does not know: ${text}`);
  }
  return true;
}
class Element extends Node {
  constructor(tag) {
    super();
    Object.assign(this, { tag, attrs: {}, kids: [], on: {}, className: "", checked: false, disabled: false, hidden: false, inert: false, tabIndex: 0, files: [], parent: null, scrollTop: 0, clientWidth: 1400, clientHeight: 100000, scrollWidth: 0, offsetWidth: 100, offsetHeight: 100, own: undefined });
    const names = () => this.className.split(" ").filter(Boolean);
    this.classList = { contains: (c) => names().includes(c), toggle: (c, on) => { const l = names().filter((x) => x !== c); if (on === undefined ? !names().includes(c) : on) l.push(c); this.className = l.join(" "); }, add: (c) => this.classList.toggle(c, true), remove: (c) => this.classList.toggle(c, false) };
    this.dataset = new Proxy({}, { get: (_, k) => this.attrs[kebab(k)], set: (_, k, v) => { this.attrs[kebab(k)] = String(v); return true; }, deleteProperty: (_, k) => delete this.attrs[kebab(k)], has: (_, k) => kebab(k) in this.attrs });
    this.style = { setProperty: (k, v) => { this.style[k] = v; }, removeProperty: (k) => { delete this.style[k]; } };
  }
  get tagName() { return this.tag.toUpperCase(); }
  // a <select> has the value of its first option until another is chosen
  get value() { return this.own !== undefined ? this.own : this.tag === "select" ? (this.querySelector("option") || {}).value : this.attrs.value || ""; }
  set value(v) { this.own = String(v); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  hasAttribute(k) { return k in this.attrs; }
  removeAttribute(k) { delete this.attrs[k]; }
  toggleAttribute(k, on) { if (on) this.attrs[k] = ""; else delete this.attrs[k]; }
  addEventListener(k, f) { (this.on[k] ||= []).push(f); }
  removeEventListener(k, f) { this.on[k] = (this.on[k] || []).filter((x) => x !== f); }
  insertBefore(n, ref) { n.remove(); n.parent = this; const i = ref ? this.kids.indexOf(ref) : this.kids.length; this.kids.splice(i, 0, n); }
  append(...kids) { for (const k of kids) this.insertBefore(k instanceof Node ? k : new Text(k), null); }
  prepend(...kids) { for (const k of kids.reverse()) this.insertBefore(k instanceof Node ? k : new Text(k), this.kids[0]); }
  replaceChildren(...kids) { for (const k of [...this.kids]) k.remove(); this.append(...kids); }
  replaceWith(n) { this.parent.insertBefore(n, this); this.remove(); }
  get children() { return this.kids.filter((k) => k instanceof Element); }
  get firstChild() { return this.kids[0] || null; }
  get lastChild() { return this.kids.at(-1) || null; }
  get firstElementChild() { return this.children[0] || null; }
  get isConnected() { for (let e = this; e; e = e.parent) if (e.top) return true; return false; }
  contains(n) { for (let e = n; e; e = e.parent) if (e === this) return true; return false; }
  getBoundingClientRect() { return { top: 0, left: 0, right: 100, bottom: 30, width: 100, height: 30 }; }
  focus() { if (this.isConnected) this.doc.activeElement = this; }
  blur() {} select() {} scrollIntoView() {} setPointerCapture() {} showPopover() {}
  showModal() { this.attrs.open = ""; }
  close() { delete this.attrs.open; }
  requestSubmit() { return fire(this, "submit"); }
  set innerHTML(t) { this.kids = []; }
  get textContent() { return this.kids.map((k) => k.textContent).join(""); }
  set textContent(t) { this.replaceChildren(new Text(t)); }
  all() { return this.kids.flatMap((k) => (k instanceof Element ? [k, ...k.all()] : [])); }
  matches(selector) {
    return selector.split(",").some((one) => {
      const parts = one.trim().split(/\s+(?![^[]*\])/), last = parts.pop();
      if (!compound(this, last)) return false;
      let e = this.parent;
      for (const p of parts.reverse()) { while (e && !compound(e, p)) e = e.parent; if (!e) return false; e = e.parent; }
      return true;
    });
  }
  closest(selector) { for (let e = this; e; e = e.parent) if (e.matches(selector)) return e; return null; }
  querySelectorAll(selector) { return this.all().filter((e) => e.matches(selector)); }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
}
// An event that goes up from an element, as a browser's; resolves when what listens is done.
async function fire(target, type, more) {
  const e = { type, target, detail: 1, clientX: 5, clientY: 5, preventDefault() {}, stopPropagation() { this.stopped = true; }, ...more };
  for (let n = target; n && !e.stopped; n = n.parent) for (const f of [...(n.on[type] || [])]) await f({ ...e, currentTarget: n, preventDefault() {}, stopPropagation() { e.stopped = true; } });
}

// ---- a page with a server behind it -------------------------------------------------------------

const PARTS = ["icons.js", "base.js", "layers.js", "app.js"];
// The page's script as http.rs serves it: its words first.
const asset = (name) => fs.readFileSync(path.join(__dirname, "assets", name), "utf8");
const source = () => PARTS.slice(1).map(asset).join("");
const script = () => `"use strict";\nconst WORDS = ${asset("words.json")};\n${PARTS.map(asset).join("")}`;

function page(torrents, opts) {
  const o1 = opts || {};
  const body = new Element("body"), app = new Element("div"), html = new Element("html");
  body.top = html.top = true;
  body.append(app);
  const doc = {
    body, documentElement: html, activeElement: body, getElementById: () => app, hidden: false, on: {},
    createElement: (tag) => Object.assign(new Element(tag), { doc }), createElementNS: (_, tag) => Object.assign(new Element(tag), { doc }), createTextNode: (t) => new Text(t),
    querySelector: (s) => body.querySelector(s), querySelectorAll: (s) => body.querySelectorAll(s),
    addEventListener: (k, f) => { (doc.on[k] ||= []).push(f); }, removeEventListener: () => {}, execCommand: () => true,
  };
  const calls = [];
  const timers = new Map();
  const stored = new Map(Object.entries(o1.stored || {}));
  let timer = 0;
  const server = {
    status: {}, down: false,
    prefs: { locale: "en", save_path: "D:\\Downloads", max_active_downloads: 3, max_ratio_enabled: true, max_ratio: 1.25, web_ui_username: "admin", ...o1.prefs },
    torrents, look: o1.look || {}, state: {},
  };
  const answer = (url) => {
    // `words?lang=hu`: a language the page itself does not have.
    if (url.startsWith("words?")) return server.words ? [200, server.words] : [404, "Not Found"];
    const name = url.replace("api/v2/", "").split("?")[0];
    if (server.status[name] || server.status.all) return [server.status[name] || server.status.all, "Unauthorized"];
    if (server.answers && server.answers[name]) return [200, server.answers[name]];
    if (name === "app/version") return [200, "v5"];
    if (name === "app/preferences") return [200, { ...server.prefs }];
    if (name === "app/windowLook") return [200, server.look];
    if (name === "sync/maindata") {
      return [200, JSON.parse(JSON.stringify({ rid: 1, full_update: true, torrents: server.torrents, categories: { films: {}, tv: {} }, tags: ["a", "b", "c"], server_state: server.state }))];
    }
    if (name === "torrents/files") return [200, server.files || []];
    if (name === "torrents/trackers") return [200, []];
    if (name.startsWith("torrents/properties") || name.startsWith("transfer/") || name.startsWith("sync/")) return [200, {}];
    return [200, "Ok."];
  };
  const media = (q) => ({ matches: q.includes("max-width") ? !!o1.phone : q.includes("coarse") ? !!o1.phone : q.includes("dark") ? !o1.light : false, addEventListener: () => {} });
  const context = vm.createContext({
    Node, FormData, URLSearchParams, console, TypeError, performance, matchMedia: media, innerWidth: 1400, innerHeight: 100000,
    navigator: { language: o1.language || "en-US", userAgent: "Windows" },
    location: { host: "10.0.0.2:8080", hostname: "10.0.0.2" }, history: { state: null, pushState() {}, back() {} },
    localStorage: { getItem: (k) => (stored.has(k) ? stored.get(k) : null), setItem: (k, v) => stored.set(k, v) },
    getComputedStyle: () => ({ getPropertyValue: (k) => (k === "--text" ? "#161a22" : o1.light ? "#eef0f3" : "#1b1c1f") }),
    requestAnimationFrame: (f) => f(), ResizeObserver: class { observe() {} disconnect() {} }, DOMRect: class { constructor(x, y) { Object.assign(this, { left: x, right: x, top: y, bottom: y, width: 0, height: 0 }); } },
    addEventListener: () => {}, removeEventListener: () => {}, document: doc,
    setTimeout: (f, ms) => { timers.set(++timer, { f, ms }); return timer; },
    clearTimeout: (id) => timers.delete(id),
    fetch: async (url, o) => {
      if (server.down) throw new context.TypeError("Failed to fetch");
      if (o.method === "POST") calls.push([url.replace("api/v2/", ""), o.body instanceof FormData ? Object.fromEntries(o.body) : Object.fromEntries(o.body || [])]);
      const [status, data] = answer(url);
      const json = typeof data !== "string";
      return {
        status, ok: status < 300, statusText: "",
        headers: { get: () => (json ? "application/json" : "text/plain") },
        text: async () => (json ? JSON.stringify(data) : data),
      };
    },
  });
  vm.runInContext(script(), context);
  const settle = async () => { for (let i = 0; i < 12; i++) await new Promise((done) => { setImmediate(done); }); };
  const p = {
    app, body, html, calls, server, settle, stored,
    js: (code) => vm.runInContext(code, context),
    // Chooses torrents, as with the mouse, and opens the pane.
    choose(...hashes) { p.js(`S.sel = new Set(${JSON.stringify(hashes)}); S.open = true; render(true)`); },
    dialog: () => body.querySelectorAll("dialog").at(-1) || null,
    menu: () => body.querySelectorAll(".pop, dialog.menu").at(-1) || null,
    // What is over the page goes first, as for a hand.
    button: (label) => { const seen = (b) => { for (let e = b; e; e = e.parent) if (e.hidden || (!o1.phone && e.classList.contains("phone"))) return false; return true; }, l = body.querySelectorAll("button").filter((b) => (b.textContent === label || b.attrs["aria-label"] === label) && seen(b)); return l.filter((b) => b.closest("dialog, .pop")).at(-1) || l.at(-1); },
    async click(label) { const b = p.button(label); assert.ok(b, `a button "${label}"`); if (!b.disabled) await (b.attrs.type === "submit" ? fire(b.closest("form"), "submit") : fire(b, "click")); await settle(); },
    async submit(d) { await fire(d.querySelector("form"), "submit"); await settle(); },
    // Lets the timers that wait no longer than this run out.
    async wait(ms) {
      const due = [...timers].filter(([, x]) => x.ms <= ms);
      for (const [id, x] of due) { timers.delete(id); x.f(); }
      await settle();
    },
    tick: () => p.wait(5000),
    // Classic's table: { name: { column: text } }.
    rows() {
      const names = p.js("L.cols.map((c) => c[0])");
      return Object.fromEntries(body.querySelectorAll("tr").filter((r) => r.of).map((r) => [r.of.name, Object.fromEntries(names.map((n) => [n, r.p[n].textContent.replaceAll("\u00a0", " ")]))]));
    },
    side: () => Object.fromEntries(body.querySelectorAll(".nav .it").map((b) => b.children.slice(-2).map((e) => e.textContent))),
  };
  return p;
}

const torrent = (name, more) => ({ name, state: "stalledUP", progress: 1, size: 1, ratio: 0, uploaded: 0, dlspeed: 0, upspeed: 0, eta: 8640000, tags: "", category: "", added_on: 1, ...more });
const three = () => ({ h1: torrent("One", { tags: "a, b" }), h2: torrent("Two", { tags: "a, c", category: "tv" }), h3: torrent("Other", { tags: "a" }) });
const nb = (s) => s.replaceAll("\u00a0", " ");

const TABLES = "Object.values(TABLES)";

const checks = {
  // Issue #23: the page in every language it has.
  async "every string is in every language"() {
    const p = page({});
    await p.settle();
    // of each table: { en: { name: what it is }, ru: … }
    const what = "(v) => typeof v === 'function' ? `a function of ${v.length}` : Array.isArray(v) ? (v.every(Boolean) ? 'the forms of a word' : 'nothing') : v.trim() ? 'a string' : 'nothing'";
    const tables = p.js(`${TABLES}.map((x) => Object.fromEntries(Object.entries(x).map(([l, words]) =>
      [l, Object.fromEntries(Object.entries(words).map(([k, v]) => [k, (${what})(v)]))])))`);
    const languages = Object.keys(tables[0]);
    assert.ok(languages.includes("en") && languages.length > 1);
    for (const table of tables) {
      assert.deepEqual(Object.keys(table), languages, "a table without one of the languages");
      for (const l of languages) assert.deepEqual(table[l], table.en, `${l} against en`);
    }
    const asked = [...source().matchAll(/\bt\("(\w+)"[,)]/g)].map((m) => m[1]);
    for (const k of new Set(asked)) assert.ok(k in tables[0].en, `t("${k}") has no words`);
    for (const [name, table] of Object.entries(JSON.parse(asset("words.json")))) {
      for (const [k, [en, ru]] of Object.entries(table)) {
        const values = (s) => [...String(s).matchAll(/\{\w+\}/g)].map((m) => m[0]).sort();
        assert.deepEqual(values(ru), values(en), `${name}.${k}: the same values in both languages`);
      }
    }
    assert.doesNotMatch(source(), /\blang ===/, "words chosen past the tables");
  },

  // The whole page in a made-up language, every string of it in ‹marks›: words without them are
  // written in the code, and stay English in every language.
  async "nothing is said past the tables"() {
    const past = new Set();
    let seen = 0;
    const functions = [...source().matchAll(/function (\w+(?:Dialog|Menu))\(/g)].map((m) => m[1]);
    assert.ok(functions.length > 9, `the dialogs and menus are found by their names: ${functions}`);
    for (const [look, phone] of [["classic", false], ["tablo", false], ["classic", true], ["tablo", true]]) {
      // Names without a letter: what has letters is the page's.
      const p = page({
        1: torrent("001", { hash: "1", size: 3e9, dlspeed: 5000, progress: 0.5, state: "downloading", eta: 100000, tags: "7", category: "8", bolttorrent_kind: "air", added_on: 0, num_seeds: 3 }),
        2: torrent("002", { hash: "2", state: "checkingResumeData", bolttorrent_waits: "load", tags: "7, 9", added_on: 0 }),
        3: torrent("003", { hash: "3", state: "downloading", progress: 0.5, eta: 300, added_on: 0 }),
        4: torrent("004", { hash: "4", state: "queuedDL", progress: 0, priority: 2, added_on: 0 }),
        5: torrent("005", { hash: "5", state: "stoppedUP", stop_reason: "limit", ratio: 2, max_ratio: 2, added_on: 0 }),
        6: torrent("006", { hash: "6", state: "stoppedDL", stop_reason: "low_disk", progress: 0.5, added_on: 0 }),
        7: torrent("007", { hash: "7", state: "uploading", upspeed: 9000, added_on: 0 }),
        8: torrent("008", { hash: "8", state: "missingFiles", added_on: 0 }),
      }, { prefs: { save_path: "/1", bolttorrent_one_time_password: true, web_ui_username: "0" }, stored: { "bt-look": look }, phone });
      await p.settle();
      p.server.files = [{ index: 0, name: "1/2", size: 5, progress: 0.5, priority: 6, bolttorrent_check: "waiting" }, { index: 1, name: "3", size: 5, progress: 1, priority: 0 }];
      p.server.answers = {
        "torrents/properties": { save_path: "/1", total_size: 5e9, pieces_have: 1, pieces_num: 2, piece_size: 3, share_ratio: 1, seeds: 1, seeds_total: 2, peers: 3, peers_total: 4, comment: "5" },
        "torrents/trackers": [0, 1, 2, 3, 4].map((status) => ({ url: "1", tier: 0, status, num_seeds: 1, num_leeches: 1, msg: "" })),
        "sync/torrentPeers": { peers: { 1: { ip: "1", port: 2, client: "3", connection: "", progress: 1, dl_speed: 5, up_speed: 5 } } },
        "transfer/getSpeedLimits": { dl_limit: 1024 },
      };
      p.js(`{
        const mark = (v) => Array.isArray(v) ? v.map(mark) : "‹" + v + "›";
        learn("zz", "en-US", (table, k) => mark(WORDS[table][k][0]), FORMS.en);
      }
      lang = "zz"; layout(); S.server.connection_status = "firewalled"; S.server.dl_rate_limit = 5000`);
      // Not words, and the names the server gave (`page`).
      const names = ["BoltTorrent", "IP", "DHT:", "UPnP, NAT-PMP", "films", "tv", "a", "b", "c", "10.0.0.2:8080", "Esc", "Delete"];
      const looked = (where) => {
        // A date's own words come from the browser, in the language it is given.
        const texts = (e) => (e instanceof Text ? [e.text] : [e.attrs.placeholder, e.attrs.title, e.attrs["aria-label"], e.attrs["data-tip"], ...e.kids.flatMap(texts)]);
        for (const text of [p.body].flatMap(texts).filter(Boolean)) {
          seen += text.includes("‹");
          let rest = text;
          while (rest !== (rest = rest.replace(/‹[^‹›]*›/g, "")));
          if (/\p{L}/u.test(rest) && !names.includes(text) && !/^\w{3} \d+(, \d{2,4})?(, \d+:\d+.[AP]M)?$/.test(text)) past.add(`${look}${phone ? " phone" : ""}, ${where}: ${text}`);
        }
      };
      for (const tab of ["general", "trackers", "peers", "files"]) {
        p.js(`S.tab = "${tab}"`); p.choose("1"); await p.settle(); looked(tab);
      }
      for (const kind of ["zero", "none"]) { p.js(kind === "none" ? "S.query = '0000'; render(true)" : "S.all = []; render(true)"); looked(kind); p.js("S.query = ''; S.all = Object.values(S.torrents); render(true)"); }
      for (const f of functions) {
        for (const chosen of [["1"], ["1", "2"]]) {
          p.choose(...chosen);
          p.js(`{ const at = V.shell.querySelector("button"), many = chosen(); ({ renameFileDialog: () => renameFileDialog("1", "1/2"), moreMenu: () => moreMenu(at, many), speedMenu: () => speedMenu(at), labelMenu: () => labelMenu(at), sortMenu: () => sortMenu(at) }[${JSON.stringify(f)}] || (() => ${f}()))(); }`);
          await p.settle();
          const over = p.dialog() || p.menu();
          assert.ok(over, `${f} opens something`);
          looked(f);
          p.js("popped = null");
          for (const e of p.body.querySelectorAll("dialog, .pop")) e.remove();
        }
      }
      p.js("S.trouble = t('lost'); render(true)"); looked("trouble");
      p.js("S.trouble = ''; S.prefs = {}; S.server.bolt_startup = { step: 'loading', done: 1, total: 2, eta: 50, waiting_to_load: 1 }; render(true)"); looked("startup");
      for (const s of ["door()", "showTrouble(t('lost'))"]) { p.js(s); looked(s); }
    }
    assert.ok(seen > 800, "the strings are marked");
    assert.deepEqual([...past], []);
  },

  // A language with a file of languages/: the server has its words, and says which form a number takes.
  async "a language the page does not have comes from the server"() {
    const words = JSON.parse(asset("words.json"));
    const own = Object.fromEntries(Object.entries(words).map(([name, table]) => [name,
      Object.fromEntries(Object.entries(table).map(([k, [en]]) => [k, en]))]));
    Object.assign(own.T, { removeDots: "Törlés…", removeMany: "{torrents} törlése?" });
    own.COUNTS.torrents = ["torrent-egy", "torrent-sok"];
    const forms = Array.from({ length: 200 }, (_, n) => (n % 100 === 1 ? 0 : 1)).join("");
    const p = page(three(), { prefs: { locale: "hu" }, language: "hu-HU" });
    p.server.words = { lang: "hu", forms, words: own };
    await p.settle();
    assert.ok(p.button("Törlés…"), "its words");
    const ask = (n) => nb(p.js(`t("removeMany", { torrents: count("torrents", ${n}) })`));
    assert.deepEqual([1, 2, 301].map(ask), ["1 torrent-egy törlése?", "2 torrent-sok törlése?", "301 torrent-egy törlése?"]);
    // Nobody translated it: English, and the page works.
    const none = page(three(), { prefs: { locale: "xx" }, language: "xx" });
    await none.settle();
    assert.ok(none.button("Remove…"));
  },

  async "nothing happens to a torrent a filter hides"() {
    const p = page(three());
    await p.settle();
    p.choose("h1", "h2", "h3");
    p.js("S.query = 'two'; render(true)");
    await p.click("Remove…");
    const d = p.dialog();
    assert.match(d.textContent, /Remove from the list\?/);
    assert.match(d.textContent, /Two/);
    assert.doesNotMatch(d.textContent, /One|Other/);
    // the list may change while the question is there: what it named is what goes
    p.js("S.query = ''; render(true)");
    await p.submit(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/delete", { hashes: "h2", deleteFiles: "false" }]);
    p.js("S.query = 'one'; render(true)");
    // The others are still chosen, and hidden: nothing goes to them.
    p.server.torrents.h1.state = "uploading";
    await p.click("Pause");
    assert.deepEqual(p.calls.at(-1), ["torrents/stop", { hashes: "h1" }]);
    const before = p.calls.length;
    p.js("S.query = 'nobody'; render(true); removeDialog(); categoryDialog(); tagsDialog(); recheck(chosen()); searchDht(chosen()); toggle(chosen()); moreMenu(V.more, chosen())");
    await p.settle();
    await p.wait(300);
    assert.equal(p.calls.length, before);
    assert.equal(p.dialog(), null);
    for (const b of ["Pause", "Resume", "Remove…"]) assert.ok(p.button(b).disabled, b);
  },

  async "the question says how many and which"() {
    const many = Object.fromEntries([...Array(22)].map((_, i) => [`h${i}`, torrent(`Torrent ${i}`, { added_on: 100 - i })]));
    const p = page(many);
    await p.settle();
    p.choose(...Object.keys(many));
    await p.click("Remove…");
    assert.match(nb(p.dialog().textContent), /Remove 22 torrents\?Torrent 0Torrent 1Torrent 2Torrent 3Torrent 4and 17 more/);
    const ru = page(many, { prefs: { locale: "ru" } });
    await ru.settle();
    ru.choose(...Object.keys(many));
    await ru.click("Убрать…");
    assert.match(nb(ru.dialog().textContent), /Убрать 22 торрента\?/);
    for (const [n, word] of [[1, "торрент"], [3, "торрента"], [5, "торрентов"], [11, "торрентов"], [14, "торрентов"], [21, "торрент"], [112, "торрентов"]]) {
      assert.equal(nb(ru.js(`t("removeMany", { torrents: count("torrents", ${n}) })`)), `Убрать ${n} ${word}?`);
    }
    // With the files only when that was ticked, and the button says so.
    const box = ru.dialog().querySelector("input");
    box.checked = true;
    await fire(box, "change");
    assert.ok(ru.button("Удалить с файлами"));
    await ru.submit(ru.dialog());
    assert.equal(ru.calls.at(-1)[1].deleteFiles, "true");
  },

  // «Undo» puts back what the button did, to those it did it to.
  async "a pause is taken back at once"() {
    const p = page({ h1: torrent("Runs", { state: "uploading" }), h2: torrent("Stands", { state: "stoppedUP", stop_reason: "limit" }) });
    await p.settle();
    p.choose("h1", "h2");
    await p.click("Pause");
    assert.deepEqual(p.calls.at(-1), ["torrents/stop", { hashes: "h1" }]);
    await p.click("Undo");
    assert.deepEqual(p.calls.at(-1), ["torrents/start", { hashes: "h1" }], "the one that stood at its limit is left alone");
  },

  async "tags and category change only what was changed"() {
    const p = page(three());
    await p.settle();
    p.choose("h1", "h2", "h3");
    const open = async (f) => { p.js(`${f}()`); await p.settle(); return p.dialog(); }, done = async (d) => { await p.submit(d); await p.wait(300); };
    let d = await open("tagsDialog");
    const box = d.querySelector("input");
    assert.equal(box.value, "a", "what all three have");
    assert.match(d.textContent, /Some of them have other tags/);
    let before = p.calls.length;
    await done(d);
    assert.equal(p.calls.length, before, "Done without a change sends nothing");
    d = await open("tagsDialog");
    d.querySelector("input").value = "d, e , d";
    await done(d);
    const all = p.js("hashesOf(chosen())");
    assert.deepEqual(p.calls.slice(-2), [["torrents/addTags", { hashes: all, tags: "d,e" }], ["torrents/removeTags", { hashes: all, tags: "a" }]]);

    d = await open("categoryDialog");
    before = p.calls.length;
    assert.match(d.textContent, /Different: leave as they are/);
    await done(d);
    assert.equal(p.calls.length, before);
    d = await open("categoryDialog");
    const option = (text) => d.querySelectorAll("option").find((o) => o.textContent === text).value;
    d.querySelector("select").value = option("films");
    await done(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/setCategory", { hashes: all, category: "films" }]);
    // one torrent: its own category stands there, and "None" can be chosen
    p.choose("h2");
    d = await open("categoryDialog");
    const select = d.querySelector("select");
    assert.equal(select.value, option("tv"));
    select.value = option("None");
    await done(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/setCategory", { hashes: "h2", category: "" }]);
  },

  async "the folder is sent only when it is another one"() {
    const p = page(three());
    await p.settle();
    for (const [folder, sent] of [["D:\\Downloads", undefined], ["E:\\Films", "E:\\Films"], ["", undefined]]) {
      await p.click("Add torrent");
      const d = p.dialog();
      assert.ok(p.button("Download").disabled, "nothing to download yet");
      const links = d.querySelector("textarea");
      links.value = "magnet:?xt=urn:btih:aa";
      await fire(links, "input");
      await p.click("Change");
      d.querySelectorAll("input").find((i) => i.value === "D:\\Downloads").value = folder;
      await p.submit(d);
      const [call, data] = p.calls.filter(([c]) => c === "torrents/add").at(-1);
      assert.equal(call, "torrents/add");
      assert.equal(data.savepath, sent);
      assert.deepEqual([data.stopped, data.skip_checking, data.sequentialDownload], ["false", "false", "false"]);
      await p.wait(300);
    }
  },

  async "a dialog stays and tells why the server said no"() {
    const p = page(three());
    await p.settle();
    await p.click("Add torrent");
    const d = p.dialog(), links = d.querySelector("textarea");
    links.value = "nonsense";
    await fire(links, "input");
    p.server.status = { "torrents/add": 415 };
    await p.submit(d);
    await p.wait(300);
    assert.equal(p.dialog(), d);
    assert.match(d.querySelector(".fault").textContent, /Unauthorized/);
    assert.equal(links.value, "nonsense", "what was typed is still there");
    assert.ok(!p.button("Download").disabled);
  },

  async "every setting is saved by itself, with any ratio and without a limit"() {
    const p = page(three());
    await p.settle();
    const open = async () => { for (const d of p.body.querySelectorAll("dialog")) d.remove(); await p.click("Settings"); return p.dialog(); };
    const saved = () => JSON.parse(p.calls.filter(([c]) => c === "app/setPreferences").at(-1)[1].json);
    const box = (d, label) => d.querySelectorAll("input").find((i) => i.attrs["aria-label"] === label);
    const type = async (i, v) => { i.value = v; await fire(i, "change"); await p.settle(); };
    let d = await open(), active = box(d, "Downloads at once"), ratio = box(d, "Seed up to");
    assert.deepEqual([active.value, ratio.value], ["3", "1.25"]);
    await type(active, "5");
    assert.deepEqual(saved(), { max_active_downloads: 5 }, "nothing but what was changed");
    await type(ratio, "0,75");
    assert.deepEqual(saved(), { max_ratio_enabled: true, max_ratio: 0.75 });
    await type(ratio, "");
    assert.deepEqual(saved(), { max_ratio_enabled: false, max_ratio: -1 });
    await p.click("Undo");
    assert.deepEqual(saved(), { max_ratio_enabled: true, max_ratio: 0.75 });
    // What is no number, or too much of one, goes nowhere and says why.
    const before = p.calls.length;
    for (const [v, word] of [["", /Type a number/], ["many", /Type a number/], ["1.5", /Type a number/], ["0", /From 1 to 1000/]]) { await type(active, v); assert.equal(active.attrs["aria-invalid"], "true"); assert.match(d.textContent, word, v); }
    assert.equal(p.calls.length, before);
    p.server.prefs.max_active_downloads = -1;
    d = await open();
    active = box(d, "Downloads at once");
    assert.deepEqual([active.value, active.attrs.placeholder], ["", "∞"], "no limit");
    const dht = d.querySelectorAll('input[type="checkbox"]')[2];
    dht.checked = true;
    await fire(dht, "change");
    await p.settle();
    assert.deepEqual(saved(), { dht: true });
  },

  async "the name and the password of the page are set in its settings"() {
    const p = page(three(), { prefs: { bolttorrent_one_time_password: true } });
    await p.settle();
    await p.click("Set a password");
    const d = p.dialog(), forms = d.querySelectorAll("form"), pass = d.querySelector('input[type="password"]');
    assert.match(d.textContent, /made for this run only/);
    pass.value = "short";
    await fire(forms[1], "submit");
    assert.equal(p.calls.length, 0, "too short");
    pass.value = " my own pass ";
    await fire(forms[1], "submit");
    await p.settle();
    assert.deepEqual(JSON.parse(p.calls.at(-1)[1].json), { web_ui_password: " my own pass " }, "as it was typed, and nothing else");
    assert.ok(p.app.querySelector(".door form"), "everybody signs in again");

    const q = page(three());
    await q.settle();
    assert.equal(q.button("Set a password"), undefined);
    await q.click("Settings");
    assert.doesNotMatch(q.dialog().textContent, /made for this run only/);
    const f = q.dialog().querySelectorAll("form")[0], user = f.querySelector("input");
    await fire(f, "submit");
    assert.equal(q.calls.length, 0, "the same name");
    user.value = " seeder ";
    await fire(f, "submit");
    await q.settle();
    assert.deepEqual(JSON.parse(q.calls.at(-1)[1].json), { web_ui_username: "seeder" });
  },

  async "the page keeps the browser's language until one is chosen"() {
    for (const [prefs, stop] of [
      [{ locale: "en", bolttorrent_locale_chosen: false }, "Пауза"],
      [{ locale: "en", bolttorrent_locale_chosen: true }, "Pause"],
      [{ locale: "en" }, "Pause"],
    ]) {
      const p = page(three(), { prefs, language: "ru-RU" });
      await p.settle();
      assert.ok(p.button(stop), JSON.stringify(prefs));
    }
  },

  async "the page says that nobody answers, and goes on"() {
    const p = page({ h1: torrent("Runs", { state: "downloading", progress: 0.5, dlspeed: 5000 }) });
    await p.settle();
    const said = () => p.app.querySelector(".strips").textContent;
    assert.equal(said(), "");
    p.choose("h1");
    p.server.down = true;
    await p.tick();
    assert.match(said(), /^BoltTorrent doesn't answer/);
    assert.equal(p.rows().Runs.dlspeed, "—", "a speed from before would look like a live one");
    assert.ok(p.button("Add torrent").disabled && p.button("Pause").disabled);
    p.server.down = false;
    await p.click("Check now");
    assert.equal(said(), "");
    assert.equal(p.rows().Runs.dlspeed, "4.9 KB/s");
    // refused as another site's (a proxy that is not set up): its own words, not an empty list
    p.server.status.all = 401;
    await p.tick();
    assert.match(said(), /^BoltTorrent refused this page/);
    const q = page(three());
    q.server.status.all = 401;
    await q.settle();
    assert.match(q.app.textContent, /BoltTorrent refused this page/);
    q.server.status = {};
    await q.tick();
    assert.ok(q.app.querySelector(".status"), "and it begins once it is let in");
  },

  async "a check says how far it read, one waiting for it says no percent"() {
    const p = page({
      h1: torrent("Waits", { state: "checkingResumeData", progress: 0, bolttorrent_waits: "check" }),
      h2: torrent("Read", { state: "checkingDL", progress: 0.375 }),
      h3: torrent("Here", { state: "stalledDL", progress: 0.5, eta: 600 }),
      h4: torrent("Cut", { state: "stoppedDL", progress: 0, bolttorrent_check_paused: true }),
    }, { prefs: { locale: "ru" } });
    await p.settle();
    const told = (q, name) => { const r = q.rows()[name]; return [r.progress, r.state, r.eta]; };
    assert.deepEqual(told(p, "Waits"), ["—", "Ждёт проверки", "—"], "no time left while it waits");
    assert.deepEqual(told(p, "Read"), ["37,5 %", "Проверка", "—"]);
    const bar = (name) => p.body.querySelectorAll("tr").find((r) => r.of && r.of.name === name).querySelector(".line").className;
    assert.match(bar("Read"), /check/);
    assert.doesNotMatch(bar("Here"), /check/);
    assert.deepEqual(told(p, "Here"), ["50,0 %", "Ждёт пиров", "10 мин"]);
    // its check paused midway: no 0 %, it says so
    assert.deepEqual(told(p, "Cut"), ["—", "Проверка на паузе", "—"]);
    // one that downloads what is missing while the rest waits for its check says both, and what
    // is here for sure (issue #32)
    const part = { progress: 0.2, eta: 600, bolttorrent_unchecked: 5 * 1024 * 1024 };
    const q = page({
      h1: torrent("Waits", { state: "downloading", ...part }),
      h2: torrent("Read", { state: "stalledDL", ...part, bolttorrent_unchecked_progress: 0.341 }),
      h3: torrent("Only", { state: "checkingDL", ...part, bolttorrent_unchecked_progress: 0.341 }),
      h4: torrent("Last", { state: "checkingResumeData", ...part, bolttorrent_waits: "check" }),
      h5: torrent("Stands", { state: "stoppedDL", ...part }),
    }, { prefs: { locale: "ru" } });
    await q.settle();
    const both = (name) => told(q, name).slice(0, 2);
    assert.deepEqual(both("Waits"), ["20,0 %", "Качается, 5,0 МБ ждут проверки"]);
    assert.deepEqual(both("Read"), ["20,0 %", "Ждёт пиров, проверка файлов 34 %"]);
    assert.deepEqual(both("Only"), ["20,0 %", "Проверка 34 %"]);
    assert.deepEqual(both("Last"), ["20,0 %", "Ждёт проверки"]);
    assert.deepEqual(both("Stands"), ["20,0 %", "Остановлен, 5,0 МБ ещё не проверено"]);
    // Tablo's rows and a phone's say it too.
    for (const more of [{}, { phone: true }]) {
      const w = page({ h1: torrent("Waits", { state: "downloading", ...part }), h2: torrent("Cut", { state: "stoppedDL", progress: 0, bolttorrent_check_paused: true }) }, { prefs: { locale: "ru" }, stored: { "bt-look": "tablo" }, ...more });
      await w.settle();
      const row = (name) => nb(w.body.querySelectorAll(".row").find((r) => r.of.name === name).textContent);
      assert.match(row("Waits"), /Качается, 5,0 МБ ждут проверки/);
      assert.match(row("Cut"), /Проверка на паузе—/);
    }
    // the side's «Checking» holds both
    assert.equal(p.side()["Проверяются"], "2");
    // the files of one being checked say where the check is with each
    p.server.files = [
      { index: 0, name: "a.mkv", size: 10, progress: 0.93, priority: 1, bolttorrent_check: "checked" },
      { index: 1, name: "b.mkv", size: 10, progress: 0.2, priority: 1, bolttorrent_check: "checking" },
      { index: 2, name: "c.mkv", size: 10, progress: 0, priority: 1, bolttorrent_check: "waiting" },
      { index: 3, name: "d.mkv", size: 10, progress: 0, priority: 1, bolttorrent_check: "unreadable" },
      { index: 4, name: "e.mkv", size: 10, progress: 1, priority: 1 },
    ];
    p.js("S.tab = 'files'");
    p.choose("h2");
    await p.settle();
    const shares = p.body.querySelectorAll(".sheet1 tr").slice(1).map((r) => nb(r.children[1].textContent));
    assert.deepEqual(shares, ["93 %", "проверяется", "ждёт", "не читается", "100 %"]);
  },

  // Issue #39: a stopped torrent says why it is (`stop_reason`), and its hint the whole of it; a
  // limit's hint has the numbers. «Завершены» is the filter's word for what is downloaded.
  async "a stopped torrent says why"() {
    const stopped = (reason, more) => torrent(reason, { state: "stoppedUP", stop_reason: reason, ...more });
    const limits = { max_ratio: -1, max_seeding_time: -1, max_inactive_seeding_time: -1, ratio: 0.5, seeding_time: 10 };
    const list = (locale) => page({
      h1: stopped("limit", { ...limits, ratio: 3, max_ratio: 3, ratio_limit: -2, category: "films", seeding_time: 604800, max_seeding_time: 10080 }),
      h2: stopped("user"), h3: stopped("pause_all"), h4: stopped("session"),
      h5: stopped("low_disk", { state: "stoppedDL", progress: 0.5 }),
      h6: stopped("partial_files", { state: "stoppedDL", progress: 0.5 }),
      h7: torrent("idle", { ...limits, state: "stoppedUP", stop_reason: "limit", max_inactive_seeding_time: 120 }),
      h8: torrent("raised", { ...limits, state: "stoppedUP", stop_reason: "limit", max_ratio: 9 }),
      h9: torrent("older", { state: "stoppedUP" }),
    }, { prefs: { locale } });
    const read = async (locale) => {
      const p = list(locale);
      await p.settle();
      p.js("S.categories.films = { ratio_limit: 3, seeding_time_limit: -2 }; render(true)");
      const rows = p.body.querySelectorAll("tr").filter((r) => r.of);
      return { p, said: Object.fromEntries(rows.map((r) => [r.of.name, [r.p.word.textContent, r.p.word.attrs.title]])) };
    };
    const { said: en } = await read("en");
    assert.deepEqual(en.limit, ["Limit reached", "Ratio 3.00 of 3.00 (from the category “films”), seeded 7d 0h of 7d 0h"]);
    assert.deepEqual(en.idle, ["Limit reached", "Nothing sent for 2h 0m"]);
    assert.deepEqual(en.raised, ["Limit reached", "The limit it stopped at has changed since"]);
    assert.deepEqual(en.older, ["Stopped", "Stopped"]);
    const { p, said: ru } = await read("ru");
    assert.deepEqual(ru.limit, ["Предел достигнут", "Рейтинг 3,00 из 3,00 (из категории «films»), раздавался 7 д 0 ч из 7 д 0 ч"]);
    for (const said of [en, ru]) {
      const words = ["limit", "user", "pause_all", "session", "low_disk", "partial_files", "older"].map((k) => said[k][0]);
      assert.equal(new Set(words).size, words.length, words.join("|"));
      assert.ok(!words.some((w) => /Completed|Завершён|Готов/.test(w)));
    }
    const side = p.side();
    assert.deepEqual([side["Завершены"], side["Остановлены"]], ["7", "9"]);
  },

  async "a late answer does not wipe the sign-in form"() {
    const p = page(three());
    await p.settle();
    p.choose("h1");
    await p.settle();
    await p.click("Sign out");
    const form = p.app.querySelector(".door form");
    form.querySelectorAll("input")[1].value = "half a passw";
    p.server.status = { "torrents/properties": 403, "sync/maindata": 403 };
    p.js("tick()");
    await p.settle();
    await p.tick();
    assert.equal(p.app.querySelector(".door form"), form);
    assert.equal(form.querySelectorAll("input")[1].value, "half a passw");
    // Nothing is asked of a box that is empty, and a wrong password says so until the next letter.
    const box = form.querySelectorAll("input")[1], say = () => form.querySelector(".say").textContent, asked = () => p.calls.filter(([c]) => c === "auth/login").length;
    box.value = "";
    await fire(form, "submit");
    assert.deepEqual([say(), asked()], ["Type the password", 0]);
    await fire(box, "input");
    assert.equal(say(), "");
    p.server.status = { "auth/login": 403 };
    box.value = "x";
    await fire(form, "submit");
    assert.match(say(), /this address is banned/);
    p.server.status = {};
    await fire(form, "submit");
    await p.settle();
    assert.ok(p.app.querySelector(".table"), "and in");
  },

  async "a long start shows its step and how far it got, then goes"() {
    const p = page(three());
    await p.settle();
    const part = () => { const s = p.app.querySelector(".startup"); return s && [s.querySelector("b").textContent, s.querySelector(".t2").textContent, s.querySelector(".line")]; };
    p.js(`S.server.bolt_startup = { step: "loading", done: 1250, total: 5000, progress: 0.25, eta: 900,
      current: "Ubuntu", waiting_to_load: 3750, waiting_for_check: 0, checking: 0, ready: 1100, seeding: 136 };
      render()`);
    let [text, more, line] = part();
    assert.equal(text, "Loading torrents 1250 / 5000 · 25%");
    assert.equal(more, "15m left · now: Ubuntu · waiting to load 3750 · ready 1100 · seeding 136");
    assert.equal(line.firstChild.attrs.style, "--v:25.0");
    p.js(`S.server.bolt_startup = { step: "opening", done: 0, total: 5000, progress: 0 }; render()`);
    [text, more, line] = part();
    assert.deepEqual([text, more, line.hidden], ["Opening the network…", "", true]);
    p.js("S.server.bolt_startup = null; render()");
    assert.equal(part(), null);
    assert.doesNotMatch(p.body.textContent, /null|undefined|NaN/);
  },

  // Issue #24: «Ждёт загрузки» and «Загружаем торренты» read as downloading; a torrent not opened
  // or checked in this run is not «Завершены»; an unfinished one not opened yet has no 0 %.
  async "a start opens torrents, and those not looked at yet are not completed"() {
    const p = page({
      h1: torrent("Opened", { state: "stalledUP", progress: 1 }),
      h2: torrent("Done, not open", { state: "checkingResumeData", progress: 1, bolttorrent_waits: "load" }),
      h3: torrent("Half, not open", { state: "checkingResumeData", progress: 0, bolttorrent_waits: "load" }),
      h4: torrent("Checked now", { state: "checkingUP", progress: 0.4 }),
    }, { prefs: { locale: "ru" } });
    await p.settle();
    const cells = (name) => { const r = p.rows()[name]; return [r.progress, r.state]; };
    assert.deepEqual(cells("Done, not open"), ["100 %", "Ещё не открыт"]);
    assert.deepEqual(cells("Half, not open"), ["—", "Ещё не открыт"]);
    const state = cells("Half, not open")[1], side = p.side();
    assert.deepEqual([side["Завершены"], side["Проверяются"]], ["1", "3"]);
    p.js("S.filter = 'completed'; render(true)");
    assert.deepEqual(Object.keys(p.rows()), ["Opened"]);
    p.js(`S.server.bolt_startup = { step: "loading", done: 65, total: 3164, progress: 0.02, waiting_to_load: 3099 };
      render()`);
    const strip = p.app.querySelector(".startup"), text = strip.querySelector("b").textContent, more = strip.querySelector(".t2").textContent;
    assert.equal(text, "Открываем торренты 65 / 3164 · 2%");
    assert.equal(more, "ещё не открыты 3099");
    for (const words of [text, more, state]) assert.doesNotMatch(words, /загру/i);
  },

  // The rows are the same elements from one answer to the next: a hover, a focus and text being selected outlive it.
  async "new numbers are written where they stand"() {
    const p = page({ h1: torrent("Runs", { state: "downloading", progress: 0.5, dlspeed: 5000 }), h2: torrent("Other") });
    await p.settle();
    p.choose("h1");
    await p.settle();
    const row = () => p.body.querySelectorAll("tr").find((r) => r.of && r.of.name === "Runs"), was = row(), pane = p.body.querySelector(".facts"), said = p.rows().Runs;
    p.server.torrents.h1.dlspeed = 9000; p.server.torrents.h1.progress = 0.6;
    await p.tick();
    assert.equal(row(), was);
    assert.equal(p.body.querySelector(".facts"), pane);
    assert.notDeepEqual(p.rows().Runs, said);
    // One that is gone leaves the list, the choice and the pane.
    delete p.server.torrents.h1;
    await p.tick();
    assert.deepEqual(Object.keys(p.rows()), ["Other"]);
    assert.equal(p.js("S.sel.size"), 0);
    assert.equal(p.app.querySelector(".body.open"), null);
  },

  // The look is this browser's; its colours are those chosen in the program's window.
  async "the page takes the window's themes"() {
    const look = { classic_dark: "fjord", tablo_dark: "graphite", tablo_light: "chalk", tablo_accent: "#e4f21a" };
    const at = async (more) => { const p = page(three(), { look, ...more }); await p.settle(); return p; }, of = (p) => [p.html.attrs["data-look"], p.html.attrs["data-palette"], p.html.style["--accent"], p.html.style["--accent-ink"]];
    const p = await at({});
    assert.deepEqual(of(p), ["classic", "fjord", undefined, undefined], "Classic is the first");
    await p.click("Tablo");
    assert.deepEqual(of(p).slice(0, 3), ["tablo", "graphite", "#e4f21a"]);
    assert.equal(p.stored.get("bt-look"), "tablo");
    // Lemon does not read on a light ground: it goes on a dark button, as in the window.
    assert.deepEqual(of(await at({ light: true, stored: { "bt-look": "tablo" } })), ["tablo", "chalk", "#161a22", "#e4f21a"]);
    assert.deepEqual(of(await at({ look: { tablo_dark: "no such" }, stored: { "bt-look": "tablo" } })), ["tablo", "night", undefined, undefined]);
  },
};

(async () => {
  let failed = 0;
  for (const [name, check] of Object.entries(checks)) {
    try {
      await check();
      console.log(`ok: ${name}`);
    } catch (e) {
      failed += 1;
      console.log(`FAILED: ${name}\n${e.stack}`);
    }
  }
  process.exit(failed ? 1 : 0);
})();
