// BoltTorrent's built-in Web UI: a small page over the qBittorrent-compatible WebAPI.
// No libraries, no inline code (the page is served with a strict Content-Security-Policy),
// and every value from the server goes into the page as text, never as HTML.
"use strict";

// Every string of the page. A new language is one more key here and in STATES, WAITS and STARTUP;
// app_test.js tells what it lacks, and what the page says without asking these tables.
const T = {
  en: {
    locale: "en-US", units: ["B", "KB", "MB", "GB", "TB"], second: "s",
    days: (d, h) => `${d}d ${h}h`, hours: (h, m) => `${h}h ${m}m`, minutes: (m) => `${m}m`,
    signIn: "Sign in", user: "User name", pass: "Password", wrong: "Wrong user name or password",
    banned: "Too many failed attempts: this address is banned for a while", add: "Add",
    start: "Start", stop: "Stop", remove: "Remove", recheck: "Check files", reannounce: "Announce",
    searchDht: "Search DHT", dhtSearching: "Searching the DHT for peers…", dhtWait: "Searched a moment ago. Try again in a few seconds",
    dhtRunning: "The DHT is being searched already", dhtMany: "Many torrents are being searched for already. Try again in a minute",
    dhtNoNodes: "The DHT has not found its first nodes yet. Try again in a minute",
    dhtNotSearching: "The torrent is not searching the DHT yet. Try again in a moment",
    dhtFound: (n, fresh) => (n ? `The DHT found ${n} ${n === 1 ? "peer" : "peers"}, ${fresh} new` : "The DHT found no peers"),
    search: "Filter by name", logout: "Sign out", settings: "Settings", limits: "Speed limits",
    quiet: "Quiet mode", status: "Status", categories: "Categories", tags: "Tags", all: "All",
    downloading: "Downloading", seeding: "Seeding", completed: "Completed", running: "Running",
    stopped: "Stopped", active: "Active", inactive: "Inactive", stalled: "Stalled", errored: "Errors",
    checking: "Checking", fileWaiting: "waiting", fileReading: "checking", fileUnreadable: "unreadable",
    checkPaused: "Check paused",
    restWaits: "waiting for check", restStands: "not checked yet", restChecked: "checking files",
    none: "None", name: "Name", size: "Size", progress: "Progress", state: "State", down: "Down",
    up: "Up", eta: "ETA", ratio: "Ratio", category: "Category", added: "Added", general: "General",
    trackers: "Trackers", peers: "Peers", files: "Files", savePath: "Save path", links: "Links (one a line)",
    torrentFiles: ".torrent files", startStopped: "Add stopped", skipCheck: "Skip the file check",
    sequential: "Download in order", cancel: "Cancel", save: "Save", ok: "OK",
    deleteFiles: "Also delete the downloaded files", removeOne: "Remove this torrent?",
    removeMany: (n) => `Remove ${n} torrents?`, more: (n) => `and ${n} more`,
    newCategory: "New category", catName: "Name", catFolder: "Folder (optional)",
    setCategory: "Category…", setTags: "Tags…", tagsHint: "Tags, separated by commas",
    rename: "Rename", newName: "New name", priority: "Priority", skip: "Skip", normal: "Normal",
    high: "High", dlLimit: "Download limit, KiB/s (0 = none)", upLimit: "Upload limit, KiB/s (0 = none)",
    altDl: "Quiet mode download, KiB/s", altUp: "Quiet mode upload, KiB/s",
    maxActive: "Downloads at once", ratioLimit: "Stop seeding at ratio (empty = never)",
    downloadFolder: "Download folder", startPausedPref: "Add new torrents stopped",
    dht: "DHT for downloads", lsd: "Local peer discovery", upnp: "Port forwarding (UPnP / NAT-PMP)",
    port: "Port for downloads", saved: "Saved", nothingSel: "Select a torrent to see its details",
    hash: "Info hash", comment: "Comment", created: "Created", pieces: "Pieces", seeds: "Seeds",
    leechers: "Leechers", uploaded: "Uploaded", downloadedT: "Downloaded", url: "URL", tier: "Tier",
    msg: "Message", client: "Client", conn: "Connection", air: "Air", disconnected: "Disconnected",
    connected: "Connected", firewalled: "No incoming connections", dhtNodes: "DHT nodes",
    free: "Free space", empty: "No torrents here", shown: "shown",
    keepCategory: "Different: leave as they are",
    otherTags: "Some of them have other tags as well: those stay",
    lost: "BoltTorrent doesn't answer: the list is not up to date. This page goes on by itself once it is back",
    refused: "BoltTorrent refused this page: it doesn't know the address in your browser. On the computer with BoltTorrent, look at Settings, Web UI: Server domains and Behind a reverse proxy",
  },
  ru: {
    locale: "ru-RU", units: ["Б", "КБ", "МБ", "ГБ", "ТБ"], second: "с",
    days: (d, h) => `${d} д ${h} ч`, hours: (h, m) => `${h} ч ${m} мин`, minutes: (m) => `${m} мин`,
    signIn: "Войти", user: "Имя пользователя", pass: "Пароль", wrong: "Неверное имя или пароль",
    banned: "Слишком много неудачных попыток: этот адрес временно заблокирован", add: "Добавить",
    start: "Запустить", stop: "Остановить", remove: "Убрать", recheck: "Проверить файлы",
    reannounce: "Обновить трекеры", searchDht: "Искать в DHT", dhtSearching: "Ищем пиров в DHT…",
    dhtWait: "Искали только что. Попробуйте через несколько секунд", dhtRunning: "В DHT уже ищут",
    dhtMany: "Уже ищут много раздач сразу. Попробуйте через минуту",
    dhtNoNodes: "DHT ещё не нашёл первые узлы. Попробуйте через минуту",
    dhtNotSearching: "Раздача ещё не начала искать в DHT. Попробуйте чуть позже",
    dhtFound: (n, fresh) => (n ? `DHT: ${plural(n, "найден", "найдено", "найдено")} ${n} ${plural(n, "пир", "пира", "пиров")}, ${plural(fresh, "новый", "новых", "новых")}: ${fresh}` : "DHT никого не нашёл"),
    search: "Фильтр по названию", logout: "Выйти",
    settings: "Настройки", limits: "Ограничения скорости", quiet: "Тихий режим", status: "Состояние",
    categories: "Категории", tags: "Метки", all: "Все", downloading: "Загружаются", seeding: "Раздаются",
    completed: "Завершены", running: "Запущены", stopped: "Остановлены", active: "Активные",
    inactive: "Неактивные", stalled: "Простаивают", errored: "С ошибками", none: "Без категории",
    checking: "Проверяются", fileWaiting: "ждёт", fileReading: "проверяется", fileUnreadable: "не читается",
    checkPaused: "Проверка на паузе",
    restWaits: "ждут проверки", restStands: "ещё не проверено", restChecked: "проверка файлов",
    name: "Название", size: "Размер", progress: "Готово", state: "Состояние", down: "Приём",
    up: "Отдача", eta: "Осталось", ratio: "Рейтинг", category: "Категория", added: "Добавлен",
    general: "Общее", trackers: "Трекеры", peers: "Пиры", files: "Файлы", savePath: "Папка",
    links: "Ссылки (по одной в строке)", torrentFiles: "Файлы .torrent", startStopped: "Добавить остановленными",
    skipCheck: "Не проверять файлы", sequential: "Загружать по порядку", cancel: "Отмена",
    save: "Сохранить", ok: "ОК", deleteFiles: "Удалить и скачанные файлы",
    removeOne: "Убрать этот торрент?",
    removeMany: (n) => `Убрать ${n} ${plural(n, "торрент", "торрента", "торрентов")}?`,
    more: (n) => `и ещё ${n}`, newCategory: "Новая категория", catName: "Название",
    catFolder: "Папка (необязательно)", setCategory: "Категория…", setTags: "Метки…",
    tagsHint: "Метки через запятую", rename: "Переименовать", newName: "Новое имя",
    priority: "Приоритет", skip: "Не загружать", normal: "Обычный", high: "Высокий",
    dlLimit: "Предел приёма, КБ/с (0 — без предела)", upLimit: "Предел отдачи, КБ/с (0 — без предела)",
    altDl: "Приём в тихом режиме, КБ/с", altUp: "Отдача в тихом режиме, КБ/с",
    maxActive: "Загрузок одновременно", ratioLimit: "Остановить раздачу при рейтинге (пусто — никогда)",
    downloadFolder: "Папка загрузок", startPausedPref: "Добавлять новые торренты остановленными",
    dht: "DHT для загрузок", lsd: "Поиск пиров в локальной сети", upnp: "Проброс порта (UPnP / NAT-PMP)",
    port: "Порт для загрузок", saved: "Сохранено", nothingSel: "Выберите торрент, чтобы увидеть подробности",
    hash: "Хеш", comment: "Комментарий", created: "Создан", pieces: "Части", seeds: "Сиды",
    leechers: "Личи", uploaded: "Отдано", downloadedT: "Получено", url: "Адрес", tier: "Уровень",
    msg: "Сообщение", client: "Клиент", conn: "Соединение", air: "Эфир", disconnected: "Нет связи",
    connected: "Есть связь", firewalled: "Нет входящих соединений", dhtNodes: "Узлов DHT",
    free: "Свободно", empty: "Здесь пусто", shown: "показано",
    keepCategory: "Разные: оставить как есть",
    otherTags: "У некоторых есть и другие метки: они останутся",
    lost: "BoltTorrent не отвечает: список устарел. Когда он вернётся, страница продолжит сама",
    refused: "BoltTorrent не принял эту страницу: адрес в вашем браузере ему не знаком. На компьютере с BoltTorrent проверьте Настройки, Веб-интерфейс: «Домены сервера» и «За обратным прокси»",
  },
};

