// BoltTorrent's built-in Web UI: a small page over the qBittorrent-compatible WebAPI, in the two looks of the program's
// window. Classic, the first, is a table with the filters beside it and the details below; Tablo has large numbers, rows
// and a panel. On a phone both are a list with what is pressed under the thumb. http.rs serves this file behind words.json,
// icons.js, base.js and layers.js; app_test.js presses through it, tools/webui-shots.mjs looks at it in every language.

const root = () => document.getElementById("app");

const S = {
  rid: 0, torrents: {}, all: [], categories: {}, tags: [], server: {}, prefs: {}, theme: {}, trouble: "", timer: null, asking: false, again: false,
  look: kept("look") === "tablo" ? "tablo" : "classic",
  filter: "all", category: null, tag: null, query: "", sort: "state", back: false,
  sel: new Set(), anchor: null, from: null, tab: "general", open: false, many: false, past: null, pastAt: 0,
};
// Classic's table; a phone has rows in both looks.
const grid = () => S.look === "classic" && !phone.matches;

// ---- what a torrent does ------------------------------------------------------------------------------

const bad = (x) => x.state === "error" || x.state === "missingFiles";
const loads = (x) => ["downloading", "metaDL", "stalledDL", "checkingDL", "stoppedDL", "queuedDL", "forcedDL"].includes(x.state);
const seeds = (x) => ["uploading", "stalledUP", "queuedUP", "forcedUP", "stoppedUP"].includes(x.state) || (x.state === "moving" && x.progress >= 1);
const peersOf = (x) => (x.num_seeds || 0) + (x.num_leechs || 0);
const missing = (x) => (x.amount_left === undefined ? x.size * (1 - x.progress) : x.amount_left);

const FILTERS = ["all", "active", "downloading", "seeding", "completed", "running", "stopped", "inactive", "stalled", "checking", "errored"];
function stateMatches(f, x) {
  const s = x.state, stopped = isStopped(x), active = x.dlspeed > 0 || x.upspeed > 0;
  switch (f) {
    case "downloading": return loads(x);
    case "seeding": return ["uploading", "stalledUP", "checkingUP", "queuedUP", "forcedUP"].includes(s);
    // Issue #24: not while its files are checked (checkingUP), as the server's filter=completed.
    case "completed": return seeds(x);
    case "running": return !stopped;
    case "stopped": return stopped;
    case "active": return active;
    case "inactive": return !active;
    case "stalled": return s === "stalledUP" || s === "stalledDL";
    case "checking": return CHECKING.includes(s);
    case "errored": return bad(x);
    default: return true;
  }
}

// How much of it is here, or null while nothing is known of its files: its check paused midway, waiting for its check,
// or not opened yet and unfinished last time (a finished one keeps its 100 %; of the rest the list kept no share, issue
// #24). What came from the peers is here for sure, whatever the check of the rest finds.
function have(x) {
  if (x.bolttorrent_unchecked > 0) return x.progress || 0;
  if (x.bolttorrent_check_paused === true) return null;
  if (x.state === "checkingResumeData" && (x.bolttorrent_waits !== "load" || !(x.progress >= 1))) return null;
  return x.progress || 0;
}

// Whose turn is it: the first of those that wait is no. 1.
const place = (x) => 1 + S.all.reduce((n, o) => n + (o.state === "queuedDL" && o.priority < x.priority ? 1 : 0), 0);

const STEPS = [0, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000];
const goal = (r) => STEPS.find((g) => g > r) || Math.ceil(r + 1);

// All that a row, the table and the panel say of a torrent: its sign and colour, its state in words, the line under its
// name (`short` on a phone), and what stands at the right. Without a connection nothing is said of speeds: numbers from
// before would look like live ones.
function told(x) {
  const lost = !!S.trouble, word = stateLabel(x), known = have(x), all = size(x.size);
  const say = (sign, cls, sub, right, more) => ({ icon: sign, cls, word, hint: stateHint(x), sub, right: right || "", ...more });
  const part = t("ofSize", { done: size(x.size * x.progress), total: all }), sent = t("sent", { size: size(x.uploaded) });
  if (bad(x)) return say("triangle-alert-fill", "bad", x.error || word);
  if (x.bolttorrent_check_paused === true) return say("circle-pause", "dim", word, t("paused"));
  if (x.state === "checkingResumeData") return say("hourglass", "dim", word);
  if (CHECKING.includes(x.state)) return say(S.look === "classic" ? "scan-search-fill" : "scan-search", "check", known === null ? word : `${word} · ${pct(known)}`);
  if (x.state === "moving") return say("folder-sync", "", `${word} · ${all}`);
  if (x.state === "queuedUP") return say("clock", "dim", `${word} · ${sent}`);
  if (x.state === "queuedDL") return say("clock", "dim", x.bolttorrent_unchecked > 0 ? word : x.progress > 0 ? part : t("notStarted", { size: all }), x.priority > 0 ? t("place", { n: place(x) }) : "");
  if (isStopped(x)) {
    if (x.stop_reason === "limit") return say("circle-check", "dim", x.max_ratio >= 0 && x.ratio >= x.max_ratio ? `${sent} · ${t("reached", { ratio: times(x.max_ratio) })}` : `${sent} · ${word}`);
    // Why it is paused, when it was not simply told to.
    const why = x.bolttorrent_unchecked > 0 || (x.stop_reason && x.stop_reason !== "user") ? `${word} · ` : "";
    return say("circle-pause", "dim", why + (loads(x) ? part : sent), t("paused"));
  }
  if (loads(x)) {
    const time = x.eta > 0 && x.eta < NEVER && !lost ? t("timeLeft", { time: eta(x.eta) }) : "", moves = x.dlspeed > 0 && !lost;
    const own = x.bolttorrent_unchecked > 0 || x.state === "metaDL" || (x.state === "stalledDL" && !moves);
    return say("circle-arrow-down-fill", moves || (!lost && S.look === "classic") ? "" : "dim", own ? (x.state === "metaDL" ? word : `${word} · ${part}`) : [part, time, !lost && (peersOf(x) ? count("peersAre", peersOf(x)) : t("noPeers"))].filter(Boolean).join(" · "),
      moves ? `↓${NB}${speed(x.dlspeed)}` : "—", { live: moves, short: own ? word : [time, all].filter(Boolean).join(" · ") });
  }
  const g = goal(x.ratio || 0), moves = x.upspeed > 0 && !lost;
  return say("circle-arrow-up-fill", moves || (!lost && S.look === "classic") ? "up" : "dim", [sent, t("toRatio", { ratio: `${g}×`, size: size((g - (x.ratio || 0)) * x.size) }), !lost && peersOf(x) > 0 && count("peersAre", peersOf(x))].filter(Boolean).join(" · "),
    moves ? `↑${NB}${speed(x.upspeed)}` : "—", { live: moves, short: sent });
}

// How long the bar is and its colour. Classic shows the files, as every such table does; Tablo, once they are all here,
// the way to the next whole number of copies given.
function part(x) {
  const lost = !!S.trouble, known = have(x);
  if (known === null) return [0, "dim"];
  if (!seeds(x)) return [known, bad(x) || isStopped(x) || x.state === "queuedDL" || lost ? "dim" : CHECKING.includes(x.state) ? "check" : ""];
  const off = isStopped(x) || lost;
  if (S.look === "classic" || x.progress < 1) return [x.progress, off ? "dim" : "seed"];
  if (x.stop_reason === "limit") return [1, "dim"];
  const g = goal(x.ratio || 0), from = STEPS[STEPS.indexOf(g) - 1] || 0;
  return [((x.ratio || 0) - from) / (g - from), off ? "seed dim" : "seed"];
}
function shareWord(x, digits) {
  const known = have(x);
  if (known === null) return "—";
  return S.look === "tablo" && seeds(x) && x.progress >= 1 ? times(x.ratio) : pct(known, digits);
}

// ---- which torrents, in what order ----------------------------------------------------------------------

const SORTS = { state: "byState", name: "byName", size: "bySize", progress: "byProgress", dlspeed: "byDown", upspeed: "byUp", eta: "byEta", ratio: "byRatio", added_on: "byAdded" };
const rank = (x) => (bad(x) ? 0 : CHECKING.includes(x.state) ? 5 : x.state === "queuedDL" ? 3 : loads(x) ? (isStopped(x) ? 4 : x.state === "stalledDL" ? 2 : 1) : isStopped(x) ? 7 : 6);
const tagsOf = (text) => [...new Set((text || "").split(",").map((x) => x.trim()).filter(Boolean))];
function visible() {
  const q = S.query.trim().toLowerCase();
  const l = S.all.filter((x) => stateMatches(S.filter, x) && (S.category === null || (x.category || "") === S.category) && (S.tag === null || tagsOf(x.tags).includes(S.tag)) && (!q || (x.name || "").toLowerCase().includes(q)));
  const k = S.sort, up = (k === "name" || k === "state" || k === "eta" ? 1 : -1) * (S.back ? -1 : 1), abc = format("abc", (loc) => new Intl.Collator(loc, { numeric: true, sensitivity: "base" }));
  const by = k === "state" ? (a, b) => rank(a) - rank(b) || (a.state === "queuedDL" ? a.priority - b.priority : 0) : k === "name" ? (a, b) => abc.compare(a.name || "", b.name || "") : (a, b) => (a[k] || 0) - (b[k] || 0);
  // Those that are the same stand by the day they came, the newest first, and never change places by themselves.
  return l.sort((a, b) => by(a, b) * up || (b.added_on || 0) - (a.added_on || 0) || abc.compare(a.name || "", b.name || ""));
}

// The chosen torrents that are in the list now. A filter picked after them hides some, and nothing may happen to a torrent
// nobody sees.
const chosen = () => L.list.filter((x) => S.sel.has(x.hash));
const hashesOf = (list) => list.map((x) => x.hash).join("|");

// ---- fields -------------------------------------------------------------------------------------------

const plain = { spellcheck: "false", autocomplete: "off", autocapitalize: "none" };
const field = (attrs, name, ...more) => el("label", { class: "inp" }, name && icon(name, 17), el("input", { type: "text", ...plain, ...attrs }), ...more);
const check = (label, on, onchange) => el("label", { class: "ck" }, el("input", { type: "checkbox", class: "cb", checked: !!on, onchange }), el("span", {}, label));
function choose(list, now, onchange, label) {
  const s = el("select", { onchange, "aria-label": label }, list.map(([v, l]) => el("option", { value: v }, l)));
  s.value = now;
  return el("label", { class: "inp" }, s, icon("chevron-down", 15));
}
// A number is looked at when it is finished, not while it is typed; once it was wrong, it is right again at once. `say` is
// where the reason goes. Arrows change it by one, with Shift by ten. `keep` sends it; null is an empty box (`none`).
function number({ value, keep, min = 0, max = Infinity, none, unit, label, say, whole }) {
  const comma = num(1.1, 1)[1], show = (v) => (v === null ? "" : String(v).replace(".", comma)), read = () => { const s = f.value.trim().replace(",", "."); return s === "" ? null : Number(s); };
  const f = el("input", { type: "text", inputmode: whole ? "numeric" : "decimal", enterkeyhint: "done", ...plain, "aria-label": label, placeholder: none ? "∞" : null, value: show(value) });
  const box = el("label", { class: "inp num" }, f, unit && el("span", {}, unit)), hint = say.textContent;
  let was = value;
  const wrong = () => { const v = read(); return v === null ? (none ? "" : t("typeNumber")) : !Number.isFinite(v) || (whole && !Number.isInteger(v)) ? t("typeNumber") : v < min || v > max ? t("fromTo", { min, max }) : ""; };
  const tell = (w) => { box.classList.toggle("bad", !!w); f.setAttribute("aria-invalid", String(!!w)); put(say, w || hint); say.classList.toggle("red", !!w); };
  const send = (v, undo) => act(async () => { await keep(v); const old = was; was = v; f.value = show(v); toast(t("saved"), undo ? () => { tell(""); send(old); } : null); });
  const done = () => { const w = wrong(); tell(w); if (!w && read() !== was) send(read(), true); };
  f.addEventListener("change", done);
  f.addEventListener("input", () => { if (box.classList.contains("bad") && !wrong()) tell(""); });
  f.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); done(); }
    const up = { ArrowUp: 1, ArrowDown: -1 }[e.key];
    if (up) { e.preventDefault(); f.value = show(Math.max(min, Math.min(max, Math.round(((read() || 0) + up * (e.shiftKey ? 10 : 1)) * 100) / 100))); }
  });
  return box;
}

