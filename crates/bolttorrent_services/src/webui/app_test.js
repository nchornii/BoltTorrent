// Checks of the built-in page (assets/app.js) over a tiny made-up DOM and server: run by the
// test `the_built_in_page_does_what_it_shows` when Node is installed, or by hand with
// `node app_test.js`.
"use strict";

const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// ---- a DOM with just what the page uses -------------------------------------------------------

class Node {}
class Text extends Node {
  constructor(text) { super(); this.text = String(text); }
  get textContent() { return this.text; }
}
class Element extends Node {
  constructor(tag) {
    super();
    Object.assign(this, { tag, attrs: {}, kids: [], on: {}, className: "", value: "", checked: false, disabled: false, files: [], parent: null });
  }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  addEventListener(k, f) { (this.on[k] ||= []).push(f); }
  removeEventListener() {}
  append(...kids) {
    for (const k of kids) {
      const n = k instanceof Node ? k : new Text(k);
      n.parent = this;
      this.kids.push(n);
      // a <select> has the value of its first option until another is chosen
      if (this.tag === "select" && this.kids.length === 1) this.value = n.value;
    }
  }
  replaceChildren(...kids) { this.kids = []; this.append(...kids); }
  remove() { if (this.parent) this.parent.kids = this.parent.kids.filter((k) => k !== this); }
  focus() {}
  get textContent() { return this.kids.map((k) => k.textContent).join(""); }
  set textContent(t) { this.kids = [new Text(t)]; }
  all() { return this.kids.flatMap((k) => (k instanceof Element ? [k, ...k.all()] : [])); }
  is(selector) {
    const [tag, cls] = selector.trim().split(".");
    return (!tag || tag === this.tag) && (!cls || this.className.split(" ").includes(cls));
  }
  find(selector) { return this.all().filter((e) => selector.split(",").some((s) => e.is(s))); }
  querySelector(selector) { return this.find(selector)[0] || null; }
}

// ---- a page with a server behind it -------------------------------------------------------------