function plural(n, one, few, many) {
  const d = n % 10; const h = n % 100;
  if (d === 1 && h !== 11) return one;
  return d >= 2 && d <= 4 && (h < 12 || h > 14) ? few : many;
}

// The page's language for "ru-RU" or "ru", if it has one.
const known = (locale) => Object.keys(T).find((l) => (locale || "").toLowerCase().startsWith(l.toLowerCase()));
let lang = known(navigator.language) || "en";
const t = (k) => (T[lang] && T[lang][k]) || T.en[k] || k;

const STATES = {
  en: {
    downloading: "Downloading", stalledDL: "Waiting for peers", metaDL: "Getting file list",
    forcedDL: "Downloading (forced)", queuedDL: "Queued", stoppedDL: "Stopped", checkingDL: "Checking",
    uploading: "Seeding", stalledUP: "Seeding", forcedUP: "Seeding (forced)", queuedUP: "Queued",
    stoppedUP: "Stopped", checkingUP: "Checking", error: "Error", missingFiles: "Files missing",
    moving: "Moving", checkingResumeData: "Waiting",
  },
  ru: {
    downloading: "Загружается", stalledDL: "Ждёт пиров", metaDL: "Получает список файлов",
    forcedDL: "Загружается вне очереди", queuedDL: "В очереди", stoppedDL: "Остановлен",
    checkingDL: "Проверка", uploading: "Раздаётся", stalledUP: "Раздаётся",
    forcedUP: "Раздаётся вне очереди", queuedUP: "В очереди", stoppedUP: "Остановлен",
    checkingUP: "Проверка", error: "Ошибка", missingFiles: "Нет файлов", moving: "Перенос",
    checkingResumeData: "Ждёт",
  },
};

// What a checkingResumeData one waits for (bolttorrent_waits): to be loaded at a start, or its check.
const WAITS = {
  en: { load: "Waiting to load", check: "Waiting for check" },
  // Issue #24: «загрузка» is downloading in Russian; the app opens its own list.
  ru: { load: "Ещё не открыт", check: "Ждёт проверки" },
};

// Why a stopped one is (stop_reason, issue #39): the words of the app's list, and the whole of it
// for the hint. A limit's hint has the numbers (limitHint).
const STOPS = {
  en: {
    limit: ["Limit reached"],
    user: ["Paused", "Paused by hand, or added paused"],
    pause_all: ["All paused", "Paused together with all the others"],
    session: ["Session paused", "The whole session is paused. It goes on when the session is resumed"],
    low_disk: ["Low disk space", "Too little space left on the disk. It goes on by itself once there is room"],
    partial_files: ["Not all files", "Only part of its files is in its folder. Choose in BoltTorrent whether to download the rest there"],
  },
  ru: {
    limit: ["Лимит достигнут"],
    user: ["Пауза", "Поставлен на паузу вручную или добавлен на паузе"],
    pause_all: ["Всё на паузе", "На паузе вместе с остальными"],
    session: ["Сессия на паузе", "На паузе вся сессия. Продолжится вместе с ней"],
    low_disk: ["Мало места", "На диске мало места. Продолжится сам, когда место появится"],
    partial_files: ["Не все файлы", "В папке только часть его файлов. В BoltTorrent выберите, докачать ли туда остальное"],
  },
};
const LIMITS = {
  en: {
    ratio: (a, b) => `ratio ${a} of ${b}`, time: (a, b) => `seeded ${a} of ${b}`,
    idle: (d) => `nothing sent for ${d}`, from: (c) => `from the category “${c}”`,
    changed: "The limit it stopped at has changed since",
  },
  ru: {
    ratio: (a, b) => `рейтинг ${a} из ${b}`, time: (a, b) => `раздавался ${a} из ${b}`,
    idle: (d) => `ничего не отдавал ${d}`, from: (c) => `из категории «${c}»`,
    changed: "Лимит, на котором он остановился, с тех пор изменился",
  },
};