// ---- what is done to torrents ---------------------------------------------------------------------------

// Starts them when all are stopped, else stops those that run. What it did can be taken back at once.
async function toggle(list) {
  const go = list.length > 0 && list.every(isStopped), l = list.filter((x) => isStopped(x) === go);
  if (!l.length || S.trouble) return;
  const hashes = hashesOf(l), send = (on) => act(async () => { await api(on ? "torrents/start" : "torrents/stop", { hashes }); refresh(); });
  await send(go);
  toast(go ? t("goesOn") : l.length > 1 ? t("nPaused", { n: l.length }) : t("pause"), () => send(!go));
}
function bulk(path, list, word) {
  if (!list.length) return;
  act(async () => { await api(path, { hashes: hashesOf(list) }); if (word) toast(word); refresh(); });
}
const recheck = (list) => bulk("torrents/recheck", list, t("checkingNow"));

const dhtFound = (n, fresh) => (n ? t("dhtFound", { peers: count("peers", n), fresh }) : t("dhtNobody"));
// Asks the DHT for the peers of the torrents, then tells how many it found: the entry of each torrent's log after the one
// its search began with.
function searchDht(list) {
  if (!list.length) return;
  const other = { running: "dhtRunning", too_soon: "dhtWait", too_many: "dhtMany", no_nodes: "dhtNoNodes", not_searching: "dhtNotSearching" };
  act(async () => {
    const answers = Object.entries(await api("torrents/searchDht", { hashes: hashesOf(list) })), asked = answers.filter(([, a]) => a.result === "started");
    if (!asked.length) { const [, a] = answers[0]; toast(a.reason || t(other[a.result])); return; }
    toast(t("dhtSearching"));
    const ends = await Promise.all(asked.map(([hash, a]) => dhtEnd(hash, a.line))), sum = (key) => ends.reduce((n, e) => n + (e ? e[key] : 0), 0);
    if (ends.some(Boolean)) toast(dhtFound(sum("bolt_found"), sum("bolt_new")));
  });
}
async function dhtEnd(hash, line) {
  for (let i = 0; i < 90; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    const log = await get(`log/main?hash=${hash}&last_known_id=${line}&info=false&warning=false`), end = log.find((l) => l.bolt_found !== undefined);
    if (end) return end;
  }
  return null;
}

const NAMES_SHOWN = 5;
function removeDialog(list = chosen()) {
  if (!list.length || S.trouble) return;
  const one = list.length === 1, total = size(list.reduce((n, x) => n + Math.max(0, x.size - missing(x)), 0));
  let files = false;
  const go = submit(t("remove"), null, "solid"), say = el("p", { class: "t2" }, t("filesStay"));
  const names = list.slice(0, NAMES_SHOWN).map((x) => el("li", { class: "cut", title: x.name }, x.name));
  if (list.length > NAMES_SHOWN) names.push(el("li", { class: "t2" }, t("more", { n: list.length - NAMES_SHOWN })));
  dialog(one ? t("removeOne") : t("removeMany", { torrents: count("torrents", list.length) }), one ? list[0].name : null,
    [!one && el("ul", {}, names), say, check(t("deleteToo", { size: total }), false, (e) => { files = e.target.checked; mark(go, `btn press ${files ? "kill" : "solid"}`); put(go.lastChild, t(files ? "deleteWith" : "remove")); put(say, t(files ? "filesGo" : "filesStay")); })],
    (close) => [cancel(close), go],
    { wide: "460px", go: async () => { await api("torrents/delete", { hashes: hashesOf(list), deleteFiles: files ? "true" : "false" }); for (const x of list) S.sel.delete(x.hash); if (!S.sel.size) shut(); refresh(); } });
}

function moreMenu(at, list, key) {
  if (!list.length) return;
  const x = list[0], one = list.length === 1, off = !!S.trouble, stopped = list.every(isStopped);
  menu(at, one ? x.name : t("nSelected", { n: list.length }), (close) => {
    const run = (f) => () => { close(); f(); };
    return [mi(t(stopped ? "resume" : "pause"), stopped ? "play-fill" : "pause-fill", run(() => toggle(list)), { off }), sep(),
      mi(t("recheck"), "file-check", run(() => recheck(list)), { off }), mi(t("reannounce"), "refresh-cw", run(() => bulk("torrents/reannounce", list, t("askingTrackers"))), { off }), mi(t("searchDht"), "radar", run(() => searchDht(list)), { off }), sep(),
      mi(t("setCategory"), "folder", run(() => categoryDialog(list)), { k: one ? x.category : "", off }), mi(t("setTags"), "tag", run(() => tagsDialog(list)), { k: one ? x.tags : "", off }), one && mi(t("renameDots"), "pencil", run(() => renameDialog(x.hash)), { off }), sep(),
      mi(t("removeDots"), "trash", run(() => removeDialog(list)), { red: true, k: touch.matches ? "" : "Delete", off })];
  }, key);
}

function categoryDialog(list = chosen()) {
  if (!list.length) return;
  const now = list[0].category || "", same = list.every((x) => (x.category || "") === now);
  // The choice is sent only when it is one: "leave as they are" has no name a category could have.
  const choices = [["", t("none")], ...Object.keys(S.categories).sort().map((c) => [c, c])];
  if (!same) choices.unshift([null, t("keepCategory")]);
  const c = choose(choices.map(([, l], i) => [String(i), l]), String(same ? Math.max(0, choices.findIndex(([v]) => v === now)) : 0), null, t("category"));
  dialog(t("category"), null, c, (close) => [cancel(close), submit(t("done"))], { wide: "440px", go: async () => {
    const [category] = choices[Number(c.querySelector("select").value)];
    if (category === null || (same && category === now)) return;
    await api("torrents/setCategory", { hashes: hashesOf(list), category });
    refresh();
  } });
}
function tagsDialog(list = chosen()) {
  if (!list.length) return;
  // What all of them have; the rest is shown as a line of words and left alone.
  const each = list.map((x) => tagsOf(x.tags)), common = each[0].filter((g) => each.every((l) => l.includes(g))), more = each.some((l) => l.length > common.length);
  const f = field({ value: common.join(", "), placeholder: t("tagsHint"), "aria-label": t("tagsHint"), "data-first": "", enterkeyhint: "done" }, "tag");
  dialog(t("tags"), null, [f, more && el("p", { class: "t2" }, t("otherTags"))], (close) => [cancel(close), submit(t("done"))], { wide: "440px", go: async () => {
    const want = tagsOf(f.querySelector("input").value), added = want.filter((g) => !common.includes(g)), gone = common.filter((g) => !want.includes(g)), hashes = hashesOf(list);
    if (added.length) await api("torrents/addTags", { hashes, tags: added.join(",") });
    if (gone.length) await api("torrents/removeTags", { hashes, tags: gone.join(",") });
    if (added.length || gone.length) refresh();
  } });
}
function newCategoryDialog() {
  const f = field({ placeholder: t("name"), "aria-label": t("name"), "data-first": "" }, "folder"), g = field({ placeholder: t("catFolder"), "aria-label": t("catFolder") }, "folder-open"), name = f.querySelector("input");
  dialog(t("newCategory"), null, [f, g], (close) => [cancel(close), submit(t("create"))], { wide: "440px", go: async () => {
    if (!name.value.trim()) { f.classList.add("bad"); name.focus(); return false; }
    await api("torrents/createCategory", { category: name.value.trim(), savePath: g.querySelector("input").value.trim() });
    refresh();
    return true;
  } });
}
function nameAsk(name, send) {
  const f = field({ value: name, "aria-label": t("newName"), "data-first": "", enterkeyhint: "done" }), box = f.querySelector("input");
  dialog(t("rename"), null, f, (close) => [cancel(close), submit(t("done"))], { wide: "500px", go: async () => {
    const v = box.value.trim();
    if (!v) { f.classList.add("bad"); box.focus(); return false; }
    if (v !== name) await send(v);
    return true;
  } });
}
const renameDialog = (hash) => nameAsk((S.torrents[hash] || {}).name || "", async (name) => { await api("torrents/rename", { hash, name }); refresh(); });
function renameFileDialog(hash, path) {
  const parts = path.split("/"), last = parts.pop();
  nameAsk(last, async (name) => { await api("torrents/renameFile", { hash, oldPath: path, newPath: [...parts, name].join("/") }); loadDetails(); });
}

function addDialog(text, given) {
  let files = given || [];
  const usual = S.prefs.save_path || "";
  const links = el("textarea", { placeholder: t("linkHint"), value: text || "", rows: 2, "aria-label": t("links"), "data-first": "", ...plain, oninput: () => ready() });
  const names = el("div", { class: "t2 names cut2" }), pick = el("input", { type: "file", multiple: true, accept: ".torrent,application/x-bittorrent", hidden: true, onchange: () => { files = [...pick.files]; named(); } });
  const named = () => { const l = files.map((f) => f.name).join(", "); put(names, l || t("orChoose")); names.setAttribute("title", l); names.classList.toggle("has", files.length > 0); ready(); };
  const folder = field({ value: usual, "aria-label": t("savePath") }, "folder"), cat = choose([["", t("none")], ...Object.keys(S.categories).sort().map((v) => [v, v])], "", null, t("category"));
  const rest = el("span", {}, ""), stopped = check(t("startStopped"), S.prefs.add_stopped_enabled, () => told2()), skip = check(t("skipCheck")), seq = check(t("sequential")), on = (c) => c.querySelector("input").checked;
  const told2 = () => put(rest, t(on(stopped) ? "addsPaused" : "startNow"));
  const go = submit(t("download"), "download"), lines = () => links.value.split("\n").filter((l) => l.trim()).length;
  const ready = () => { const n = files.length + lines(); go.disabled = !n; put(go.lastChild, n > 1 ? t("downloadMany", { torrents: count("torrents", n) }) : t("download")); };
  dialog(t("addTorrent"), null, [
    el("label", { class: "inp" }, icon("link", 17), links),
    el("div", { class: "drop" }, icon("file-plus", 26), el("div", { class: "grow" }, el("b", {}, t("dropHere")), names), btn(t("chooseTorrent"), "folder-open", () => pick.click()), pick),
    el("div", { class: "box" }, icon("folder", 20), el("div", { class: "grow" }, el("b", { class: "cut", title: usual }, usual), el("div", { class: "t2" }, t("sizeFree", { size: size(S.server.free_space_on_disk) }))), btn(t("change"), null, (e) => { e.currentTarget.parentNode.replaceWith(folder); folder.querySelector("input").select(); })),
    el("details", { class: "more" }, el("summary", { class: "press" }, icon("chevron-right", 15), t("moreOptions"), rest), el("div", {}, el("div", { class: "lab" }, el("span", {}, t("category")), cat), stopped, seq, skip))],
  (close) => [cancel(close), go], { go: async () => {
    const n = files.length + lines(), path = folder.querySelector("input").value.trim(), fd = new FormData();
    if (!n) return false;
    if (links.value.trim()) fd.append("urls", links.value.trim());
    for (const f of files) fd.append("torrents", f, f.name);
    // The usual folder is not sent: named, it would go before the category's own.
    if (path && path !== usual) fd.append("savepath", path);
    const category = cat.querySelector("select").value;
    if (category) fd.append("category", category);
    fd.append("stopped", String(on(stopped)));
    fd.append("skip_checking", String(on(skip)));
    fd.append("sequentialDownload", String(on(seq)));
    await api("torrents/add", null, { form: fd });
    toast(t("nAdded", { torrents: count("torrents", n) }));
    refresh();
    return true;
  } });
  told2(); named();
}

// ---- speed: quiet mode and the limits ---------------------------------------------------------------------