function page(torrents, opts) {
  const app = new Element("div");
  const body = new Element("body");
  body.append(app);
  const calls = [];
  const timers = new Map();
  let timer = 0;
  const server = {
    status: {}, down: false,
    prefs: { locale: "en", save_path: "D:\\Downloads", max_active_downloads: 3, max_ratio_enabled: true, max_ratio: 1.25, ...(opts || {}).prefs },
    torrents,
  };
  const answer = (url) => {
    const name = url.replace("api/v2/", "").split("?")[0];
    if (server.status[name] || server.status.all) return [server.status[name] || server.status.all, "Unauthorized"];
    if (server.answers && server.answers[name]) return [200, server.answers[name]];
    if (name === "app/version") return [200, "v5"];
    if (name === "app/preferences") return [200, server.prefs];
    if (name === "sync/maindata") {
      return [200, { rid: 1, full_update: true, torrents: server.torrents, categories: { films: {}, tv: {} }, tags: ["a", "b", "c"], server_state: {} }];
    }
    if (name === "torrents/properties") return [200, {}];
    if (name === "torrents/files") return [200, server.files || []];
    return [200, "Ok."];
  };
  const context = vm.createContext({
    Node, FormData, URLSearchParams, console, TypeError,
    navigator: { language: (opts || {}).language || "en-US" },
    document: {
      body, documentElement: {}, getElementById: () => app,
      createElement: (tag) => new Element(tag), createTextNode: (t) => new Text(t),
      addEventListener: () => {}, removeEventListener: () => {},
    },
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
  vm.runInContext(fs.readFileSync(path.join(__dirname, "assets", "app.js"), "utf8"), context);
  const settle = () => new Promise((done) => { setImmediate(() => setImmediate(() => setImmediate(done))); });
  return {
    app, body, calls, server, settle,
    js: (code) => vm.runInContext(code, context),
    button: (label) => body.find("button").filter((b) => b.textContent === label).at(-1),
    async click(label) { for (const f of this.button(label).on.click) f({}); await settle(); },
    dialog: () => body.querySelector("form.dialog"),
    async submit(form) {
      for (const f of form.on.submit) await f({ preventDefault() {} });
      await settle();
    },
    async tick() {
      const due = [...timers];
      timers.clear();
      for (const [, t] of due) t.f();
      await settle();
    },
  };
}

const torrent = (name, more) => ({ name, state: "stalledUP", progress: 1, size: 1, tags: "", category: "", added_on: 1, ...more });
const three = () => ({ h1: torrent("One", { tags: "a, b" }), h2: torrent("Two", { tags: "a, c", category: "tv" }), h3: torrent("Other", { tags: "a" }) });

const TABLES = "[T, STATES, WAITS, STARTUP]";

const checks = {
  // Issue #23: the page in every language it has.
  async "every string is in every language"() {
    const p = page({});
    await p.settle();
    // of each table: { en: { name: what it is }, ru: … }
    const what = "(v) => typeof v === 'function' ? `a function of ${v.length}` : Array.isArray(v) ? `${v.filter(Boolean).length} words` : v.trim() ? 'a string' : 'nothing'";
    const tables = p.js(`${TABLES}.map((x) => Object.fromEntries(Object.entries(x).map(([l, words]) =>
      [l, Object.fromEntries(Object.entries(words).map(([k, v]) => [k, (${what})(v)]))])))`);
    const languages = Object.keys(tables[0]);
    assert.ok(languages.includes("en") && languages.length > 1);
    for (const table of tables) {
      assert.deepEqual(Object.keys(table), languages, "a table without one of the languages");
      for (const l of languages) assert.deepEqual(table[l], table.en, `${l} against en`);
    }
    const source = fs.readFileSync(path.join(__dirname, "assets", "app.js"), "utf8");
    const asked = [...source.matchAll(/\bt\("(\w+)"\)/g)].map((m) => m[1]);
    for (const k of new Set(asked)) assert.ok(k in tables[0].en, `t("${k}") has no words`);
    assert.doesNotMatch(source, /\blang ===/, "words chosen past the tables");
  },

  // The whole page in a made-up language, every string of it in ‹marks›: words without them are
  // written in the code, and stay English in every language.
  async "nothing is said past the tables"() {
    // Names without a letter: what has letters is the page's.
    const p = page({
      1: torrent("001", { hash: "1", size: 3e9, dlspeed: 5000, progress: 0.5, state: "downloading", eta: 100000, tags: "7", category: "8", bolttorrent_kind: "air", added_on: 0 }),
      2: torrent("002", { hash: "2", state: "checkingResumeData", bolttorrent_waits: "load", tags: "7, 9", added_on: 0 }),
      3: torrent("003", { hash: "3", state: "downloading", progress: 0.5, eta: 300, added_on: 0 }),
    }, { prefs: { save_path: "/1" } });
    await p.settle();
    p.server.files = [{ index: 0, name: "1/2", size: 5, progress: 0.5, priority: 1, bolttorrent_check: "waiting" }, { index: 1, name: "3", size: 5, progress: 1, priority: 1 }];
    p.server.answers = {
      "torrents/properties": { save_path: "/1", total_size: 5e9, pieces_have: 1, pieces_num: 2, piece_size: 3, share_ratio: 1, seeds: 1, seeds_total: 2, peers: 3, peers_total: 4 },
      "torrents/trackers": [{ url: "1", tier: 0, status: 2, num_seeds: 1, num_leeches: 1, msg: "" }],
      "sync/torrentPeers": { peers: { 1: { ip: "1", port: 2, client: "3", connection: "", progress: 1, dl_speed: 5, up_speed: 5 } } },
      "transfer/getSpeedLimits": {},
    };
    p.js(`for (const table of ${TABLES}) {
      const mark = (v) => Array.isArray(v) ? v.map(mark) : typeof v === "function" ? (...a) => mark(v(...a)) : "‹" + v + "›";
      table.zz = Object.fromEntries(Object.entries(table.en).map(([k, v]) => [k, k === "locale" ? v : mark(v)]));
    }
    lang = "zz"; layout(); S.server.bolt_startup = { step: "loading", done: 1, total: 2, eta: 50, waiting_to_load: 1 }`);
    // The last ones are the server's categories and tags (`page`).
    const names = ["BoltTorrent", "IP", "magnet:?xt=…\nhttps://…/file.torrent", "films", "tv", "a", "b", "c"];
    const past = new Set();
    let seen = 0;
    const look = (where) => {
      const texts = (e) => e instanceof Text ? [e.text]
        : [e.attrs.placeholder, e.attrs.title, e.attrs["aria-label"], ...e.kids.flatMap(texts)];
      for (const text of [p.app, p.body].flatMap(texts).filter(Boolean)) {
        seen += text.includes("‹");
        let rest = text;
        while (rest !== (rest = rest.replace(/‹[^‹›]*›/g, "")));
        if (/\p{L}/u.test(rest) && !names.includes(text)) past.add(`${where}: ${text}`);
      }
    };
    for (const tab of ["general", "trackers", "peers", "files"]) {
      p.js(`S.tab = "${tab}"; S.selected = new Set(["1"]); render(); renderDetails()`);
      await p.settle();
      look(tab);
    }
    const source = fs.readFileSync(path.join(__dirname, "assets", "app.js"), "utf8");
    const dialogs = [...source.matchAll(/function (\w+Dialog)\(/g)].map((m) => m[1]);
    assert.ok(dialogs.length > 8, "the dialogs are found by their names");
    for (const d of dialogs) {
      for (const chosen of [["1"], ["1", "2"]]) {
        p.js(`S.selected = new Set(${JSON.stringify(chosen)}); render(); ${d}("1", "1/2")`);
        await p.settle();
        assert.ok(p.dialog(), `${d} opens a dialog`);
        look(d);
        p.dialog().parent.remove();
      }
    }
    for (const s of ["showLogin()", "showTrouble(t('lost'))"]) {
      p.js(s);
      look(s);
    }
    assert.ok(seen > 200, "the strings are marked");
    assert.deepEqual([...past], []);
  },

  async "nothing happens to a torrent a filter hides"() {
    const p = page(three());
    await p.settle();
    p.js("S.selected = new Set(Object.keys(S.torrents)); S.query = 'two'; render()");
    await p.click("Remove");
    const d = p.dialog();
    assert.match(d.textContent, /Remove this torrent\?/);
    assert.match(d.textContent, /Two/);
    assert.doesNotMatch(d.textContent, /One|Other/);
    // the list may change while the question is there: what it named is what goes
    p.js("S.query = ''; render()");
    await p.submit(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/delete", { hashes: "h2", deleteFiles: "false" }]);
    assert.deepEqual(p.js("[...S.selected].sort().join()"), "h1,h3");
    p.js("S.query = 'one'; render()");
    await p.click("Stop");
    assert.deepEqual(p.calls.at(-1), ["torrents/stop", { hashes: "h1" }]);
    const before = p.calls.length;
    p.js("S.query = 'nobody'; render()");
    for (const b of ["Stop", "Remove", "Category…", "Tags…"]) await p.click(b);
    assert.equal(p.calls.length, before);
    assert.equal(p.dialog(), null);
  },

  async "the question says how many and which"() {
    const many = Object.fromEntries([...Array(22)].map((_, i) => [`h${i}`, torrent(`Torrent ${i}`, { added_on: 100 - i })]));
    const p = page(many);
    await p.settle();
    p.js("S.selected = new Set(Object.keys(S.torrents)); render()");
    await p.click("Remove");
    assert.match(p.dialog().textContent, /Remove 22 torrents\?Torrent 0Torrent 1Torrent 2Torrent 3Torrent 4and 17 more/);
    const ru = page(many, { prefs: { locale: "ru" } });
    await ru.settle();
    ru.js("S.selected = new Set(Object.keys(S.torrents)); render()");
    await ru.click("Убрать");
    assert.match(ru.dialog().textContent, /Убрать 22 торрента\?/);
    for (const [n, word] of [[1, "торрент"], [3, "торрента"], [5, "торрентов"], [11, "торрентов"], [14, "торрентов"], [21, "торрент"], [112, "торрентов"]]) {
      assert.equal(ru.js(`T.ru.removeMany(${n})`), `Убрать ${n} ${word}?`);
    }
  },

  async "tags and category change only what was changed"() {
    const p = page(three());
    await p.settle();
    p.js("S.selected = new Set(Object.keys(S.torrents)); render()");
    await p.click("Tags…");
    let d = p.dialog();
    const box = d.querySelector("input");
    assert.equal(box.value, "a", "what all three have");
    assert.match(d.textContent, /Some of them have other tags/);
    let before = p.calls.length;
    await p.submit(d);
    assert.equal(p.calls.length, before, "OK without a change sends nothing");
    await p.click("Tags…");
    d = p.dialog();
    d.querySelector("input").value = "d, e , d";
    await p.submit(d);
    const all = p.js("chosen().map((x) => x.hash).join('|')");
    assert.deepEqual(p.calls.slice(-2), [["torrents/addTags", { hashes: all, tags: "d,e" }], ["torrents/removeTags", { hashes: all, tags: "a" }]]);

    await p.click("Category…");
    d = p.dialog();
    before = p.calls.length;
    assert.match(d.textContent, /Different: leave as they are/);
    await p.submit(d);
    assert.equal(p.calls.length, before);
    await p.click("Category…");
    d = p.dialog();
    const films = d.find("option").find((o) => o.textContent === "films");
    d.querySelector("select").value = films.value;
    await p.submit(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/setCategory", { hashes: all, category: "films" }]);
    // one torrent: its own category stands there, and "None" can be chosen
    p.js("S.selected = new Set(['h2']); render()");
    await p.click("Category…");
    d = p.dialog();
    const select = d.querySelector("select");
    assert.equal(d.find("option").find((o) => o.value === select.value).textContent, "tv");
    select.value = d.find("option").find((o) => o.textContent === "None").value;
    await p.submit(d);
    assert.deepEqual(p.calls.at(-1), ["torrents/setCategory", { hashes: "h2", category: "" }]);
  },

  async "the folder is sent only when it is another one"() {
    const p = page(three());
    await p.settle();
    for (const [folder, sent] of [["D:\\Downloads", undefined], ["E:\\Films", "E:\\Films"], ["", undefined]]) {
      await p.click("Add");
      const d = p.dialog();
      d.querySelector("textarea").value = "magnet:?xt=urn:btih:aa";
      d.find("input").find((i) => i.value === "D:\\Downloads").value = folder;
      await p.submit(d);
      const [call, data] = p.calls.at(-1);
      assert.equal(call, "torrents/add");
      assert.equal(data.savepath, sent);
    }
  },

  async "settings can be saved with any ratio and without a limit"() {
    const p = page(three());
    await p.settle();
    await p.click("Settings");
    let d = p.dialog();
    const numbers = () => d.find("input").filter((i) => i.attrs.type === "number");
    let [active, ratio] = numbers();
    assert.deepEqual([active.value, active.attrs.min, active.attrs.required], ["3", "1", ""]);
    assert.deepEqual([ratio.value, ratio.attrs.step], ["1.25", "any"]);
    active.value = "5";
    await p.submit(d);
    let json = JSON.parse(p.calls.at(-1)[1].json);
    assert.deepEqual([json.max_active_downloads, json.max_ratio], [5, 1.25]);
    p.server.prefs.max_active_downloads = -1;
    await p.click("Settings");
    d = p.dialog();
    [active] = numbers();
    assert.deepEqual([active.value, active.attrs.required], ["", undefined]);
    await p.submit(d);
    json = JSON.parse(p.calls.at(-1)[1].json);
    assert.equal("max_active_downloads" in json, false);
  },

  async "the page says that nobody answers, and goes on"() {
    const p = page(three());
    await p.settle();
    const status = () => p.app.querySelector("footer.status").textContent;
    assert.match(status(), /DHT nodes/);
    p.server.down = true;
    await p.tick();
    assert.match(status(), /^BoltTorrent doesn't answer/);
    p.server.down = false;
    await p.tick();
    assert.match(status(), /DHT nodes/);
    // refused as another site's (a proxy that is not set up): its own words, not an empty list
    p.server.status.all = 401;
    await p.tick();
    assert.match(status(), /^BoltTorrent refused this page/);
    const q = page(three());
    q.server.status.all = 401;
    await q.settle();
    assert.match(q.app.textContent, /BoltTorrent refused this page/);
    q.server.status = {};
    await q.tick();
    assert.ok(q.app.querySelector("footer.status"), "and it begins once it is let in");
  },

  async "a check says how far it read, one waiting for it says no percent"() {
    const p = page({
      h1: torrent("Waits", { state: "checkingResumeData", progress: 0, eta: 8640000, bolttorrent_waits: "check" }),
      h2: torrent("Read", { state: "checkingDL", progress: 0.375, eta: 8640000 }),
      h3: torrent("Here", { state: "stalledDL", progress: 0.5, eta: 600 }),
      h4: torrent("Cut", { state: "stoppedDL", progress: 0, eta: 8640000, bolttorrent_check_paused: true }),
    }, { prefs: { locale: "ru" } });
    await p.settle();
    const row = (name) => p.app.find("tr").find((r) => r.kids[0] && r.kids[0].textContent === name);
    const cells = (name) => row(name).kids.map((c) => c.textContent);
    assert.deepEqual(cells("Waits").slice(2, 4), ["—", "Ждёт проверки"]);
    assert.equal(cells("Waits")[6], "", "no time left while it waits");
    assert.deepEqual(cells("Read").slice(2, 4), [" 37,5 %", "Проверка"]);
    assert.ok(row("Read").find("span.bar")[0].className.includes("check"));
    assert.equal(cells("Read")[6], "");
    assert.deepEqual([cells("Here")[2], cells("Here")[6]], [" 50,0 %", "10 мин"]);
    // its check paused midway: no 0 %, it says so
    assert.deepEqual(cells("Cut").slice(2, 4), ["—", "Проверка на паузе"]);
    assert.equal(cells("Cut")[6], "");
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
    const told = (name) => q.app.find("tr").find((r) => r.kids[0] && r.kids[0].textContent === name)
      .kids.slice(2, 4).map((c) => c.textContent);
    assert.deepEqual(told("Waits"), [" 20,0 %", "Загружается, 5,0 МБ ждут проверки"]);
    assert.deepEqual(told("Read"), [" 20,0 %", "Ждёт пиров, проверка файлов 34 %"]);
    assert.deepEqual(told("Only"), [" 20,0 %", "Проверка 34 %"]);
    assert.deepEqual(told("Last"), [" 20,0 %", "Ждёт проверки"]);
    assert.deepEqual(told("Stands"), [" 20,0 %", "Остановлен, 5,0 МБ ещё не проверено"]);
    // the side's «Checking» holds both
    const side = p.app.find("div.item").map((i) => i.textContent);
    assert.ok(side.includes("Проверяются2"), side.join("|"));
    // the files of one being checked say where the check is with each
    p.server.files = [
      { index: 0, name: "a.mkv", size: 10, progress: 0.93, priority: 1, bolttorrent_check: "checked" },
      { index: 1, name: "b.mkv", size: 10, progress: 0.2, priority: 1, bolttorrent_check: "checking" },
      { index: 2, name: "c.mkv", size: 10, progress: 0, priority: 1, bolttorrent_check: "waiting" },
      { index: 3, name: "d.mkv", size: 10, progress: 0, priority: 1, bolttorrent_check: "unreadable" },
      { index: 4, name: "e.mkv", size: 10, progress: 1, priority: 1 },
    ];
    p.js("S.selected = new Set(['h2']); S.tab = 'files'; renderDetails()");
    await p.settle();
    const shares = p.app.querySelector("section.details").find("tr").slice(1).map((r) => r.kids[2].textContent);
    assert.deepEqual(shares, ["93,0 %", "проверяется", "ждёт", "не читается", "100,0 %"]);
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
      p.js("S.categories.films = { ratio_limit: 3, seeding_time_limit: -2 }; render()");
      const rows = p.app.find("tr").slice(1);
      const states = rows.map((r) => [r.kids[0].textContent, r.kids[3].kids[0]]);
      return { p, said: Object.fromEntries(states.map(([name, e]) => [name, [e.textContent, e.attrs.title]])) };
    };
    const { said: en } = await read("en");
    assert.deepEqual(en.limit, ["Limit reached", "Ratio 3.00 of 3.00 (from the category “films”), seeded 7d 0h of 7d 0h"]);
    assert.deepEqual(en.idle, ["Limit reached", "Nothing sent for 2h 0m"]);
    assert.deepEqual(en.raised, ["Limit reached", "The limit it stopped at has changed since"]);
    assert.deepEqual(en.older, ["Stopped", ""]);
    const { p, said: ru } = await read("ru");
    assert.deepEqual(ru.limit, ["Лимит достигнут", "Рейтинг 3,00 из 3,00 (из категории «films»), раздавался 7 д 0 ч из 7 д 0 ч"]);
    for (const said of [en, ru]) {
      const words = ["limit", "user", "pause_all", "session", "low_disk", "partial_files", "older"].map((k) => said[k][0]);
      assert.equal(new Set(words).size, words.length, words.join("|"));
      assert.ok(!words.some((w) => /Completed|Завершён|Готов/.test(w)));
    }
    const side = p.app.find("div.item").map((i) => i.textContent);
    assert.ok(side.includes("Завершены7") && side.includes("Остановлены9"), side.join("|"));
  },

  async "a late answer does not wipe the sign-in form"() {
    const p = page(three());
    await p.settle();
    p.js("S.selected = new Set(['h1']); renderDetails()");
    await p.settle();
    await p.click("Sign out");
    const form = p.app.querySelector("form.login");
    form.find("input")[1].value = "half a passw";
    p.server.status = { "torrents/properties": 403, "sync/maindata": 403 };
    p.js("renderDetails(); tick()");
    await p.settle();
    await p.tick();
    assert.equal(p.app.querySelector("form.login"), form);
    assert.equal(form.find("input")[1].value, "half a passw");
  },
  async "a long start shows its step and how far it got, then goes"() {
    const p = page(three());
    await p.settle();
    p.js(`S.server.bolt_startup = { step: "loading", done: 1250, total: 5000, progress: 0.25, eta: 900,
      current: "Ubuntu", waiting_to_load: 3750, waiting_for_check: 0, checking: 0, ready: 1100, seeding: 136 };
      render()`);
    const part = p.app.querySelector("span.startup");
    assert.equal(part.textContent, "Loading torrents 1250 / 5000 · 25%");
    assert.equal(part.attrs.title, "15m left\nnow: Ubuntu\nwaiting to load 3750 · ready 1100 · seeding 136");
    assert.equal(part.querySelector("progress").value, "0.25");
    p.js(`S.server.bolt_startup = { step: "opening", done: 0, total: 5000, progress: 0 }; render()`);
    assert.equal(p.app.querySelector("span.startup").textContent, "Opening the network…");
    p.js("S.server.bolt_startup = null; render()");
    assert.equal(p.app.querySelector("span.startup"), null);
    assert.doesNotMatch(p.js("V.status.textContent"), /null/);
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
    const row = (name) => p.app.find("tr").find((r) => r.kids[0] && r.kids[0].textContent === name);
    const cells = (name) => row(name).kids.map((c) => c.textContent);
    assert.deepEqual(cells("Done, not open").slice(2, 4), [" 100,0 %", "Ещё не открыт"]);
    assert.deepEqual(cells("Half, not open").slice(2, 4), ["—", "Ещё не открыт"]);
    const state = cells("Half, not open")[3];
    const side = p.app.find("div.item").map((i) => i.textContent);
    assert.ok(side.includes("Завершены1"), side.join("|"));
    assert.ok(side.includes("Проверяются3"), side.join("|"));
    p.js("S.filter = 'completed'; render()");
    assert.deepEqual(p.js("visible().map((x) => x.name)"), ["Opened"]);
    p.js(`S.server.bolt_startup = { step: "loading", done: 65, total: 3164, progress: 0.02, waiting_to_load: 3099 };
      render()`);
    const part = p.app.querySelector("span.startup");
    assert.equal(part.textContent, "Открываем торренты 65 / 3164 · 2%");
    assert.equal(part.attrs.title, "ещё не открыты 3099");
    for (const words of [part.textContent, part.attrs.title, state]) {
      assert.doesNotMatch(words, /загру/i);
    }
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