// A long start of the download session (bolt_startup): its steps, and where the torrents are.
const STARTUP = {
  en: {
    opening: "Opening the network…", loading: "Loading torrents", checking: "Checking torrents",
    left: "left", now: "now", load: "waiting to load", check: "waiting for check",
    checkingN: "checking", ready: "ready", seeding: "seeding",
  },
  ru: {
    opening: "Открываем сеть…", loading: "Открываем торренты", checking: "Проверяем торренты",
    left: "осталось", now: "сейчас", load: "ещё не открыты", check: "ждут проверки",
    checkingN: "проверяются", ready: "готовы", seeding: "раздаются",
  },
};

// A torrent's state in words. checkingResumeData is qBittorrent's word for both a torrent not
// loaded yet at a start and one waiting for its check: bolttorrent_waits says which.
function stateLabel(x) {
  // A check paused midway starts over when resumed: what is here is not known till then.
  if (x.bolttorrent_check_paused === true) return t("checkPaused");
  const waits = (WAITS[lang] || WAITS.en)[x.bolttorrent_waits];
  if (x.state === "checkingResumeData" && waits) return waits;
  const stop = isStopped(x) && (STOPS[lang] || STOPS.en)[x.stop_reason];
  if (stop) return stop[0] + restLabel(x);
  return ((STATES[lang] || STATES.en)[x.state] || x.state) + restLabel(x);
}

const isStopped = (x) => x.state === "stoppedDL" || x.state === "stoppedUP";

// The whole reason of a state for the pointer: an error's text, why it is stopped.
function stateHint(x) {
  if (x.error) return x.error;
  if (!isStopped(x)) return "";
  if (x.stop_reason === "limit") return limitHint(x);
  return ((STOPS[lang] || STOPS.en)[x.stop_reason] || [])[1] || "";
}

// Which share limit it reached, with the numbers, and whether it is its category's.
function limitHint(x) {
  const w = LIMITS[lang] || LIMITS.en;
  const cat = S.categories[x.category] || {};
  const facts = [];
  const add = (text, own) => {
    const follows = (v) => v === undefined || v === -2;
    facts.push(follows(x[own]) && !follows(cat[own]) ? `${text} (${w.from(x.category)})` : text);
  };
  if (x.max_ratio >= 0 && x.ratio >= x.max_ratio) add(w.ratio(num(x.ratio, 2), num(x.max_ratio, 2)), "ratio_limit");
  const most = x.max_seeding_time * 60;
  if (most >= 0 && x.seeding_time >= most) add(w.time(span(x.seeding_time), span(most)), "seeding_time_limit");
  // The server does not say how long it has been idle: only that the limit is there.
  if (!facts.length && x.max_inactive_seeding_time >= 0) {
    add(w.idle(span(x.max_inactive_seeding_time * 60)), "inactive_seeding_time_limit");
  }
  const text = facts.join(", ");
  return text ? text[0].toUpperCase() + text.slice(1) : w.changed;
}

// Issue #32: it downloads what is missing while its files on the disk wait for their check, or
// while they are read: how much of them, or how far the check is.
function restLabel(x) {
  if (!(x.bolttorrent_unchecked > 0)) return "";
  const read = x.bolttorrent_unchecked_progress;
  if (typeof read === "number") {
    const far = `${num(read * 100, 0)} %`;
    return x.state === "checkingDL" ? ` ${far}` : `, ${t("restChecked")} ${far}`;
  }
  const word = x.state === "stoppedDL" || x.state === "queuedDL" ? "restStands" : "restWaits";
  return `, ${size(x.bolttorrent_unchecked)} ${t(word)}`;
}

// The files are checked (`progress` is how far the check read) or wait for a check (nothing is
// known of them yet: no percent, no time left).
const CHECKING = ["checkingUP", "checkingDL", "checkingResumeData"];

// ---- helpers --------------------------------------------------------------------------------

function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "value") e.value = v;
    else if (k === "checked") e.checked = !!v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat()) {
    if (kid === null || kid === undefined || kid === false) continue;
    e.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
  return e;
}

function num(n, digits) {
  return Number(n).toLocaleString(t("locale"), {
    maximumFractionDigits: digits, minimumFractionDigits: digits,
  });
}