async function speedMenu(at, key) {
  let l = null;
  await act(async () => { l = await get("transfer/getSpeedLimits"); });
  if (!l) return;
  const put1 = (k) => async (v) => { const next = { ...l, [k]: (v || 0) * 1024 }; await api("transfer/setSpeedLimits", { dl_limit: String(next.dl_limit || 0), up_limit: String(next.up_limit || 0), alt_dl_limit: String(next.alt_dl_limit || 0), alt_up_limit: String(next.alt_up_limit || 0) }); l = next; refresh(); };
  menu(at, t("speed"), () => {
    const row = (word, k) => { const say = el("small", {}, ""), v = Math.round((l[k] || 0) / 1024); return el("div", { class: "opt" }, el("div", { class: "grow" }, el("b", {}, t(word)), say), number({ value: v || null, keep: put1(k), none: true, max: 9999999, whole: true, unit: t("speedUnit"), label: t(word), say })); };
    const quiet = el("input", { type: "checkbox", class: "sw", role: "switch", checked: !!S.server.use_alt_speed_limits, onchange: () => act(async () => { await api("transfer/toggleSpeedLimitsMode"); refresh(); }) });
    return el("div", { class: "quiet" }, el("label", { class: "opt" }, el("div", { class: "grow" }, el("b", {}, t("quiet")), el("small", {}, t("quietHint"))), quiet), row("down", "alt_dl_limit"), row("up", "alt_up_limit"), sep(), mh(t("fullSpeed")), row("down", "dl_limit"), row("up", "up_limit"));
  }, key);
}
function labelMenu(at, key) {
  menu(at, t("catsAndTags"), (close) => {
    const to = (c, g) => () => { S.category = c; S.tag = g; close(); render(true); }, n = (f) => String(S.all.filter(f).length);
    return [mi(t("all"), null, to(null, null), { on: S.category === null && S.tag === null }), mh(t("categories")), Object.keys(S.categories).sort().map((c) => mi(c, "folder", to(c, null), { data: true, k: n((x) => x.category === c), on: S.category === c })), mi(t("none"), null, to("", null), { k: n((x) => !x.category), on: S.category === "" }),
      mi(t("newCategoryDots"), "plus", () => { close(); newCategoryDialog(); }), S.tags.length > 0 && mh(t("tags")), [...S.tags].sort().map((g) => mi(g, "tag", to(null, g), { data: true, k: n((x) => tagsOf(x.tags).includes(g)), on: S.tag === g }))];
  }, key);
}
const sortMenu = (at, key) => menu(at, t(phone.matches ? "orderAndFilter" : "order"), (close) => [
  phone.matches && [mi(t("catsAndTags"), "tag", () => { close(); setTimeout(labelMenu, 230, at); }), mi(t("selectSeveral"), "list-checks", () => { close(); S.many = true; render(true); }), sep()],
  Object.entries(SORTS).map(([k, w]) => mi(t(w), null, () => { if (S.sort !== k) { S.sort = k; S.back = false; } close(); render(true); }, { on: S.sort === k })), sep(), mi(t("otherWay"), "arrow-up-down", () => { S.back = !S.back; close(); render(true); }, { on: S.back })], key);

// ---- settings: every change is kept at once, as in the window -----------------------------------------------

function looks() {
  const s = el("div", { class: "seg", role: "radiogroup", "aria-label": t("view") }, [["classic", "list"], ["tablo", "layout-dashboard"]].map(([v, i]) => el("button", { type: "button", role: "radio", "aria-label": t(v), "data-tip": t(v), "aria-checked": String(S.look === v), onclick: () => {
    if (S.look === v) return;
    S.look = v; kept("look", v);
    const d = s.closest("dialog"), build = () => { layout(); $('.title .seg [aria-checked="true"]')?.focus({ preventScroll: true }); };
    if (d) { dismiss(d); setTimeout(build, 230); } else build();
  } }, icon(i, 17))));
  return s;
}
async function settingsDialog(at) {
  await act(async () => { S.prefs = await get("app/preferences"); });
  const P = S.prefs, send = async (json) => { await api("app/setPreferences", { json: JSON.stringify(json) }); Object.assign(P, json); };
  const opt = (word, hint, control, tag = "div") => el(tag, { class: "opt" }, el("div", { class: "grow" }, el("b", {}, word), typeof hint === "string" ? el("small", {}, hint) : hint), control);
  const sw = (word, hint, k) => { const c = el("input", { type: "checkbox", class: "sw", role: "switch", checked: !!P[k], onchange: () => flip(c.checked, true) }); const flip = (v, undo) => act(async () => { try { await send({ [k]: v }); } catch (e) { c.checked = !!P[k]; throw e; } c.checked = v; toast(t("saved"), undo ? () => flip(!v) : null); }); return opt(word, hint, c, "label"); };
  const nums = (word, hint, o) => { const say = el("small", {}, hint); return opt(word, say, number({ label: word, say, ...o })); };
  const folder = field({ value: P.save_path || "", "aria-label": t("downloadFolder"), onchange: (e) => { const v = e.target.value.trim(), was = P.save_path || ""; if (!v || v === was) { e.target.value = was; return; } const to = (x, undo) => act(async () => { await send({ save_path: x }); e.target.value = x; toast(t("saved"), undo ? () => to(was) : null); }); to(v, true); } });
  // The sign-in of this page is changed on purpose, never by leaving a box: everybody signs in again after it.
  const signs = (word, rule, least, f, k) => {
    const box = f.querySelector("input"), say = el("small", {}, rule), wrong = (on) => { f.classList.toggle("bad", on); say.classList.toggle("red", on); box.setAttribute("aria-invalid", String(on)); };
    box.addEventListener("input", () => { if (f.classList.contains("bad") && box.value.trim().length >= least) wrong(false); });
    return el("form", { class: "opt", novalidate: true, onsubmit: (e) => { e.preventDefault(); const v = k === "web_ui_username" ? box.value.trim() : box.value; if (v.trim().length < least) { wrong(true); box.focus(); return; } if (v === P[k]) return; act(async () => { await api("app/setPreferences", { json: JSON.stringify({ [k]: v }) }); door(); toast(t("signAgain")); }); } },
      el("div", { class: "grow" }, el("b", {}, word), say), el("div", { class: "two" }, f, submit(t("change"), null, "")));
  };
  const user = field({ value: P.web_ui_username || "", "aria-label": t("user"), autocomplete: "username" }), pass = field({ type: "password", autocomplete: "new-password", placeholder: t("newPass"), "aria-label": t("newPass") });
  const part1 = (k, word, ...rows) => el("section", { "data-part": k }, el("h3", {}, word), el("div", { class: "card" }, rows));
  const active = P.max_active_downloads > 0 ? P.max_active_downloads : null;
  const d = el("dialog", { "aria-label": t("settings"), style: "--w:660px" }, el("div", { "data-pull": "" }, grab(), el("div", { class: "dhead" }, el("h2", { class: "grow" }, t("settings")), ico("x", t("close"), () => dismiss(d), "", 18, "Esc"))), el("div", { class: "dbody sets scroll" },
    phone.matches && part1("look", t("view"), opt(t("viewWhich"), t("viewHint"), looks())),
    part1("load", t("downloads"), opt(t("downloadFolder"), t("folderHint"), folder), nums(t("maxActive"), t("othersWait"), { value: active, none: active === null, min: 1, max: 1000, whole: true, keep: async (v) => { if (v) await send({ max_active_downloads: v }); } }),
      nums(t("seedTo"), t("seedToHint"), { value: P.max_ratio_enabled ? P.max_ratio : null, none: true, max: 9999, unit: "×", keep: (v) => send({ max_ratio_enabled: v !== null, max_ratio: v === null ? -1 : v }) }), sw(t("addPaused"), t("addPausedHint"), "add_stopped_enabled")),
    part1("net", t("network"), nums(t("port"), t("portHint"), { value: P.listen_port || null, min: 1, max: 65535, whole: true, keep: (v) => send({ listen_port: v }) }), sw(t("upnp"), "UPnP, NAT-PMP", "upnp"), sw(t("dht"), t("dhtHint"), "dht"), sw(t("lsd"), t("lsdHint"), "lsd")),
    part1("sign", t("signInPart"), P.bolttorrent_one_time_password && el("p", { class: "opt t2" }, t("oneTime")), signs(t("user"), t("min3"), 3, user, "web_ui_username"), signs(t("pass"), t("min6"), 6, pass, "web_ui_password"), opt(t("thisDevice"), t("signedInAt", { address: location.host }), btn(t("logout"), "log-out", leave)))));
  opened(d);
  if (at === "sign") { d.querySelector('[data-part="sign"]').scrollIntoView(); pass.querySelector("input").focus(); }
}
const leave = () => act(async () => { await api("auth/logout"); door(); });

// ---- the page: what is built once, and what follows the numbers ------------------------------------------------

const V = {};
// Text that follows the numbers: made once, looked at again with each answer of the server.
const live = { hero: [], panel: [], dock: [] };
let scope = live.hero;
const T1 = (f, tag = "span", attrs) => { const e = el(tag, attrs), go = () => put(e, f()); go(); scope.push(go); return e; };
const follow = (f) => { f(); scope.push(f); };
const again = (l) => { for (const f of l) f(); };

// A chart of bars, as many as there is room for: none is cut in half. `get(n)` gives n shares of the highest.
function bars(get) {
  const b = el("div", { class: "bars", "aria-hidden": "true" });
  scope.push(() => {
    const n = b.isConnected ? Math.max(1, Math.floor((b.clientWidth + 1.5) / 6.5)) : 1, l = get(n);
    while (b.children.length > n) b.firstChild.remove();
    while (b.children.length < n) b.prepend(el("i"));
    b.classList.toggle("flat", !l.some(Boolean));
    l.forEach((v, i) => set(b.children[i], "style", share(v)));
  });
  return b;
}
// The last half hour in n bars, the last of them what it is now.
function wave(kind, now) {
  const past = S.past ? S.past[kind] : [], top = Math.max(1, now, ...past);
  return (n) => Array.from({ length: n }, (_, i) => {
    if (i === n - 1) return now / top;
    const full = 120, a = Math.floor(i * full / n) - (full - past.length), b = Math.floor((i + 1) * full / n) - (full - past.length), l = past.slice(Math.max(0, a), Math.max(0, b));
    return l.length ? l.reduce((x, y) => x + y, 0) / l.length / top : 0;
  });
}

function sums() {
  const q = S.all.filter((x) => loads(x) && !isStopped(x)), wait = q.filter((x) => x.state === "queuedDL").length, left = q.filter((x) => x.dlspeed > 0 && x.eta < NEVER).map((x) => x.eta);
  return { dl: S.server.dl_info_speed || 0, ul: S.server.up_info_speed || 0, up: S.all.filter((x) => seeds(x) && !isStopped(x)).length, q: q.length - wait, wait, need: q.reduce((n, x) => n + missing(x), 0), all: q.reduce((n, x) => n + x.size, 0), eta: left.length ? Math.max(...left) : 0 };
}
function hero() {
  scope = live.hero = [];
  let m = sums();
  live.hero.push(() => { m = sums(); });
  const lost = () => !!S.trouble, free = () => S.server.free_space_on_disk || 0, per = () => `/${t("second")}`;
  const big = (get) => { const b = el("div", { class: "big" }), n = el("span"), u = el("small"); b.append(n, u); follow(() => { const [a, w, off] = get(); put(n, a); put(u, w); mark(b, `big ${off || (lost() ? "old" : "")}`); }); return b; };
  const flow = (get) => big(() => { const v = get(), [a, w] = split(v); return lost() ? ["—", "", "zero"] : [a, w + per(), v < 1 && "zero"]; });
  const way = (get) => { const l = line(0); follow(() => slide(l, get())); return l; };
  const queue = () => { const s = Math.max(1, Math.round(m.eta / 60)); return !m.eta || lost() ? [m.q + m.wait ? "∞" : t("queueEmpty"), "", "idle"] : s >= 60 ? [`${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`, t("hLeft")] : [String(s), t("minLeft")]; };
  V.hero.replaceChildren(
    el("div", { class: "card first" }, el("h2", {}, t("down"), T1(() => { const p = S.past ? Math.max(0, ...S.past.down) : 0; return p > 1000 && !lost() ? t("peak", { speed: speed(Math.max(p, m.dl)) }) : ""; })), flow(() => m.dl), bars((n) => wave("down", lost() ? 0 : m.dl)(n))),
    el("div", { class: "card second" }, el("h2", {}, t("up")), T1(() => t("nSeeding", { n: m.up }), "div", { class: "sub" }), flow(() => m.ul), bars((n) => wave("up", lost() ? 0 : m.ul)(n))),
    el("div", { class: "card queue" }, el("h2", {}, t("queue")), T1(() => [m.q > 0 && t("nDownloading", { n: m.q }), m.wait > 0 && t("nWaiting", { n: m.wait })].filter(Boolean).join(" · ") || NB, "div", { class: "sub" }), big(queue), el("div", { class: "foot" }, way(() => (m.all ? 1 - m.need / m.all : 0)), T1(() => (m.need ? t("sizeLeft", { size: size(m.need) }) : t("queueIdle")), "div", { class: "note" }))),
    el("div", { class: "card disk" }, el("h2", {}, t("free")), T1(() => t("inFolder", { folder: S.prefs.save_path || "" }), "div", { class: "sub cut", title: S.prefs.save_path || "" }), big(() => split(free())), el("div", { class: "foot" }, way(() => (free() ? m.need / free() : 0)), T1(() => (!m.need ? NB : m.need < free() ? t("sizeEnough", { size: size(m.need) }) : t("sizeShort", { size: size(m.need - free()) })), "div", { class: "note" }))));
  again(live.hero);
}