function size(b) {
  if (b === undefined || b === null || b < 0) return "";
  const units = t("units");
  let i = 0;
  let v = b;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${num(v, i === 0 ? 0 : 1)} ${units[i]}`;
}

function speed(b) {
  if (!b) return "";
  return `${size(b)}/${t("second")}`;
}

function eta(s) {
  return !s || s >= 8640000 ? "∞" : span(s);
}

function span(s) {
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h >= 24) return t("days")(Math.floor(h / 24), h % 24);
  return h > 0 ? t("hours")(h, m) : t("minutes")(m);
}

function date(unix) {
  if (!unix || unix < 0) return "";
  return new Date(unix * 1000).toLocaleString(t("locale"));
}

async function api(path, params, opts) {
  const o = opts || {};
  let body;
  if (o.form) body = o.form;
  else if (params) body = new URLSearchParams(params);
  const r = await fetch(`api/v2/${path}`, {
    method: o.get ? "GET" : "POST",
    body: o.get ? undefined : body,
    credentials: "same-origin",
  });
  if (r.status === 403 && path !== "auth/login") {
    showLogin();
    throw new Error("signed out");
  }
  // not a sign-in that is missing: the request itself was taken for another site's
  if (r.status === 401) throw new Error(t("refused"));
  const text = await r.text();
  if (!r.ok) throw new Error(text || r.statusText);
  if ((r.headers.get("content-type") || "").includes("json")) return JSON.parse(text);
  return text;
}

const get = (path) => api(path, null, { get: true });

function toast(text) {
  const n = el("div", { class: "toast", role: "status" }, text);
  document.body.append(n);
  setTimeout(() => n.remove(), 3500);
}

async function act(fn) {
  try { await fn(); } catch (e) { if (e.message !== "signed out") toast(e.message); }
}

// ---- state ----------------------------------------------------------------------------------

const S = {
  rid: 0, torrents: {}, categories: {}, tags: [], server: {}, filter: "all", category: null,
  tag: null, query: "", sort: "added_on", reverse: true, selected: new Set(), anchor: null,
  tab: "general", timer: null, prefs: {}, trouble: "",
};

const root = () => document.getElementById("app");

function showLogin() {
  clearTimeout(S.timer);
  clearTimeout(detailsTimer);
  S.timer = null;
  S.rid = 0;
  // a late answer to the page that was here must not wipe what is being typed
  if (root().querySelector("form.login")) return;
  const user = el("input", { type: "text", autocomplete: "username", value: "admin" });
  const pass = el("input", { type: "password", autocomplete: "current-password" });
  const err = el("div", { class: "error", role: "alert" });
  const submit = async (ev) => {
    ev.preventDefault();
    try {
      const r = await fetch("api/v2/auth/login", {
        method: "POST", credentials: "same-origin",
        body: new URLSearchParams({ username: user.value, password: pass.value }),
      });
      if (r.status === 403) { err.textContent = t("banned"); return; }
      if (!r.ok) { err.textContent = (await r.text()) === "Fails." ? t("wrong") : t("refused"); return; }
      // Signed in, this address may be the app's window: the page is asked for again.
      if (/\/simple\/?$/.test(location.pathname)) start();
      else location.reload();
    } catch (e) { err.textContent = e.message; }
  };
  root().replaceChildren(el("form", { class: "login", onsubmit: submit },
    el("h1", {}, "BoltTorrent"),
    el("label", {}, t("user"), user),
    el("label", {}, t("pass"), pass),
    err,
    el("button", { class: "primary", type: "submit" }, t("signIn"))));
  pass.focus();
}

// The page cannot begin: only the reason is shown, and it tries again.
function showTrouble(text) {
  root().replaceChildren(el("div", { class: "login" },
    el("h1", {}, "BoltTorrent"), el("div", { class: "error", role: "alert" }, text)));
  S.timer = setTimeout(boot, 5000);
}

// ---- sync -----------------------------------------------------------------------------------

function merge(d) {
  if (d.full_update) {
    S.torrents = {}; S.categories = {}; S.tags = []; S.server = {};
  }
  for (const [h, v] of Object.entries(d.torrents || {})) S.torrents[h] = { ...(S.torrents[h] || {}), ...v, hash: h };
  for (const h of d.torrents_removed || []) { delete S.torrents[h]; S.selected.delete(h); }
  for (const [n, v] of Object.entries(d.categories || {})) S.categories[n] = v;
  for (const n of d.categories_removed || []) delete S.categories[n];
  S.tags = S.tags.filter((x) => !(d.tags_removed || []).includes(x));
  for (const n of d.tags || []) if (!S.tags.includes(n)) S.tags.push(n);
  Object.assign(S.server, d.server_state || {});
  S.rid = d.rid;
}

async function tick() {
  try {
    const d = await get(`sync/maindata?rid=${S.rid}`);
    S.trouble = "";
    merge(d);
    render();
  } catch (e) {
    if (e.message === "signed out") return;
    // fetch fails with a TypeError when nobody answers; what was answered has its own words
    S.trouble = e instanceof TypeError ? t("lost") : e.message;
    renderStatus();
  }
  S.timer = setTimeout(tick, 1500);
}

async function start() {
  try {
    S.prefs = await get("app/preferences");
    lang = known(S.prefs.locale) || lang;
    document.documentElement.lang = lang;
  } catch (e) {
    if (e.message === "signed out") return;
  }
  S.rid = 0;
  layout();
  renderDetails();
  tick();
}

// ---- layout ---------------------------------------------------------------------------------

const V = {};

function layout() {
  V.search = el("input", {
    type: "text", placeholder: t("search"), "aria-label": t("search"), value: S.query,
    oninput: () => { S.query = V.search.value.toLowerCase(); render(); },
  });
  V.quiet = el("button", { onclick: () => act(async () => { await api("transfer/toggleSpeedLimitsMode"); }) }, t("quiet"));
  const top = el("div", { class: "top" },
    el("span", { class: "brand" }, "BoltTorrent"),
    el("button", { class: "primary", onclick: addDialog }, t("add")),
    el("button", { onclick: () => bulk("torrents/start") }, t("start")),
    el("button", { onclick: () => bulk("torrents/stop") }, t("stop")),
    el("button", { class: "danger", onclick: removeDialog }, t("remove")),
    el("button", { onclick: () => bulk("torrents/recheck") }, t("recheck")),
    el("button", { onclick: () => bulk("torrents/reannounce") }, t("reannounce")),
    el("button", { onclick: searchDht }, t("searchDht")),
    el("button", { onclick: categoryDialog }, t("setCategory")),
    el("button", { onclick: tagsDialog }, t("setTags")),
    el("span", { class: "grow" }),
    V.search,
    V.quiet,
    el("button", { onclick: limitsDialog }, t("limits")),
    el("button", { onclick: settingsDialog }, t("settings")),
    el("button", { onclick: () => act(async () => { await api("auth/logout"); showLogin(); }) }, t("logout")));
  V.side = el("nav", { class: "side", "aria-label": t("status") });
  V.list = el("div", { class: "list" });
  V.details = el("section", { class: "details" });
  V.status = el("footer", { class: "status" });
  root().replaceChildren(el("div", { class: "shell" },
    top,
    el("div", { class: "main" }, V.side, el("div", { class: "center" }, V.list, V.details)),
    V.status));
}

const FILTERS = ["all", "downloading", "seeding", "completed", "running", "stopped", "active",
  "inactive", "stalled", "checking", "errored"];

function stateMatches(f, x) {
  const s = x.state;
  const dl = ["downloading", "metaDL", "stalledDL", "checkingDL", "stoppedDL", "queuedDL", "forcedDL"].includes(s);
  const ul = ["uploading", "stalledUP", "checkingUP", "queuedUP", "forcedUP"].includes(s);
  const stopped = isStopped(x);
  const active = x.dlspeed > 0 || x.upspeed > 0;
  switch (f) {
    case "downloading": return dl;
    case "seeding": return ul;
    // Issue #24: not while its files are checked (checkingUP), as the server's filter=completed.
    case "completed": return (ul && s !== "checkingUP") || s === "stoppedUP" || (s === "moving" && x.progress === 1);
    case "running": return !stopped;
    case "stopped": return stopped;
    case "active": return active;
    case "inactive": return !active;
    case "stalled": return s === "stalledUP" || s === "stalledDL";
    case "checking": return CHECKING.includes(s);
    case "errored": return s === "error" || s === "missingFiles";
    default: return true;
  }
}

function visible() {
  let list = Object.values(S.torrents).filter((x) => stateMatches(S.filter, x));
  if (S.category !== null) list = list.filter((x) => (x.category || "") === S.category);
  if (S.tag !== null) list = list.filter((x) => (x.tags ? x.tags.split(", ") : []).includes(S.tag) || (S.tag === "" && !x.tags));
  if (S.query) list = list.filter((x) => (x.name || "").toLowerCase().includes(S.query));
  const k = S.sort;
  list.sort((a, b) => {
    const x = a[k]; const y = b[k];
    const c = typeof x === "string" ? x.localeCompare(y || "", lang) : (x || 0) - (y || 0);
    return S.reverse ? -c : c;
  });
  return list;
}

function sideItem(label, count, on, onclick) {
  return el("div", { class: on ? "item on" : "item", role: "button", tabindex: "0", onclick,
    onkeydown: (e) => { if (e.key === "Enter") onclick(); } },
  el("span", {}, label), el("span", { class: "muted num" }, count));
}

function renderSide() {
  const all = Object.values(S.torrents);
  const kids = [el("h3", {}, t("status"))];
  for (const f of FILTERS) {
    const n = all.filter((x) => stateMatches(f, x)).length;
    kids.push(sideItem(t(f), n, S.filter === f, () => { S.filter = f; render(); }));
  }
  kids.push(el("h3", {}, t("categories"), el("button", { onclick: newCategoryDialog, "aria-label": t("newCategory") }, "+")));
  kids.push(sideItem(t("all"), all.length, S.category === null, () => { S.category = null; render(); }));
  kids.push(sideItem(t("none"), all.filter((x) => !x.category).length, S.category === "", () => { S.category = ""; render(); }));
  for (const c of Object.keys(S.categories).sort()) {
    kids.push(sideItem(c, all.filter((x) => x.category === c).length, S.category === c, () => { S.category = c; render(); }));
  }
  kids.push(el("h3", {}, t("tags")));
  kids.push(sideItem(t("all"), all.length, S.tag === null, () => { S.tag = null; render(); }));
  for (const g of [...S.tags].sort()) {
    kids.push(sideItem(g, all.filter((x) => (x.tags || "").split(", ").includes(g)).length, S.tag === g, () => { S.tag = g; render(); }));
  }
  V.side.replaceChildren(...kids);
}

const COLUMNS = [
  ["name", "name"], ["size", "size"], ["progress", "progress"], ["state", "state"],
  ["dlspeed", "down"], ["upspeed", "up"], ["eta", "eta"], ["ratio", "ratio"],
  ["category", "category"], ["added_on", "added"],
];

function select(hash, ev) {
  const list = visible().map((x) => x.hash);
  if (ev.shiftKey && S.anchor) {
    const a = list.indexOf(S.anchor); const b = list.indexOf(hash);
    if (a >= 0 && b >= 0) {
      if (!ev.ctrlKey) S.selected.clear();
      for (let i = Math.min(a, b); i <= Math.max(a, b); i++) S.selected.add(list[i]);
    }
  } else if (ev.ctrlKey || ev.metaKey) {
    if (S.selected.has(hash)) S.selected.delete(hash); else S.selected.add(hash);
    S.anchor = hash;
  } else {
    S.selected = new Set([hash]);
    S.anchor = hash;
  }
  render();
  renderDetails();
}

function renderList() {
  const list = visible();
  const head = el("tr", {}, COLUMNS.map(([k, label]) => el("th", {
    scope: "col",
    onclick: () => { if (S.sort === k) S.reverse = !S.reverse; else { S.sort = k; S.reverse = k !== "name"; } render(); },
  }, t(label) + (S.sort === k ? (S.reverse ? " ↓" : " ↑") : ""))));
  const rows = list.map((x) => {
    const st = stateLabel(x);
    // Its check paused midway, waiting for its check, or not opened yet and unfinished last time
    // (a finished one keeps its 100 %; of the rest the list kept no share, issue #24): nothing is
    // known of its files yet, 0 % would read as lost.
    const cut = x.bolttorrent_check_paused === true;
    // What came from the peers is here for sure, whatever the check of the rest finds.
    const rest = x.bolttorrent_unchecked > 0;
    const unknown = !rest && (cut || (x.state === "checkingResumeData" && (x.bolttorrent_waits !== "load" || !(x.progress >= 1))));
    const p = Math.round((x.progress || 0) * 1000) / 10;
    const checking = CHECKING.includes(x.state);
    const share = unknown
      ? "—"
      : [el("span", { class: checking && !rest ? "bar check" : "bar", title: `${num(p, 1)} %` }, el("i", { style: `width:${p}%` })), ` ${num(p, 1)} %`];
    return el("tr", { class: S.selected.has(x.hash) ? "sel" : "", onclick: (e) => select(x.hash, e) },
      el("td", { class: "name" }, x.name, x.bolttorrent_kind === "air" ? el("span", { class: "badge" }, t("air")) : null),
      el("td", { class: "num" }, size(x.size)),
      el("td", { class: "num" }, share),
      el("td", {}, el("span", { class: x.state === "error" || x.state === "missingFiles" ? "state err" : "state", title: stateHint(x) }, st)),
      el("td", { class: "num" }, speed(x.dlspeed)),
      el("td", { class: "num" }, speed(x.upspeed)),
      el("td", { class: "num" }, x.progress >= 1 || checking || cut ? "" : eta(x.eta)),
      el("td", { class: "num" }, num(x.ratio || 0, 2)),
      el("td", {}, x.category || ""),
      el("td", { class: "num muted" }, date(x.added_on)));
  });
  const table = el("table", {}, el("thead", {}, head), el("tbody", {}, rows));
  const scroll = V.list.scrollTop;
  V.list.replaceChildren(rows.length ? table : el("div", {}, table, el("p", { class: "muted", style: "padding:12px" }, t("empty"))));
  V.list.scrollTop = scroll;
}

function renderStatus() {
  const s = S.server;
  V.quiet.className = s.use_alt_speed_limits ? "primary" : "";
  V.quiet.setAttribute("aria-pressed", s.use_alt_speed_limits ? "true" : "false");
  if (S.trouble) {
    // speeds and counts from before it went away would look like live ones
    V.status.replaceChildren(el("span", { class: "state err", role: "alert" }, S.trouble));
    return;
  }
  // a long start's part only while there is one: the DOM would write a null as "null"
  V.status.replaceChildren(...[
    el("span", {}, `↓ ${speed(s.dl_info_speed) || "0"} (${size(s.dl_info_data)})`),
    el("span", {}, `↑ ${speed(s.up_info_speed) || "0"} (${size(s.up_info_data)})`),
    el("span", {}, t(s.connection_status || "disconnected")),
    startupPart(s.bolt_startup),
    el("span", {}, `${t("dhtNodes")}: ${s.dht_nodes || 0}`),
    el("span", {}, `${t("free")}: ${size(s.free_space_on_disk)}`),
    el("span", {}, `${visible().length} ${t("shown")}`)].filter(Boolean));
}

// The start in the status bar: its step and how far it got, with a bar; the time left, the
// torrent it is at and where the torrents are in its tooltip. Null when there is none.
function startupPart(b) {
  if (!b || typeof b !== "object") return null;
  const w = STARTUP[lang] || STARTUP.en;
  if (b.step === "opening") return el("span", { class: "startup" }, w.opening);
  const pct = Math.floor((b.progress || 0) * 100);
  const tip = [];
  if (b.eta != null) tip.push(`${eta(b.eta)} ${w.left}`);
  if (b.current) tip.push(`${w.now}: ${b.current}`);
  const counts = [["waiting_to_load", "load"], ["waiting_for_check", "check"], ["checking", "checkingN"],
    ["ready", "ready"], ["seeding", "seeding"]]
    .filter(([k]) => b[k] > 0).map(([k, word]) => `${w[word]} ${b[k]}`);
  if (counts.length) tip.push(counts.join(" · "));
  return el("span", { class: "startup", title: tip.join("\n") },
    `${w[b.step === "checking" ? "checking" : "loading"]} ${b.done} / ${b.total} · ${pct}%`,
    el("progress", { max: "1", value: String(b.progress || 0) }));
}

function render() {
  if (!V.list) return;
  renderSide();
  renderList();
  renderStatus();
}

// ---- details --------------------------------------------------------------------------------

let detailsTimer = null;

function one() {
  return S.selected.size === 1 ? [...S.selected][0] : null;
}

async function renderDetails() {
  clearTimeout(detailsTimer);
  const hash = one();
  const tabs = ["general", "trackers", "peers", "files"].map((k) => el("button", {
    class: S.tab === k ? "on" : "", role: "tab", "aria-selected": S.tab === k ? "true" : "false",
    onclick: () => { S.tab = k; renderDetails(); },
  }, t(k)));
  const pane = el("div", { class: "pane", role: "tabpanel" });
  V.details.replaceChildren(el("div", { class: "tabs", role: "tablist" }, tabs), pane);
  if (!hash) { pane.append(el("p", { class: "muted" }, t("nothingSel"))); return; }
  try {
    if (S.tab === "general") await general(hash, pane);
    else if (S.tab === "trackers") await trackers(hash, pane);
    else if (S.tab === "peers") await peers(hash, pane);
    else await files(hash, pane);
  } catch (e) {
    if (e.message !== "signed out") pane.append(el("p", { class: "muted" }, e.message));
    return;
  }
  // the details follow the list, a little slower
  detailsTimer = setTimeout(() => { if (one() === hash && S.tab !== "files") renderDetails(); }, 4000);
}

async function general(hash, pane) {
  const p = await get(`torrents/properties?hash=${hash}`);
  const x = S.torrents[hash] || {};
  const kv = [
    [t("savePath"), p.save_path], [t("hash"), hash],
    [t("size"), size(p.total_size)], [t("pieces"), `${p.pieces_have} / ${p.pieces_num} × ${size(p.piece_size)}`],
    [t("uploaded"), size(p.total_uploaded)], [t("downloadedT"), size(p.total_downloaded)],
    [t("ratio"), num(p.share_ratio, 2)], [t("seeds"), `${p.seeds} (${p.seeds_total})`],
    [t("leechers"), `${p.peers} (${p.peers_total})`], [t("added"), date(p.addition_date)],
    [t("created"), date(p.creation_date)], [t("comment"), p.comment],
    [t("category"), x.category || ""], [t("tags"), x.tags || ""],
  ];
  pane.append(el("dl", { class: "kv" }, kv.flatMap(([k, v]) => [el("dt", {}, k), el("dd", {}, v || "")])),
    el("p", {}, el("button", { onclick: () => renameDialog(hash) }, t("rename"))));
}

async function trackers(hash, pane) {
  const list = await get(`torrents/trackers?hash=${hash}`);
  pane.append(el("table", {},
    el("thead", {}, el("tr", {}, [t("url"), t("tier"), t("status"), t("seeds"), t("leechers"), t("msg")].map((h) => el("th", {}, h)))),
    el("tbody", {}, list.map((r) => el("tr", {},
      // The page shows the masked address: a personal key stays off the screen.
      el("td", {}, r.bolttorrent_masked_url || r.url), el("td", { class: "num" }, r.tier < 0 ? "" : r.tier),
      el("td", {}, ["—", "…", "✓", "…", "✗", "✗", "✗"][r.status] || ""),
      el("td", { class: "num" }, r.num_seeds < 0 ? "" : r.num_seeds),
      el("td", { class: "num" }, r.num_leeches < 0 ? "" : r.num_leeches),
      el("td", {}, r.msg))))));
}

async function peers(hash, pane) {
  const d = await get(`sync/torrentPeers?hash=${hash}&rid=0`);
  const list = Object.values(d.peers || {});
  pane.append(el("table", {},
    el("thead", {}, el("tr", {}, ["IP", t("client"), t("conn"), t("progress"), t("down"), t("up")].map((h) => el("th", {}, h)))),
    el("tbody", {}, list.map((r) => el("tr", {},
      el("td", {}, `${r.ip}:${r.port}`), el("td", {}, r.client), el("td", {}, r.connection),
      el("td", { class: "num" }, `${num((r.progress || 0) * 100, 1)} %`),
      el("td", { class: "num" }, speed(r.dl_speed)), el("td", { class: "num" }, speed(r.up_speed)))))));
}

// How much of a file is here; while the files are checked (BoltTorrent's `bolttorrent_check`),
// where the check is with it: not come to it yet, reading it now, or what it found.
function fileShare(f) {
  const word = { waiting: "fileWaiting", checking: "fileReading", unreadable: "fileUnreadable" }[f.bolttorrent_check];
  if (word) return el("span", { class: f.bolttorrent_check === "unreadable" ? "state err" : "state" }, t(word));
  return `${num(f.progress * 100, 1)} %`;
}

async function files(hash, pane) {
  const list = await get(`torrents/files?hash=${hash}`);
  const prio = (f) => {
    const s = el("select", {
      "aria-label": t("priority"),
      onchange: () => act(async () => { await api("torrents/filePrio", { hash, id: String(f.index), priority: s.value }); }),
    }, [["0", t("skip")], ["1", t("normal")], ["6", t("high")]].map(([v, l]) => el("option", { value: v }, l)));
    s.value = f.priority >= 6 ? "6" : String(f.priority);
    return s;
  };
  pane.append(el("table", {},
    el("thead", {}, el("tr", {}, [t("name"), t("size"), t("progress"), t("priority"), ""].map((h) => el("th", {}, h)))),
    el("tbody", {}, list.map((f) => el("tr", {},
      el("td", { class: "name" }, f.name), el("td", { class: "num" }, size(f.size)),
      el("td", { class: "num" }, fileShare(f)),
      el("td", {}, prio(f)),
      el("td", {}, el("button", { onclick: () => renameFileDialog(hash, f.name) }, t("rename"))))))));
}

// ---- dialogs --------------------------------------------------------------------------------

function dialog(title, body, onOk, okLabel) {
  const err = el("div", { class: "error", role: "alert" });
  const close = () => { veil.remove(); document.removeEventListener("keydown", esc); };
  const esc = (e) => { if (e.key === "Escape") close(); };
  const ok = el("button", { class: "primary", type: "submit" }, okLabel || t("ok"));
  const form = el("form", {
    class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": title,
    onsubmit: async (e) => {
      e.preventDefault();
      ok.disabled = true;
      try { await onOk(); close(); } catch (x) { if (x.message !== "signed out") err.textContent = x.message; }
      ok.disabled = false;
    },
  }, el("h2", {}, title), body, err,
  el("div", { class: "buttons" }, el("button", { type: "button", onclick: close }, t("cancel")), ok));
  const veil = el("div", { class: "veil", onclick: (e) => { if (e.target === veil) close(); } }, form);
  document.addEventListener("keydown", esc);
  document.body.append(veil);
  const first = form.querySelector("input, textarea, select");
  if (first) first.focus();
}

// The selected torrents that are on screen. A filter chosen after the selection hides some of
// them, and nothing may happen to a torrent nobody sees.
function chosen() {
  return visible().filter((x) => S.selected.has(x.hash));
}

const hashesOf = (list) => list.map((x) => x.hash).join("|");

function bulk(path) {
  const list = chosen();
  if (!list.length) return;
  act(async () => { await api(path, { hashes: hashesOf(list) }); });
}

// Asks the DHT for the peers of the chosen torrents, then tells how many it found: the entry of
// each torrent's log after the one its search began with.
function searchDht() {
  const list = chosen();
  if (!list.length) return;
  const other = { running: "dhtRunning", too_soon: "dhtWait", too_many: "dhtMany", no_nodes: "dhtNoNodes", not_searching: "dhtNotSearching" };
  act(async () => {
    const answers = Object.entries(await api("torrents/searchDht", { hashes: hashesOf(list) }));
    const asked = answers.filter(([, a]) => a.result === "started");
    if (!asked.length) {
      const [, a] = answers[0];
      toast(a.reason || t(other[a.result]));
      return;
    }
    toast(t("dhtSearching"));
    const ends = await Promise.all(asked.map(([hash, a]) => dhtEnd(hash, a.line)));
    const sum = (key) => ends.reduce((n, e) => n + (e ? e[key] : 0), 0);
    if (ends.some(Boolean)) toast(t("dhtFound")(sum("bolt_found"), sum("bolt_new")));
  });
}

async function dhtEnd(hash, line) {
  for (let i = 0; i < 90; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    const log = await get(`log/main?hash=${hash}&last_known_id=${line}&info=false&warning=false`);
    const end = log.find((l) => l.bolt_found !== undefined);
    if (end) return end;
  }
  return null;
}

function addDialog() {
  const links = el("textarea", { placeholder: "magnet:?xt=…\nhttps://…/file.torrent" });
  const file = el("input", { type: "file", accept: ".torrent,application/x-bittorrent", multiple: true });
  const usual = S.prefs.save_path || "";
  const path = el("input", { type: "text", value: usual });
  const cat = el("select", {}, el("option", { value: "" }, "—"), Object.keys(S.categories).map((c) => el("option", { value: c }, c)));
  const stopped = el("input", { type: "checkbox", checked: !!S.prefs.add_stopped_enabled });
  const skip = el("input", { type: "checkbox" });
  const seq = el("input", { type: "checkbox" });
  dialog(t("add"), el("div", {},
    el("label", {}, t("links"), links),
    el("label", {}, t("torrentFiles"), file),
    el("div", { class: "row" }, el("label", {}, t("savePath"), path), el("label", {}, t("category"), cat)),
    el("label", { class: "check" }, stopped, t("startStopped")),
    el("label", { class: "check" }, skip, t("skipCheck")),
    el("label", { class: "check" }, seq, t("sequential"))), async () => {
    const fd = new FormData();
    if (links.value.trim()) fd.append("urls", links.value.trim());
    for (const f of file.files) fd.append("torrents", f, f.name);
    // the usual folder is not sent: named, it would go before the category's own
    if (path.value.trim() && path.value.trim() !== usual) fd.append("savepath", path.value.trim());
    if (cat.value) fd.append("category", cat.value);
    fd.append("stopped", stopped.checked ? "true" : "false");
    fd.append("skip_checking", skip.checked ? "true" : "false");
    fd.append("sequentialDownload", seq.checked ? "true" : "false");
    await api("torrents/add", null, { form: fd });
  }, t("add"));
}

const NAMES_SHOWN = 5;

function removeDialog() {
  const list = chosen();
  if (!list.length) return;
  const del = el("input", { type: "checkbox" });
  const question = list.length === 1 ? t("removeOne") : t("removeMany")(list.length);
  const names = list.slice(0, NAMES_SHOWN).map((x) => el("li", {}, x.name));
  if (list.length > NAMES_SHOWN) names.push(el("li", { class: "muted" }, t("more")(list.length - NAMES_SHOWN)));
  dialog(t("remove"), el("div", {}, el("p", {}, question), el("ul", {}, names), el("label", { class: "check" }, del, t("deleteFiles"))),
    async () => {
      await api("torrents/delete", { hashes: hashesOf(list), deleteFiles: del.checked ? "true" : "false" });
      for (const x of list) S.selected.delete(x.hash);
      renderDetails();
    }, t("remove"));
}

function categoryDialog() {
  const list = chosen();
  if (!list.length) return;
  const now = list[0].category || "";
  const same = list.every((x) => (x.category || "") === now);
  // the choice is sent only when it is one: "leave as they are" has no name a category could have
  const choices = [["", t("none")], ...Object.keys(S.categories).sort().map((c) => [c, c])];
  if (!same) choices.unshift([null, t("keepCategory")]);
  const cat = el("select", {}, choices.map(([, label], i) => el("option", { value: String(i) }, label)));
  cat.value = String(same ? Math.max(0, choices.findIndex(([c]) => c === now)) : 0);
  dialog(t("category"), el("label", {}, t("category"), cat), async () => {
    const [category] = choices[Number(cat.value)];
    if (category === null || (same && category === now)) return;
    await api("torrents/setCategory", { hashes: hashesOf(list), category });
  });
}

const tagsOf = (text) => [...new Set((text || "").split(",").map((x) => x.trim()).filter(Boolean))];

function tagsDialog() {
  const list = chosen();
  if (!list.length) return;
  // what all of them have; the rest is shown as a line of words and left alone
  const each = list.map((x) => tagsOf(x.tags));
  const common = each[0].filter((g) => each.every((l) => l.includes(g)));
  const more = each.some((l) => l.length > common.length);
  const tags = el("input", { type: "text", value: common.join(", "), placeholder: t("tagsHint") });
  dialog(t("tags"), el("div", {}, el("label", {}, t("tagsHint"), tags), more ? el("p", { class: "muted" }, t("otherTags")) : null), async () => {
    const want = tagsOf(tags.value);
    const added = want.filter((g) => !common.includes(g));
    const gone = common.filter((g) => !want.includes(g));
    if (added.length) await api("torrents/addTags", { hashes: hashesOf(list), tags: added.join(",") });
    if (gone.length) await api("torrents/removeTags", { hashes: hashesOf(list), tags: gone.join(",") });
  });
}

function newCategoryDialog() {
  const name = el("input", { type: "text" });
  const folder = el("input", { type: "text" });
  dialog(t("newCategory"), el("div", {}, el("label", {}, t("catName"), name), el("label", {}, t("catFolder"), folder)),
    async () => { await api("torrents/createCategory", { category: name.value.trim(), savePath: folder.value.trim() }); });
}

function renameDialog(hash) {
  const name = el("input", { type: "text", value: (S.torrents[hash] || {}).name || "" });
  dialog(t("rename"), el("label", {}, t("newName"), name), async () => {
    await api("torrents/rename", { hash, name: name.value.trim() });
  });
}

function renameFileDialog(hash, path) {
  const parts = path.split("/");
  const name = el("input", { type: "text", value: parts[parts.length - 1] });
  dialog(t("rename"), el("label", {}, t("newName"), name), async () => {
    const newPath = [...parts.slice(0, -1), name.value.trim()].join("/");
    await api("torrents/renameFile", { hash, oldPath: path, newPath });
    renderDetails();
  });
}

async function limitsDialog() {
  await act(async () => {
    const l = await get("transfer/getSpeedLimits");
    const box = (v) => el("input", { type: "number", min: "0", value: String(Math.round((v || 0) / 1024)) });
    const dl = box(l.dl_limit); const ul = box(l.up_limit); const adl = box(l.alt_dl_limit); const aul = box(l.alt_up_limit);
    dialog(t("limits"), el("div", {},
      el("div", { class: "row" }, el("label", {}, t("dlLimit"), dl), el("label", {}, t("upLimit"), ul)),
      el("div", { class: "row" }, el("label", {}, t("altDl"), adl), el("label", {}, t("altUp"), aul))), async () => {
      const b = (i) => String(Math.max(0, Number(i.value) || 0) * 1024);
      await api("transfer/setSpeedLimits", { dl_limit: b(dl), up_limit: b(ul), alt_dl_limit: b(adl), alt_up_limit: b(aul) });
      toast(t("saved"));
    }, t("save"));
  });
}

async function settingsDialog() {
  await act(async () => {
    const p = await get("app/preferences");
    S.prefs = p;
    const folder = el("input", { type: "text", value: p.save_path || "" });
    // -1: no limit. Emptied, the box would say nothing, so the browser asks for a number.
    const limited = p.max_active_downloads > 0;
    const active = el("input", {
      type: "number", min: "1", required: limited, placeholder: "∞",
      value: limited ? String(p.max_active_downloads) : "",
    });
    const ratio = el("input", { type: "number", min: "0", step: "any", value: p.max_ratio_enabled ? String(p.max_ratio) : "" });
    const port = el("input", { type: "number", min: "0", max: "65535", value: String(p.listen_port || "") });
    const paused = el("input", { type: "checkbox", checked: !!p.add_stopped_enabled });
    const dht = el("input", { type: "checkbox", checked: !!p.dht });
    const lsd = el("input", { type: "checkbox", checked: !!p.lsd });
    const upnp = el("input", { type: "checkbox", checked: !!p.upnp });
    dialog(t("settings"), el("div", {},
      el("label", {}, t("downloadFolder"), folder),
      el("div", { class: "row" }, el("label", {}, t("maxActive"), active), el("label", {}, t("ratioLimit"), ratio)),
      el("label", {}, t("port"), port),
      el("label", { class: "check" }, paused, t("startPausedPref")),
      el("label", { class: "check" }, dht, t("dht")),
      el("label", { class: "check" }, lsd, t("lsd")),
      el("label", { class: "check" }, upnp, t("upnp"))), async () => {
      const json = {
        save_path: folder.value.trim(),
        max_ratio_enabled: ratio.value.trim() !== "",
        max_ratio: ratio.value.trim() === "" ? -1 : Number(ratio.value),
        add_stopped_enabled: paused.checked,
        dht: dht.checked, lsd: lsd.checked, upnp: upnp.checked,
      };
      if (Number(active.value) > 0) json.max_active_downloads = Number(active.value);
      if (Number(port.value) > 0) json.listen_port = Number(port.value);
      await api("app/setPreferences", { json: JSON.stringify(json) });
      toast(t("saved"));
    }, t("save"));
  });
}

document.addEventListener("keydown", (e) => {
  if (e.target.closest && e.target.closest("input, textarea, select, .dialog")) return;
  if (e.key === "Delete") removeDialog();
  if (e.key === "a" && (e.ctrlKey || e.metaKey) && V.list) {
    e.preventDefault();
    S.selected = new Set(visible().map((x) => x.hash));
    render();
  }
});

// ---- go -------------------------------------------------------------------------------------

async function boot() {
  try {
    const r = await fetch("api/v2/app/version", { credentials: "same-origin" });
    if (r.status === 403) showLogin();
    else if (r.status === 401) showTrouble(t("refused"));
    else start();
  } catch (e) {
    showTrouble(t("lost"));
  }
}

boot();