// A long start of the program, how far it got and where the torrents are; null when there is none.
function startupTold(b) {
  if (!b || typeof b !== "object") return null;
  const w = STARTUP[lang] || STARTUP.en;
  if (b.step === "opening") return [w.opening, "", null];
  const tip = [];
  if (b.eta != null) tip.push(`${eta(b.eta)} ${w.left}`);
  if (b.current) tip.push(`${w.now}: ${b.current}`);
  for (const [k, word] of [["waiting_to_load", "load"], ["waiting_for_check", "check"], ["checking", "checkingN"], ["ready", "ready"], ["seeding", "seeding"]]) if (b[k] > 0) tip.push(`${w[word]} ${b[k]}`);
  return [`${w[b.step === "checking" ? "checking" : "loading"]} ${b.done} / ${b.total} · ${Math.floor((b.progress || 0) * 100)}%`, tip.join(" · "), b.progress || 0];
}
function frame() {
  const err = S.all.filter(bad).length, lost = !!S.trouble, quiet = !!S.server.use_alt_speed_limits, start = startupTold(S.server.bolt_startup), many = S.sel.size;
  mark(V.shell, `shell ${S.look} ${lost ? "stale" : ""} ${S.many ? "picking" : ""}`);
  V.alarm.hidden = !err; put(V.alarm.lastChild, String(err));
  if (V.where) { put(V.where, lost ? t("disconnected") : location.host); mark(V.dot, `dot ${lost ? "off" : ""}`); }
  V.gauge.classList.toggle("quiet-on", quiet); V.gauge.dataset.tip = quiet ? t("quiet") : t("speed");
  // What the speed is held at now: Classic shows it on the button itself.
  if (V.caps) [S.server.dl_rate_limit, S.server.up_rate_limit].forEach((v, i) => put(V.caps[i], v > 0 ? speed(v) : "∞"));
  put(V.count, many ? t("nSelected", { n: many }) : t("selectSome")); V.top.hidden = phone.matches && S.many; V.picks.hidden = !V.top.hidden;
  // One strip at a time: what is worst goes first.
  const kind = lost ? `lost ${S.trouble}` : S.prefs.bolttorrent_one_time_password ? "temp" : start ? "start" : "";
  if (V.strips.dataset.of !== kind) {
    V.strips.dataset.of = kind;
    V.strips.replaceChildren(...(lost ? [el("div", { class: "strip bad", role: "alert" }, icon("wifi-off", 21), el("div", { class: "grow" }, S.trouble), btn(t("checkNow"), null, refresh))]
      : kind === "temp" ? [el("div", { class: "strip warn" }, icon("key-round", 21), el("div", { class: "grow" }, t("oneTime")), btn(t("setPassword"), null, () => settingsDialog("sign"), "main"))]
        : start ? [el("div", { class: "strip startup" }, icon("hourglass", 21), el("div", { class: "grow" }, el("b", {}), el("div", { class: "t2" })), line(0))] : []));
  }
  if (kind === "start") { const [b, s] = V.strips.querySelector(".grow").children; put(b, start[0]); put(s, start[1]); const l = V.strips.querySelector(".line"); l.hidden = start[2] === null; slide(l, start[2] || 0); }
}

// Tablo's filters, and a phone's: those that fit stand in the row, the others go into «More». Built again only when
// something in it changed.
const MAIN = ["all", "active", "downloading", "seeding", "stopped", "errored"];
function chips(force) {
  if (!V.chips.isConnected || (grid() && !V.chips.clientWidth)) return;
  const num1 = Object.fromEntries(FILTERS.map((k) => [k, S.all.reduce((c, x) => c + (stateMatches(k, x) ? 1 : 0), 0)])), sig = JSON.stringify([num1, S.filter, S.category, S.tag, lang, V.tools.clientWidth]);
  if (!force && sig === V.chips.dataset.of) return;
  V.chips.dataset.of = sig;
  const to = (k) => { S.filter = k; render(true); }, chip = (k) => (k === "all" || num1[k] > 0 || S.filter === k) && el("button", { type: "button", class: `chip press ${S.filter === k ? "on" : ""} ${k === "errored" ? "err" : ""}`, "aria-pressed": String(S.filter === k), onclick: () => to(k) }, t(k), el("span", {}, num1[k]));
  const had = V.chips.contains(document.activeElement), own = S.tag !== null ? S.tag : S.category;
  for (let room = MAIN.length; room > 0; room--) {
    const row = phone.matches ? MAIN : MAIN.slice(0, room), hid = FILTERS.filter((k) => !row.includes(k));
    V.chips.replaceChildren(...[own !== null && el("button", { type: "button", class: "chip picked press", onclick: () => { S.category = S.tag = null; render(true); } }, icon(S.tag !== null ? "tag" : "folder", 15), el("b", { class: "cut", title: own }, own || t("none")), icon("x", 14)), ...row.map(chip), hid.includes(S.filter) && chip(S.filter),
      el("button", { type: "button", class: "chip press", "aria-haspopup": "menu", onclick: (e) => menu(e.currentTarget, t("showWhich"), (close) => hid.map((k) => mi(t(k), null, () => { close(); to(k); }, { k: String(num1[k]), on: S.filter === k })), byKey(e)) }, t("moreActions"), hid.includes("errored") && num1.errored > 0 && el("i", { class: "spot" }), icon("chevron-down", 14))].filter(Boolean));
    if (phone.matches || V.chips.scrollWidth <= V.chips.clientWidth) break;
  }
  if (had) V.chips.querySelector(".chip.on")?.focus();
}

// Classic's filters down the side: every state, the categories and the tags, each with how many it holds. A category or a
// tag pressed again is let go.
const SIDE = { all: "layers any", active: "arrow-up-down dl", downloading: "circle-arrow-down dl", seeding: "circle-arrow-up up", completed: "circle-check up", running: "play any", stopped: "circle-pause any", inactive: "circle-dashed any", stalled: "hourglass any", checking: "scan-search check", errored: "triangle-alert bad" };
function side() {
  if (!V.nav) return;
  const n = (f) => S.all.reduce((c, x) => c + (f(x) ? 1 : 0), 0), hue = (s) => [...s].reduce((h, c) => (h * 31 + c.codePointAt(0)) % 360, 7);
  const cats = Object.keys(S.categories).sort(), tags = [...S.tags].sort(), counts = [FILTERS.map((k) => n((x) => stateMatches(k, x))), cats.map((c) => n((x) => x.category === c)), n((x) => !x.category), tags.map((g) => n((x) => tagsOf(x.tags).includes(g)))];
  const sig = JSON.stringify([counts, cats, tags, S.filter, S.category, S.tag, lang]);
  if (sig === V.nav.dataset.of) return;
  V.nav.dataset.of = sig;
  const had = V.nav.contains(document.activeElement) && document.activeElement.dataset.id, isLight = document.documentElement.hasAttribute("data-light");
  const it = (id, label, sign, many, on, go) => el("button", { type: "button", class: `it ${on ? "on" : ""} ${many ? "" : "zero"}`, "aria-pressed": String(on), "data-id": id, onclick: () => { go(); render(true); } }, sign, el("span", { class: "cut", title: label }, label), el("span", { class: "n" }, many));
  const signed = (name, cls) => { const s = icon(name, 17); s.setAttribute("class", cls); return s; };
  V.nav.replaceChildren(el("h3", {}, t("status")), ...FILTERS.map((k, i) => { const [name, cls] = SIDE[k].split(" "), on = S.filter === k; return it(k, t(k), signed(on && ICONS[`${name}-fill`] ? `${name}-fill` : name, cls), counts[0][i], on, () => { S.filter = k; }); }),
    el("h3", {}, t("categories"), ico("plus", t("newCategory"), newCategoryDialog, "", 15)), ...cats.map((c, i) => it(`c${c}`, c, el("i", { class: "sq", style: `--c:oklch(${isLight ? 0.6 : 0.7} 0.15 ${hue(c)})` }), counts[1][i], S.category === c, () => { S.category = S.category === c ? null : c; })), it("c", t("none"), signed("circle-dashed", "any"), counts[2], S.category === "", () => { S.category = S.category === "" ? null : ""; }),
    ...(tags.length ? [el("h3", {}, t("tags")), ...tags.map((g, i) => it(`t${g}`, g, signed("tag", "any"), counts[3][i], S.tag === g, () => { S.tag = S.tag === g ? null : g; }))] : []));
  if (had) [...V.nav.querySelectorAll(".it")].find((b) => b.dataset.id === had)?.focus({ preventScroll: true });
}

// ---- the list: only the rows in sight exist, and each is changed where it stands ------------------------------------

const L = { list: [], at: [0], nodes: new Map(), box: null, head: null, tail: null, body: null, cols: [], kind: "" };
const tall = (x) => (grid() ? 34 : phone.matches ? (bad(x) ? 138 : 88) : 54);
// The order is not touched under the pointer: a row must not leave from below the hand that goes for it.
function order(force) {
  const l = visible(), now = new Set(l.map((x) => x.hash));
  if (force || !L.box || touch.matches || !V.list.matches(":hover") || l.length !== L.list.length || L.list.some((x) => !now.has(x.hash))) L.list = l;
  L.at = [0];
  L.list.forEach((x, i) => L.at.push(L.at[i] + tall(x)));
}
function box() {
  const kind = !S.all.length ? "empty" : !L.list.length ? `none ${S.query}` : grid() ? `table ${S.sort} ${S.back} ${cols().length}` : "rows";
  if (kind === L.kind && (!L.box || L.box.isConnected)) return;
  L.kind = kind; L.nodes.clear();
  const top = L.box ? L.box.scrollTop : 0;
  L.box = null;
  if (kind === "empty") {
    V.list.replaceChildren(el("div", { class: "none" }, el("div", { class: "badge" }, icon("inbox", 28)), el("h2", {}, t("noTorrents")), el("p", { class: "t2" }, phone.matches ? t("noTorrentsPhone") : t("noTorrentsHint", { keys: `${MOD}V` })), !phone.matches && btn(t("addTorrent"), "plus", () => addDialog(), "main pill")));
  } else if (kind.startsWith("none")) {
    V.list.replaceChildren(el("div", { class: "none" }, el("h2", {}, t("nothingFound")), el("p", { class: "t2" }, S.query ? t("noName", { text: S.query.trim() }) : t("empty")), btn(t("showEverything"), null, () => { S.filter = "all"; S.category = S.tag = null; S.query = V.query.value = ""; render(true); }, "pill")));
  } else if (kind === "rows") {
    L.head = el("div", { class: "gap" }); L.tail = el("div", { class: "gap" });
    L.body = L.box = el("div", { class: "rows scroll", role: "grid", "aria-label": t("torrentsWord"), "aria-multiselectable": "true" }, L.head, L.tail);
    V.list.replaceChildren(L.box);
  } else V.list.replaceChildren(L.box = table());
  if (L.box) { L.box.addEventListener("scroll", draw, { passive: true }); L.box.scrollTop = top; }
}
function draw() {
  if (!L.box) return;
  const n = L.list.length, own = !phone.matches, up = own ? L.box.scrollTop : -L.box.getBoundingClientRect().top, high = own ? L.box.clientHeight : innerHeight;
  const seek = (y) => { let a = 0, b = n; while (a < b) { const m = (a + b) >> 1; if (L.at[m + 1] > y) b = m; else a = m + 1; } return a; };
  const a = Math.max(0, Math.min(n - 1, seek(Math.max(0, up))) - 6), b = Math.min(n, seek(Math.max(0, up + high)) + 7);
  set(L.head, "style", `height:${L.at[a]}px`); set(L.tail, "style", `height:${L.at[n] - L.at[b]}px`); set(L.box, "aria-rowcount", String(n));
  const focus = L.box.contains(document.activeElement) ? document.activeElement : null, tab = S.anchor && L.list.some((x) => x.hash === S.anchor) ? S.anchor : L.list[0].hash;
  // Rows that went out of sight are written over for those that came in: nothing is built while scrolling.
  const stay = new Set(L.list.slice(a, b).map((x) => x.hash)), spare = [];
  for (const [h, r] of L.nodes) if (!stay.has(h) && !r.contains(focus)) { spare.push(r); L.nodes.delete(h); }
  let ref = L.head.nextSibling;
  for (let i = a; i < b; i++) {
    const x = L.list[i];
    let r = L.nodes.get(x.hash);
    if (!r) { r = spare.pop() || (grid() ? trow() : row()); L.nodes.set(x.hash, r); }
    r.of = x;
    (grid() ? tpatch : patch)(r, x);
    set(r, "aria-rowindex", String(i + 1)); set(r, "tabindex", x.hash === tab ? "0" : "-1");
    if (r === ref) ref = ref.nextSibling; else L.body.insertBefore(r, ref);
  }
  while (ref && ref !== L.tail) { const next = ref.nextSibling; if (L.nodes.get(ref.of.hash) === ref) L.nodes.delete(ref.of.hash); ref.remove(); ref = next; }
  if (focus && focus.isConnected && document.activeElement !== focus) focus.focus({ preventScroll: true });
}
function row() {
  const r = el("div", { role: "row" }), p = r.p = { st: el(phone.matches ? "span" : "button", { type: phone.matches ? null : "button", tabIndex: -1 }), name: el("span", { class: "cut" }), air: el("span", { class: "tagl air" }), cat: el("span", { class: "tagl cat" }), tag: el("span", { class: "tagl" }), sub: el("div"), line: line(0), pct: el("div", { class: "pct", role: "gridcell" }), spd: el("div", { role: "gridcell" }) };
  r.append(p.st, el("div", { class: "who", role: "gridcell" }, el("div", { class: "nm" }, p.name, p.air, p.cat, p.tag), p.sub), p.line, p.pct, p.spd);
  return r;
}
function patch(r, x) {
  const p = r.p, s = told(x), sel = S.sel.has(x.hash), can = !bad(x) && !CHECKING.includes(x.state) && x.state !== "moving" && !S.trouble, tick1 = phone.matches && S.many, stopped = isStopped(x), sig = tick1 ? `box${sel}` : `${s.icon} ${can} ${stopped} ${lang}`;
  mark(r, `row ${sel ? "sel" : ""} ${bad(x) ? "err" : ""}`); set(r, "aria-selected", String(sel));
  mark(p.st, `st ${s.cls} ${can ? "can" : ""}`);
  if (p.st.dataset.of !== sig) {
    p.st.dataset.of = sig;
    p.st.replaceChildren(...(tick1 ? [el("input", { type: "checkbox", class: "cb", checked: sel, tabIndex: -1, "aria-hidden": "true" })] : [el("span", { class: "now" }, icon(s.icon, 20)), ...(can ? [el("span", { class: "act" }, icon(stopped ? "play-fill" : "pause-fill", 17))] : [])]));
    if (!phone.matches) { const word = can ? t(stopped ? "resume" : "pause") : s.word; p.st.setAttribute("aria-label", word); if (can) p.st.dataset.tip = word; else delete p.st.dataset.tip; }
  }
  put(p.name, x.name); set(p.name, "title", x.name); put(p.air, x.bolttorrent_kind === "air" ? t("air") : ""); put(p.cat, x.category || ""); put(p.tag, x.tags || ""); set(p.tag, "title", x.tags || "");
  const sub = phone.matches ? s.short || s.sub : s.sub;
  mark(p.sub, `sub cut2 ${bad(x) ? "red" : ""}`); put(p.sub, sub); set(p.sub, "title", s.hint || s.sub);
  const [v, kind] = part(x);
  mark(p.line, `line ${kind}`); slide(p.line, v); put(p.pct, bad(x) ? "" : shareWord(x));
  mark(p.spd, `spd ${s.live ? "" : "dim"}`);
  if (bad(x)) { if (!p.spd.firstElementChild) p.spd.replaceChildren(btn(t("checkOne"), null, null, "fix")); } else put(p.spd, s.right);
}

// Classic's table. The name keeps its room: on a narrow window the columns that are looked at least go first.
const COLS = [["name", "name", "l", 0], ["size", "size", "", 84], ["progress", "progress", "l", 162], ["state", "state", "l", 194], ["dlspeed", "down", "", 98], ["upspeed", "up", "", 98], ["eta", "eta", "", 112], ["ratio", "ratio", "", 80], ["category", "category", "l", 104], ["added_on", "added", "", 100]];
const LAST = ["added_on", "category", "ratio", "size", "eta"];
function cols() {
  const l = COLS.slice();
  let need = 210 + l.reduce((n, c) => n + c[3], 0);
  for (const k of LAST) { if (need <= V.list.clientWidth) break; const i = l.findIndex((c) => c[0] === k); need -= l[i][3]; l.splice(i, 1); }
  return l;
}
function table() {
  L.cols = cols(); L.head = el("tr", { class: "gap" }); L.tail = el("tr", { class: "gap" }); L.body = el("tbody", {}, L.head, L.tail);
  const by = (k) => { if (S.sort === k) S.back = !S.back; else { S.sort = k; S.back = false; } render(true); $("th.on button", V.list)?.focus({ preventScroll: true }); };
  return el("div", { class: "rows scroll wide" }, el("table", { class: "table", role: "grid", "aria-multiselectable": "true", "aria-label": t("torrentsWord") }, el("colgroup", {}, L.cols.map(([, , , w]) => el("col", { style: w ? `width:${w}px` : null }))),
    el("thead", {}, el("tr", {}, L.cols.map(([k, word, c]) => el("th", { scope: "col", class: `${c} ${S.sort === k ? "on" : ""}`, "aria-sort": S.sort === k ? (S.back ? "descending" : "ascending") : null }, SORTS[k] ? el("button", { type: "button", onclick: () => by(k) }, el("span", { class: "cut", title: t(word) }, t(word)), S.sort === k && icon(S.back ? "arrow-down" : "arrow-up", 13)) : el("span", { class: "cut", title: t(word) }, t(word)))))), L.body));
}
function trow() {
  const r = el("tr"), p = r.p = {};
  for (const [k, , c] of COLS) { p[k] = el("td", { class: c, role: "gridcell" }); if (L.cols.some((o) => o[0] === k)) r.append(p[k]); }
  p.nm = el("span", { class: "cut nm1" }); p.air = el("span", { class: "tagl air" }); p.name.append(el("div", { class: "n" }, p.nm, p.air));
  p.line = line(0); p.pc = el("span", { class: "pc num" }); p.progress.append(el("div", { class: "pr" }, p.line, p.pc));
  p.st = el("span"); p.word = el("span", { class: "cut" }); p.state.append(el("div", { class: "s" }, p.st, p.word));
  return r;
}
function tpatch(r, x) {
  const p = r.p, s = told(x), sel = S.sel.has(x.hash), lost = !!S.trouble, waits = CHECKING.includes(x.state) || isStopped(x) || bad(x) || lost || x.progress >= 1;
  mark(r, `trow ${sel ? "sel" : ""} ${bad(x) ? "err" : ""}`); set(r, "aria-selected", String(sel)); mark(p.st, `st ${s.cls}`);
  if (p.st.dataset.of !== s.icon) { p.st.dataset.of = s.icon; p.st.replaceChildren(icon(s.icon, 17)); }
  put(p.nm, x.name); set(p.nm, "title", x.name); put(p.air, x.bolttorrent_kind === "air" ? t("air") : ""); put(p.word, s.word); set(p.word, "title", s.hint || s.word);
  const [v, kind] = part(x);
  mark(p.line, `line ${kind}`); slide(p.line, v); put(p.pc, shareWord(x, 1));
  const cell = (k, text) => { put(p[k], text || "—"); p[k].classList.toggle("no", !text); };
  cell("size", x.size > 0 ? size(x.size) : ""); cell("dlspeed", !lost && x.dlspeed > 0 ? speed(x.dlspeed) : ""); cell("upspeed", !lost && x.upspeed > 0 ? speed(x.upspeed) : ""); cell("eta", waits ? "" : eta(x.eta)); cell("ratio", num(x.ratio || 0, 2)); put(p.category, x.category || ""); set(p.category, "title", x.category || ""); cell("added_on", date(x.added_on, true)); set(p.added_on, "title", date(x.added_on));
}

// ---- choosing ----------------------------------------------------------------------------------------------

function pick(x, e) {
  const l = L.list.map((o) => o.hash), flip = () => { if (S.sel.has(x.hash)) S.sel.delete(x.hash); else S.sel.add(x.hash); };
  if (phone.matches) { if (S.many) { flip(); render(); } else show(x); return; }
  if (e.shiftKey && S.anchor) { const [a, b] = [l.indexOf(S.anchor), l.indexOf(x.hash)].sort((p, q) => p - q); S.sel = new Set(l.slice(Math.max(0, a), b + 1)); }
  else if (e.ctrlKey || e.metaKey) { flip(); S.anchor = x.hash; }
  else { if (S.look === "tablo" && S.open && S.sel.size === 1 && S.sel.has(x.hash)) { shut(); return; } S.sel = new Set([x.hash]); S.anchor = x.hash; }
  S.open = S.sel.size > 0; render();
}
function show(x) { S.sel = new Set([x.hash]); S.anchor = x.hash; S.open = true; if (phone.matches) history.pushState({ side: 1 }, ""); render(); }
function shut(fromBack) {
  const was = S.open, inside = V.side.contains(document.activeElement);
  S.open = false; S.sel.clear();
  if (phone.matches && was && !fromBack && history.state && history.state.side) history.back();
  render();
  if (inside || document.activeElement === document.body) L.nodes.get(S.anchor)?.focus({ preventScroll: true });
}
addEventListener("popstate", () => { if (S.open && V.shell) shut(true); });

// The list listens once for all its rows.
let press = null, swallow = false;
function rowEvents(list) {
  const rowOf = (e) => e.target.closest(".row, .trow"), of = (e) => (rowOf(e) || {}).of;
  list.addEventListener("click", (e) => {
    const x = of(e);
    if (!x) return;
    if (swallow) { swallow = false; return; }
    if (e.target.closest(".fix")) recheck([x]);
    else if (e.target.closest("button.st.can")) toggle([x]);
    else pick(x, e);
  });
  list.addEventListener("contextmenu", (e) => {
    const x = of(e);
    if (!x) return;
    e.preventDefault();
    if (phone.matches || touch.matches) return;
    if (!S.sel.has(x.hash)) { S.sel = new Set([x.hash]); S.anchor = x.hash; render(); }
    const r = rowOf(e), byHand = e.clientX || e.clientY;
    moreMenu(byHand ? { x: e.clientX, y: e.clientY, focus: () => r.focus({ preventScroll: true }) } : r, chosen(), !byHand);
  });
  // A finger held for half a second begins to choose several; a scroll or 10 px of moving is not holding.
  const letGo = () => { if (press) clearTimeout(press.timer); press = null; };
  list.addEventListener("pointerdown", (e) => {
    swallow = false;
    const x = of(e);
    if (!x || !phone.matches || S.many || e.pointerType === "mouse") return;
    press = { x: e.clientX, y: e.clientY, timer: setTimeout(() => { press = null; swallow = true; if (navigator.vibrate) navigator.vibrate(8); S.many = true; S.sel = new Set([x.hash]); render(); }, 500) };
  });
  list.addEventListener("pointermove", (e) => { if (press && Math.hypot(e.clientX - press.x, e.clientY - press.y) > 10) letGo(); });
  for (const k of ["pointerup", "pointercancel"]) list.addEventListener(k, letGo);
  list.addEventListener("pointerleave", () => { if (!touch.matches) render(); });
  list.addEventListener("keydown", (e) => {
    const x = of(e);
    if (!x || e.target.closest("button, input")) return;
    const i = L.list.indexOf(x), to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: L.list.length - 1, PageDown: i + 10, PageUp: i - 10 }[e.key];
    if (e.key === "Enter") { e.preventDefault(); pick(x, e); return; }
    if (to === undefined || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    const k = Math.max(0, Math.min(L.list.length - 1, to)), n = L.list[k];
    if (e.shiftKey) { S.from = S.from || x.hash; const a = L.list.findIndex((o) => o.hash === S.from); S.sel = new Set(L.list.slice(Math.min(a, k), Math.max(a, k) + 1).map((o) => o.hash)); } else { S.from = null; S.sel = new Set([n.hash]); }
    S.anchor = n.hash;
    if (!phone.matches) { const y = L.at[k], h = tall(n), extra = grid() ? 34 : 0; if (y < L.box.scrollTop) L.box.scrollTop = y; else if (y + h + extra * 2 > L.box.scrollTop + L.box.clientHeight) L.box.scrollTop = y + h + extra * 2 - L.box.clientHeight; }
    draw(); L.nodes.get(n.hash)?.focus({ preventScroll: true }); panel(); bottom();
  });
}

// ---- the details: Tablo's panel at the right, Classic's pane below, over the page on a phone -----------------------------

// What the server said of the torrent that is open, by tab.
const D = { hash: null, data: {}, timer: null };
const one = () => (S.open && S.sel.size === 1 ? [...S.sel][0] : null);
async function loadDetails() {
  clearTimeout(D.timer);
  const hash = one(), tab = S.tab;
  if (D.hash !== hash) { D.hash = hash; D.data = {}; }
  if (!hash || S.trouble) return;
  const path = { general: `torrents/properties?hash=${hash}`, trackers: `torrents/trackers?hash=${hash}`, peers: `sync/torrentPeers?hash=${hash}&rid=0`, files: `torrents/files?hash=${hash}` }[tab];
  try {
    const d = await get(path);
    if (one() !== hash || D.hash !== hash) return;
    D.data[tab] = tab === "peers" ? Object.values(d.peers || {}).sort((a, b) => b.dl_speed + b.up_speed - a.dl_speed - a.up_speed || (a.ip < b.ip ? -1 : 1)) : d;
  } catch (e) {
    if (e.message === "signed out") return;
    // Gone from the list meanwhile: the list says so by itself.
    if (one() === hash) D.data[tab] = D.data[tab] || [];
  }
  if (!V.shell) return;
  panel();
  D.timer = setTimeout(loadDetails, tab === "peers" ? 2000 : 4000);
}

// The icon that answers slides up behind the edge of its button: the copy is made, the pause is on.
function copy(label, text) {
  const b = ico("copy", label, async () => {
    try { await navigator.clipboard.writeText(text()); } catch (e) {
      // Without HTTPS a browser gives no clipboard: the old way.
      const a = el("textarea", { value: text(), style: "position:fixed;opacity:0" });
      layer().append(a); a.select(); document.execCommand("copy"); a.remove();
    }
    b.dataset.done = ""; b.setAttribute("aria-label", t("copied")); clearTimeout(b.t);
    b.t = setTimeout(() => { delete b.dataset.done; b.setAttribute("aria-label", label); }, 1600);
  }, "copy", 16);
  b.replaceChildren(el("span", { class: "swap" }, icon("copy", 16), icon("check", 16)));
  return b;
}
const kv = (k, v, act1) => el("div", { class: "kv" }, el("dt", {}, k), el("dd", {}, v), act1 || "");
const TABS = [["general", "info"], ["trackers", "server"], ["peers", "users"], ["files", "files"]];
const prio = () => [["1", t("normal")], ["6", t("high")], ["0", t("skip")]];
// A table of the pane: [word, class, width] of each column.
const cells = (columns, rows) => el("table", { class: "sheet1" }, el("colgroup", {}, columns.map(([, , w]) => el("col", { style: w ? `width:${w}px` : null }))), el("thead", {}, el("tr", {}, columns.map(([word, c]) => el("th", { scope: "col", class: c }, el("span", { class: "cut", title: word }, word))))), el("tbody", {}, rows));

// How much of a file is here; while the files are checked (`bolttorrent_check`), where the check is with it: not come to it
// yet, reading it now, or what it found.
function fileShare(f) {
  const word = { waiting: "fileWaiting", checking: "fileReading", unreadable: "fileUnreadable" }[f.bolttorrent_check];
  return word ? [t(word), f.bolttorrent_check === "unreadable" ? "red" : "t2"] : [f.priority > 0 || f.progress > 0 ? pct(f.progress) : "—", ""];
}
const trackerWord = (r) => r.msg || t(["trOff", "trNever", "trWorks", "trAsks", "trFails", "trFails", "trFails"][r.status] || "trNever");
const trackerDot = (r) => el("span", { class: `dot flat ${r.status >= 4 ? "off" : r.status === 2 ? "" : "dim"}` });
const known1 = (n) => (n === undefined || n < 0 ? "—" : String(n));

const PANES = {
  general: (x) => {
    const p = () => D.data.general || {}, of = (now, all) => (all > 0 ? t("nOf", { n: now || 0, total: all }) : String(now || 0));
    const path = () => p().save_path || x.save_path || "";
    const where = [kv(t("savePath"), T1(path, "div", { class: "mono cut", title: path() }), copy(t("copyPath"), path)), kv(t("size"), T1(() => size(p().total_size > 0 ? p().total_size : x.size))), kv(t("pieces"), T1(() => (p().pieces_num > 0 ? `${of(p().pieces_have, p().pieces_num)} × ${size(p().piece_size)}` : "—"))), kv(t("hash"), el("div", { class: "mono cut", title: x.hash }, x.hash), copy(t("copyHash"), () => x.hash))];
    const give = [kv(t("seeds"), T1(() => of(x.num_seeds, x.num_complete))), kv(t("leechers"), T1(() => of(x.num_leechs, x.num_incomplete))), kv(t("downloadedT"), T1(() => size(p().total_downloaded ?? x.downloaded))), kv(t("uploaded"), T1(() => size(p().total_uploaded ?? x.uploaded))), kv(t("ratio"), T1(() => num(x.ratio || 0, 2)))];
    const about = [kv(t("category"), x.category || "—"), kv(t("tags"), x.tags || "—"), kv(t("added"), date(x.added_on)), kv(t("created"), T1(() => date(p().creation_date) || "—")), p().comment && kv(t("comment"), p().comment)];
    if (!grid()) return [el("h3", {}, t("onDisk")), el("dl", {}, where), el("h3", {}, t("exchange")), el("dl", {}, give), el("h3", {}, t("about")), el("dl", {}, about)];
    return [el("div", { class: "have" }, el("span", {}, t("progress")), shareNode(x), T1(() => shareWord(x, 1), "span", { class: "num" })), el("div", { class: "facts" }, el("dl", {}, give), el("dl", {}, where), el("dl", {}, about))];
  },
  files: (x) => {
    const l = D.data.files || [], to = (f, v) => act(async () => { await api("torrents/filePrio", { hash: x.hash, id: String(f.index), priority: v }); f.priority = Number(v); panel(true); }), name = (f) => renameFileDialog(x.hash, f.name), now = (f) => (f.priority >= 6 ? "6" : f.priority > 0 ? "1" : "0");
    if (grid()) return cells([[t("name"), "l"], [t("progress"), "l", 180], [t("priority"), "l", 176], [t("size"), "", 96]], l.map((f) => { const [word, cls] = fileShare(f); return el("tr", { class: f.priority > 0 ? "" : "off" }, el("td", { class: "l" }, el("div", { class: "n" }, el("span", { class: "cut", title: f.name }, f.name), ico("pencil", t("rename"), () => name(f), "", 14))), el("td", { class: "l" }, el("div", { class: "pr" }, !cls && line(f.progress, f.progress >= 1 ? "seed" : ""), el("span", { class: `num ${cls}` }, word))), el("td", { class: "l" }, choose(prio(), now(f), (e) => to(f, e.target.value), t("priorityOf", { name: f.name }))), el("td", { class: "num" }, size(f.size))); }));
    return l.map((f) => { const [word, cls] = fileShare(f); return el("div", { class: `f ${f.priority > 0 ? "" : "off"}` }, el("label", { class: "fl" }, el("input", { type: "checkbox", class: "cb", checked: f.priority > 0, onchange: (e) => to(f, e.target.checked ? "1" : "0") }), el("span", { class: "who" }, el("span", { class: "cut", title: f.name }, f.name), el("small", { class: cls === "red" ? "red" : "" }, [size(f.size), f.priority >= 6 && t("highShort"), !(f.priority > 0) && t("skipShort"), cls && word].filter(Boolean).join(" · ")))), line(f.progress), el("span", { class: "pct" }, cls ? "" : word),
      ico("ellipsis", t("priorityAndName"), (e) => menu(e.currentTarget, f.name, (close) => [...prio().map(([v, w]) => mi(w, null, () => { close(); to(f, v); }, { on: now(f) === v })), sep(), mi(t("renameDots"), "pencil", () => { close(); name(f); })], byKey(e)), "", 17)); });
  },
  peers: () => {
    const l = D.data.peers;
    if (!l) return [];
    if (!l.length) return el("p", { class: "t2" }, t("nobody"));
    if (grid()) return cells([["IP", "l", 200], [t("client"), "l"], [t("conn"), "l", 110], [t("progress"), "l", 170], [t("down"), "", 110], [t("up"), "", 110]], l.map((r) => el("tr", {}, el("td", { class: "l num", title: `${r.ip}:${r.port}` }, `${r.ip}:${r.port}`), el("td", { class: "l", title: r.client }, r.client || "—"), el("td", { class: "l" }, r.connection), el("td", { class: "l" }, el("div", { class: "pr" }, line(r.progress || 0, "seed"), el("span", { class: "num" }, pct(r.progress)))), el("td", { class: "num" }, r.dl_speed > 0 ? speed(r.dl_speed) : "—"), el("td", { class: "num" }, r.up_speed > 0 ? speed(r.up_speed) : "—"))));
    return l.map((r) => el("div", { class: "f peer" }, el("div", { class: "who" }, el("div", { class: "cut", title: r.client }, r.client || r.ip), el("small", {}, [`${r.ip}:${r.port}`, r.connection, pct(r.progress)].filter(Boolean).join(" · "))), el("div", { class: "r" }, r.dl_speed > 0 && el("div", {}, `↓${NB}${speed(r.dl_speed)}`), r.up_speed > 0 && el("div", { class: "t2" }, `↑${NB}${speed(r.up_speed)}`))));
  },
  // The page shows the masked address: a personal key stays off the screen. DHT, PeX and LSD are not trackers: qBittorrent
  // writes them "** [DHT] **" and counts nobody there.
  trackers: () => {
    const l = D.data.trackers || [], own = (r) => (r.url || "").match(/^\*\* \[(.+)\] \*\*$/), address = (r) => (own(r) ? own(r)[1] : r.bolttorrent_masked_url || r.url), some = (r, n) => (own(r) ? "—" : known1(n));
    if (grid()) return cells([[t("url"), "l", 340], [t("tier"), "", 90], [t("msg"), "l"], [t("seeds"), "", 90], [t("leechers"), "", 90]], l.map((r) => el("tr", {}, el("td", { class: "l" }, el("div", { class: "n" }, trackerDot(r), el("span", { class: "cut", title: address(r) }, address(r)))), el("td", { class: "num" }, r.tier < 0 ? "—" : r.tier), el("td", { class: `l ${r.status >= 4 ? "red" : ""}`, title: trackerWord(r) }, trackerWord(r)), el("td", { class: "num" }, some(r, r.num_seeds)), el("td", { class: "num" }, some(r, r.num_leeches)))));
    return l.map((r) => el("div", { class: "f trk" }, trackerDot(r), el("div", { class: "who" }, el("div", { class: "cut", title: address(r) }, address(r)), el("small", { class: `two2 ${r.status >= 4 ? "red" : ""}`, title: trackerWord(r) }, trackerWord(r))), el("div", { class: "r t2" }, !own(r) && r.num_seeds >= 0 && r.num_leeches >= 0 ? `${r.num_seeds} / ${r.num_leeches}` : "")));
  },
};
function shareNode(x) { const [v, k] = part(x), l = line(v, k); live.panel.push(() => { const [w, c] = part(x); mark(l, `line ${c}`); slide(l, w); }); return l; }

function dockFor() {
  const now = el("span", { class: "desk" }), word = el("em"), face = el("b", {}, el("span", { class: "swap" }, icon("pause-fill", 16), icon("play-fill", 16))), go = el("button", { type: "button", class: "go press", onclick: () => toggle(chosen()) }, face, word, now);
  const bin = ico("trash", t("remove"), () => removeDialog(), "round", 18, "Delete"), test = phone.matches ? null : ico("file-check", t("recheck"), () => recheck(chosen()), "round", 18), more = ico("ellipsis", t("moreActions"), (e) => moreMenu(e.currentTarget, chosen(), byKey(e)), "round", 19);
  more.setAttribute("aria-haspopup", "menu");
  follow(() => {
    const l = chosen(), run = l.length > 0 && l.every(isStopped), d = l.reduce((n, x) => n + x.dlspeed, 0), u = l.reduce((n, x) => n + x.upspeed, 0), off = !l.length || !!S.trouble;
    go.toggleAttribute("data-run", run); put(word, t(run ? "resume" : "pause")); put(now, S.trouble ? "" : d > 0 ? `↓${NB}${speed(d)}` : u > 0 ? `↑${NB}${speed(u)}` : "");
    for (const b of [bin, test, go]) if (b) b.disabled = off;
    more.disabled = !l.length;
  });
  return [bin, test, go, more].filter(Boolean);
}

function panel(force) {
  const list = chosen(), open = S.open && list.length > 0, x = list[0], one1 = list.length === 1;
  V.body.classList.toggle("open", open); V.side.inert = !open; V.left.inert = open && phone.matches; V.bar.inert = V.left.inert;
  if (!open) { clearTimeout(D.timer); D.hash = null; D.data = {}; return; }
  if (one1 && (D.hash !== x.hash || !(S.tab in D.data)) && !D.asked) { D.asked = true; Promise.resolve().then(() => { D.asked = false; loadDetails(); }); }
  const data = D.hash === x.hash ? D.data : {}, now = S.tab === "general" ? !!(data.general || {}).comment : data[S.tab];
  const sig = JSON.stringify([one1 ? x.hash : [...S.sel], S.tab, !!S.trouble, lang, one1 && [stateLabel(x), x.name, x.category, x.tags, x.progress >= 1, x.dlspeed > 0, x.upspeed > 0, peersOf(x), x.error, (data.files || []).length, now]]);
  // A list that is being chosen from, or a menu that is open over it, is not pulled away.
  const held = !force && ((popped && popped.anchor instanceof Node && V.side.contains(popped.anchor)) || (V.side.contains(document.activeElement) && document.activeElement.tagName === "SELECT"));
  if (!force && (sig === V.side.dataset.of || held)) { again(live.panel); return; }
  const who = (one1 ? x.hash : "many") + S.tab, top = V.side.dataset.who === who && V.side.querySelector(".pane") ? V.side.querySelector(".pane").scrollTop : 0, onTab = V.side.contains(document.activeElement) && document.activeElement.getAttribute("role") === "tab";
  V.side.dataset.of = sig; V.side.dataset.who = who; scope = live.panel = [];
  const fact = (b, word) => el("div", {}, el("b", {}, b), el("span", {}, word));
  const to = (k) => { S.tab = k; panel(); loadDetails(); };
  const tabs = () => el("div", { class: "tabs", role: "tablist", onkeydown: (e) => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!d) return; e.preventDefault(); const i = TABS.findIndex(([k]) => k === S.tab); to(TABS[(i + d + TABS.length) % TABS.length][0]); V.side.querySelector('[role=tab][aria-selected="true"]').focus(); } }, TABS.map(([k, i]) => {
    const n = { files: (data.files || []).length, peers: peersOf(x), trackers: x.trackers_count || 0 }[k];
    return el("button", { type: "button", role: "tab", tabIndex: S.tab === k ? 0 : -1, "aria-selected": String(S.tab === k), onclick: () => to(k) }, grid() && [icon(i, 17), icon(`${i}-fill`, 17)].map((s, z) => { s.setAttribute("class", `f${z}`); return s; }), el("span", {}, t(k)), n > 1 && el("small", {}, n));
  }));
  const pane = (kids) => el("div", { class: "pane scroll", role: "tabpanel", "aria-label": t(S.tab) }, kids);
  const head = (word) => (phone.matches ? el("div", { class: "cap" }, el("button", { type: "button", class: "press back", onclick: () => shut() }, icon("chevron-left", 24), t("torrentsWord"))) : el("div", { class: "cap" }, el("span", { class: "cut", title: word }, word), ico("x", t("close"), () => shut(), "", 17, "Esc")));
  if (grid()) {
    V.side.replaceChildren(el("div", { class: "panel" }, el("div", { class: "phead" }, one1 ? tabs() : el("b", { class: "grow only" }, t("nSelected", { n: list.length })), one1 && el("span", { class: "who1 cut", title: x.name }, x.name), one1 && ico("pencil", t("rename"), () => renameDialog(x.hash), "", 15), ico("chevron-down", t("close"), () => shut(), "", 17, "Esc")),
      pane(one1 ? PANES[S.tab](x) : list.slice(0, 200).map((o) => el("div", { class: "ck" }, el("span", { class: `st ${told(o).cls}` }, icon(told(o).icon, 17)), el("span", { class: "cut", title: o.name }, o.name))))));
  } else if (!one1) {
    const total = list.reduce((n, o) => n + o.size, 0), left = () => list.reduce((n, o) => n + missing(o), 0), way = line(0);
    follow(() => slide(way, total ? 1 - left() / total : 0));
    V.side.replaceChildren(el("div", { class: "card panel" }, el("div", { class: "phead" }, head(t("details")), el("h1", {}, t("nSelected", { n: list.length })), el("div", { class: "nums" }, el("div", { class: "huge" }, T1(() => String(Math.floor(total ? (1 - left() / total) * 100 : 0))), el("small", {}, "%")), fact(T1(() => size(left())), t("remaining")), fact(size(total), t("sizeWord"))), way),
      el("div", { class: "pane scroll" }, list.slice(0, 200).map((o) => el("div", { class: "kv pickd" }, el("span", { class: `st ${told(o).cls}` }, icon(told(o).icon, 17)), el("div", { class: "cut", title: o.name }, o.name), T1(() => shareWord(o), "span", { class: "t2 pct" }))), list.length > 200 && el("p", { class: "t2" }, t("more", { n: list.length - 200 }))), el("div", { class: "dock" }, dockFor())));
  } else {
    const s = told(x), full = seeds(x) && x.progress >= 1, known = have(x) !== null;
    const huge = el("div", { class: "huge" }, T1(() => (full ? times(x.ratio).slice(0, -1) : known ? String(Math.floor((x.progress || 0) * 100 + 1e-6)) : "—")), known && el("small", {}, full ? "×" : "%"));
    V.side.replaceChildren(el("div", { class: "card panel" }, el("div", { class: "phead" }, head(x.category ? `${t("details")} · ${x.category}` : t("details")), el("h1", {}, x.name), el("div", { class: `now1 ${bad(x) ? "red" : ""}` }, el("i", { class: `dot ${bad(x) ? "off" : s.cls === "dim" ? "dim" : ""}` }), el("div", {}, bad(x) ? x.error || s.word : s.word, T1(() => { const o = told(x); return o.live ? ` · ${o.right}` : ""; }))), s.hint && !bad(x) && el("p", { class: "t2 why" }, s.hint),
      el("div", { class: "nums" }, huge, full ? [fact(T1(() => size(x.uploaded)), t("sentWord")), fact(size(x.size), t("sizeWord"))] : [x.dlspeed > 0 && !S.trouble && x.eta < NEVER && fact(T1(() => eta(x.eta)), t("remaining")), fact(T1(() => size(x.size * x.progress)), t("outOf", { total: size(x.size) }))], fact(String(peersOf(x)), form("peersAre", peersOf(x)))), shareNode(x), tabs()), pane(PANES[S.tab](x)), el("div", { class: "dock" }, dockFor())));
  }
  if (onTab) V.side.querySelector('[role=tab][aria-selected="true"]')?.focus();
  V.side.querySelector(".pane").scrollTop = top; again(live.panel);
}

// ---- the bars at the bottom, and all of it together ---------------------------------------------------------

function bottom() {
  const d = S.server, lost = !!S.trouble, list = chosen(), f = V.foot, none = lost ? "—" : "", inBrackets = (s) => (S.look === "classic" ? `(${s})` : s);
  put(f.n, S.all.length); put(f.size, `· ${size(S.all.reduce((n, x) => n + (x.size || 0), 0))}`); mark(f.dot, `dot ${lost || d.connection_status === "disconnected" ? "off" : d.connection_status === "connected" ? "" : "dim"}`);
  put(f.net, lost ? t("disconnected") : t(d.connection_status || "disconnected")); put(f.port, lost || !S.prefs.listen_port ? "" : `· ${t("portN", { n: S.prefs.listen_port })}`); put(f.dht, none || d.dht_nodes || 0);
  put(f.dl, none || speed(d.dl_info_speed || 0)); put(f.dls, inBrackets(size(d.dl_info_data || 0))); put(f.ul, none || speed(d.up_info_speed || 0)); put(f.uls, inBrackets(size(d.up_info_data || 0))); put(f.free, size(d.free_space_on_disk || 0));
  put(f.shown, L.list.length === S.all.length ? "" : t("nShown", { n: L.list.length }));
  if (V.go) { V.go.disabled = lost || !list.some(isStopped); V.stop.disabled = lost || !list.some((x) => !isStopped(x)); V.bin.disabled = lost || !list.length; V.more.disabled = !list.length; }
  V.picking.hidden = !S.many; V.usual.hidden = S.many; V.add.disabled = V.add2.disabled = lost;
  if (S.many) again(live.dock);
}
function render(force) {
  if (!V.shell) return;
  order(force); V.left.classList.toggle("many", S.many || S.sel.size > 1); frame();
  if (!V.hero.hidden) again(live.hero);
  // The panel first: it leaves the rest of the page less room.
  panel(); chips(); side(); box(); draw(); bottom();
  V.tag.classList.toggle("on", S.category !== null || S.tag !== null);
}

function layout() {
  unpop(); paint();
  for (const d of document.querySelectorAll("dialog, .toast")) d.remove();
  document.title = "BoltTorrent";
  const open = (f) => (e) => f(e.currentTarget, byKey(e)), menuBtn = (b) => { b.setAttribute("aria-haspopup", "menu"); return b; }, classic = S.look === "classic", wide = !phone.matches;
  V.count = el("b", { class: "grow" }); V.where = V.dot = V.caps = V.go = V.stop = V.bin = V.more = null;
  V.alarm = el("button", { class: "alarm press", type: "button", "aria-label": t("showProblems"), "data-tip": t("showProblems"), onclick: () => { S.filter = "errored"; render(true); } }, icon("triangle-alert-fill", 15), el("span"));
  V.gauge = menuBtn(ico("gauge", t("speed"), open(speedMenu), "", 19));
  V.query = el("input", { type: "search", placeholder: t("search"), "aria-label": t("search"), enterkeyhint: "search", ...plain, value: S.query, oninput: () => { S.query = V.query.value; if (L.box && wide) L.box.scrollTop = 0; render(true); }, onkeydown: (e) => { if (e.key === "Escape") { e.stopPropagation(); S.query = V.query.value = ""; V.query.blur(); render(true); } if (e.key === "ArrowDown") { e.preventDefault(); V.list.querySelector('[role="row"][tabindex="0"], .trow[tabindex="0"]')?.focus(); } } });
  V.find = el("label", { class: "find", "data-tip": t("search"), "data-key": "/" }, icon("search", 16), V.query, el("button", { class: "phone ico", type: "button", "aria-label": t("close"), onclick: (e) => { e.preventDefault(); S.query = V.query.value = ""; V.tools.classList.remove("finding"); render(true); } }, icon("x", 20)));
  const gear = ico("settings", t("settings"), () => settingsDialog(), "", 19), out = ico("log-out", t("logout"), leave, "desk", 18), look = looks();
  look.classList.add("desk");
  V.add = btn(t(classic ? "addTorrent" : "add"), "plus", () => addDialog(), classic ? "main desk" : "main pill desk");
  if (classic && wide) {
    const act1 = (word, name, f, key) => { const b = btn(word, name, f, "bare"); b.dataset.tip = word.replace("…", ""); if (key) b.dataset.key = key; return b; };
    V.go = act1(t("resume"), "play-fill", () => toggle(chosen().filter(isStopped))); V.stop = act1(t("pause"), "pause-fill", () => toggle(chosen().filter((x) => !isStopped(x)))); V.bin = act1(t("removeDots"), "trash", () => removeDialog(), "Delete"); V.more = menuBtn(ico("ellipsis", t("moreActions"), (e) => moreMenu(e.currentTarget, chosen(), byKey(e)), "", 19));
    V.caps = [el("b"), el("b")];
    V.gauge = menuBtn(el("button", { class: "speeds press", type: "button", "aria-label": t("speed"), "data-tip": t("speed"), onclick: open(speedMenu) }, ["arrow-down", "arrow-up"].map((i, k) => el("span", {}, icon(i, 14), V.caps[k]))));
    const rule = () => el("i", { class: "rule" });
    V.top = el("div", { class: "bar1" }, el("div", { class: "tile" }, icon("bolt", 23)), el("span", { class: "brand" }, "BoltTorrent"), rule(), V.add, rule(), el("div", { class: "acts" }, V.go, V.stop, V.bin, V.more), el("div", { class: "space" }), V.find, V.gauge, rule(), look, gear, out);
  } else {
    if (wide) { V.where = el("span", { class: "cut", title: location.host }); V.dot = el("span", { class: "dot" }); }
    V.top = el("div", { class: "bar1" }, ...(classic ? [el("div", { class: "tile" }, icon("bolt", 25)), el("span", { class: "brand" }, "BoltTorrent")] : [logo()]), el("div", { class: "grow" }), V.alarm, wide && el("span", { class: "where" }, V.dot, V.where), V.gauge, look, gear, out);
  }
  V.picks = el("div", { class: "bar1", hidden: true }, ico("x", t("done"), () => { S.many = false; S.sel.clear(); render(true); }, "", 21), V.count, btn(t("all"), null, () => { S.sel = new Set(L.list.map((x) => x.hash)); render(); }));
  V.chips = el("div", { class: "chips", role: "group", "aria-label": t("showWhich") }); V.tag = menuBtn(ico("tag", t("catsAndTags"), open(labelMenu), "desk"));
  const sorts = menuBtn(ico("list-filter", t("order"), open(sortMenu), "desk"));
  V.tools = el("div", { class: "tools" }, V.chips, V.tag, el("div", { class: "space desk" }), sorts, !(classic && wide) && V.find, !classic && V.add);
  V.hero = el("section", { class: "hero", "aria-label": t("speed"), hidden: classic && wide }); V.list = el("section", { class: "list" }); V.strips = el("div", { class: "strips" }); V.left = el("main", { class: "left" }, V.hero, V.tools, V.list); V.side = el("aside", { class: "side", "aria-label": t("details"), inert: true });
  V.nav = classic && wide ? el("nav", { class: "nav scroll", "aria-label": t("status") }) : null;
  V.body = el("div", { class: "body" }, V.nav, classic ? el("div", { class: "work" }, V.left, V.side) : [V.left, V.side]);
  const f = V.foot = Object.fromEntries(["n", "net", "dht", "dl", "ul", "free"].map((k) => [k, el(classic ? "b" : "span")])), rule = (c = "") => classic && el("i", { class: `rule thin ${c}` }), flow = (c, i, a, b) => el("span", { class: c }, icon(i, 14), a, b);
  for (const k of ["size", "port", "dls", "uls", "shown"]) f[k] = el("span");
  f.dot = el("i");
  V.status = el("footer", { class: "status" }, classic && wide && V.alarm, el("span", {}, t("torrentsAre"), f.n, f.size), rule(), el("span", {}, classic && f.dot, f.net, f.port), rule("less"), el("span", { class: "less" }, "DHT:", f.dht), rule(), classic ? [flow("d", "arrow-down", f.dl, f.dls), flow("u", "arrow-up", f.ul, f.uls)] : el("span", {}, el("span", {}, t("sessionIs")), icon("arrow-down", 13), f.dls, icon("arrow-up", 13), f.uls), el("i", { class: "space" }), f.shown, el("span", {}, `${t("free")}:`, f.free));
  V.add2 = btn(t("add"), "plus", () => addDialog(), "main");
  V.usual = el("div", { class: "bar2" }, ico("search", t("search"), () => { V.tools.classList.add("finding"); V.query.focus(); }, "round", 21), V.add2, menuBtn(ico("list-filter", t("orderAndFilter"), open(sortMenu), "round", 21)));
  scope = live.dock = [];
  V.picking = el("div", { class: "bar2", hidden: true }, dockFor()); V.bar = el("div", { class: "bar phone" }, V.usual, V.picking);
  V.shell = el("div", { class: `shell ${S.look}` }, el("header", { class: "title" }, V.top, V.picks), V.strips, V.body, V.status, V.bar);
  root().replaceChildren(V.shell);
  L.kind = ""; L.box = null; L.nodes.clear();
  rowEvents(V.list); hero(); render(true);
  watch.disconnect(); watch.observe(V.tools); watch.observe(V.list);
  // Words are as wide as their font: the filters are fitted again once it is here.
  if (document.fonts) document.fonts.ready.then(() => { if (V.shell) chips(true); });
}
// The filters, the bars and the rows are fitted again when their column gets another size.
let fitted = "";
const watch = new ResizeObserver(() => {
  if (!V.shell) return;
  const now = `${V.tools.clientWidth} ${V.list.clientWidth} ${phone.matches ? 0 : V.list.clientHeight}`;
  if (now === fitted) return;
  fitted = now; chips(true); again(live.hero); box(); draw();
});

// ---- the way in ------------------------------------------------------------------------------------------------

function stopAsking() { clearTimeout(S.timer); clearTimeout(D.timer); S.timer = null; S.rid = 0; }
function door() {
  stopAsking();
  // A late answer to the page that was here must not wipe what is being typed.
  if (root().querySelector(".door form")) return;
  unpop(); paint(); V.shell = null; S.open = S.many = false; S.sel.clear();
  for (const d of document.querySelectorAll("dialog")) d.remove();
  const pass = el("input", { type: "password", placeholder: t("pass"), "aria-label": t("pass"), autocomplete: "current-password", enterkeyhint: "go", oninput: () => tell("") });
  const user = field({ value: "admin", placeholder: t("user"), "aria-label": t("user"), autocomplete: "username", autocorrect: "off" }), say = el("div", { class: "say", role: "alert" }), box1 = el("label", { class: "inp" }, pass);
  const eye = ico("eye", t("showPass"), () => { const on = pass.getAttribute("type") === "password"; pass.setAttribute("type", on ? "text" : "password"); eye.replaceChildren(icon(on ? "eye-off" : "eye", 17)); eye.dataset.tip = t(on ? "hidePass" : "showPass"); eye.setAttribute("aria-label", eye.dataset.tip); }, "", 17);
  box1.append(eye);
  // The mistake goes away with the first letter typed: it has been read by then.
  const tell = (text, wrong) => { say.replaceChildren(...(text ? [icon("circle-alert", 17), el("span", {}, text)] : [])); box1.classList.toggle("bad", !!wrong); pass.setAttribute("aria-invalid", String(!!wrong)); };
  const go = submit(t("signIn"));
  const enter = async (e) => {
    e.preventDefault();
    if (go.disabled) return;
    if (!pass.value) { tell(t("typePass"), true); pass.focus(); return; }
    go.disabled = true; put(go.lastChild, t("signingIn"));
    try {
      const r = await fetch("api/v2/auth/login", { method: "POST", credentials: "same-origin", body: new URLSearchParams({ username: user.querySelector("input").value.trim(), password: pass.value }) });
      if (r.status === 403) tell(t("banned"));
      else if (!r.ok) { const wrong = (await r.text()) === "Fails."; tell(t(wrong ? "wrong" : "refused"), wrong); if (wrong) { pass.focus(); pass.select(); } }
      else { start(); return; }
    } catch (x) { tell(x instanceof TypeError ? t("lost") : x.message); }
    go.disabled = false; put(go.lastChild, t("signIn"));
  };
  root().replaceChildren(el("main", { class: "door" }, el("div", { class: "tile" }, icon("bolt", 46)), el("h1", {}, "BoltTorrent"), el("p", { class: "t2" }, t("torrentsOn", { address: location.hostname })), el("form", { novalidate: true, onsubmit: enter }, user, box1, say, go), el("p", { class: "help" }, t("forgot"))));
  if (!touch.matches) pass.focus();
}
// The page cannot begin: only the reason is shown, and it tries again.
function showTrouble(text) {
  paint(); V.shell = null;
  root().replaceChildren(el("main", { class: "door" }, el("div", { class: "tile" }, icon("bolt", 46)), el("h1", {}, "BoltTorrent"), el("p", { class: "say", role: "alert" }, text)));
  S.timer = setTimeout(boot, 5000);
}

// ---- the server's list ---------------------------------------------------------------------------------------

function merge(d) {
  // A torrent stays the same object: the rows, the panel and what is chosen point at it.
  const was = S.torrents;
  if (d.full_update) { S.torrents = {}; S.categories = {}; S.tags = []; S.server = {}; }
  for (const [h, v] of Object.entries(d.torrents || {})) S.torrents[h] = Object.assign(was[h] || {}, v, { hash: h });
  for (const h of d.torrents_removed || []) delete S.torrents[h];
  for (const h of S.sel) if (!S.torrents[h]) S.sel.delete(h);
  Object.assign(S.categories, d.categories || {});
  for (const n of d.categories_removed || []) delete S.categories[n];
  S.tags = S.tags.filter((x) => !(d.tags_removed || []).includes(x));
  for (const n of d.tags || []) if (!S.tags.includes(n)) S.tags.push(n);
  Object.assign(S.server, d.server_state || {});
  S.rid = d.rid; S.all = Object.values(S.torrents);
}
async function tick() {
  clearTimeout(S.timer);
  if (S.asking) { S.again = true; return; }
  S.asking = true;
  try {
    const d = await get(`sync/maindata?rid=${S.rid}`), back = S.trouble;
    S.trouble = "";
    merge(d);
    render();
    if (back) loadDetails();
    if (V.shell && S.look === "tablo" && Date.now() - S.pastAt > 15000) { S.pastAt = Date.now(); get("transfer/speedHistory").then((h) => { if (h && h.down) { S.past = h; if (V.shell) again(live.hero); } }, () => {}); }
  } catch (e) {
    S.asking = false;
    if (e.message === "signed out") return;
    // fetch fails with a TypeError when nobody answers; what was answered has its own words
    S.trouble = e instanceof TypeError ? t("lost") : e.message;
    render();
  }
  S.asking = false;
  if (!V.shell) return;
  if (S.again) { S.again = false; tick(); } else S.timer = setTimeout(tick, 1500);
}
// What was just asked for shows at once, not with the next round.
const refresh = () => { tick(); };

async function start() {
  try {
    S.prefs = await get("app/preferences");
    // On a server nobody has chosen one: the browser's stays.
    if (S.prefs.bolttorrent_locale_chosen !== false) await speak(S.prefs.locale);
    const look = await get("app/windowLook");
    if (look && typeof look === "object") { S.theme = look; kept("theme", JSON.stringify(look)); }
  } catch (e) {
    if (e.message === "signed out") return;
  }
  S.rid = 0;
  layout();
  tick();
}
async function boot() {
  await speak(navigator.language);
  try { S.theme = JSON.parse(kept("theme")) || {}; } catch (e) { S.theme = {}; }
  try {
    const r = await fetch("api/v2/app/version", { credentials: "same-origin" });
    if (r.status === 403) door();
    else if (r.status === 401) showTrouble(t("refused"));
    else start();
  } catch (e) {
    showTrouble(t("lost"));
  }
}

// ---- keys, the clipboard and files dropped --------------------------------------------------------------------

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !$("dialog[open]")) { if (popped) { unpop(true); return; } if (V.shell && (S.open || S.sel.size)) { shut(); return; } }
  if (!V.shell || (e.target.closest && e.target.closest("input, textarea, select, dialog, .pop"))) return;
  const mod = e.ctrlKey || e.metaKey;
  if (e.key === "Delete") removeDialog();
  else if (e.key === "/" || (mod && e.code === "KeyF")) { e.preventDefault(); if (phone.matches) V.tools.classList.add("finding"); V.query.focus(); V.query.select(); }
  else if (mod && e.code === "KeyA") { e.preventDefault(); S.sel = new Set(L.list.map((x) => x.hash)); S.open = !phone.matches; render(); }
});
document.addEventListener("paste", (e) => {
  if (!V.shell || S.trouble || e.target.closest("input, textarea") || $("dialog[open]")) return;
  const text = e.clipboardData.getData("text").trim();
  if (/^(magnet:|https?:)/i.test(text)) addDialog(text);
});
let over = null;
const uncover = () => { if (over) over.remove(); over = null; };
document.addEventListener("dragover", (e) => { if (!V.shell || S.trouble || ![...((e.dataTransfer || {}).types || [])].includes("Files")) return; e.preventDefault(); if (!over) document.body.append(over = el("div", { class: "over" }, t("letGo"))); });
document.addEventListener("dragleave", (e) => { if (!e.relatedTarget) uncover(); });
document.addEventListener("drop", (e) => {
  if (!over) return;
  e.preventDefault(); uncover();
  const l = [...e.dataTransfer.files].filter((f) => /\.torrent$/i.test(f.name));
  if (l.length) addDialog("", l); else toast(t("needTorrent"));
});
dark.addEventListener("change", () => { paint(); if (V.nav) { V.nav.dataset.of = ""; side(); } });
phone.addEventListener("change", () => { if (!V.shell) return; S.open = S.many = false; S.sel.clear(); layout(); });
addEventListener("scroll", () => { if (phone.matches && V.shell) draw(); }, { passive: true });

boot();
