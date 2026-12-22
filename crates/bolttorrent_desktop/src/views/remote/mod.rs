//! «Remote qBittorrent» (issue #16): a qBittorrent on a server, a NAS or a seedbox, driven
//! through its Web UI from a page of its own. The page stands in place of this computer's list,
//! under a bar in a colour nothing else has, with the server's name on it and one button back:
//! it is never in doubt whose torrents these are. Nothing on it asks this computer's engine or
//! Air (`bolttorrent_services::remote` says how the connection is kept apart), and the local
//! shortcuts rest while it is open (`AppModel::modal_open`).
//!
//! The page asks the server only while it is on screen: the list with `sync/maindata`, whose
//! answers carry what changed, and the details of the open tab. Every call runs off the
//! window's thread; sorting and filtering an answer does too (`list::derive`). An answer that
//! comes after the server was changed or left is dropped (`run`).
//!
//! `servers`: the saved servers, their form and the question about a certificate. `table`,
//! `side`, `details`: the torrents. `add`, `dialogs`, `menu`: what can be done with them.
//! `words`: every fault in plain words with what to do.

mod add;
mod bars;
mod details;
mod dialogs;
mod list;
mod menu;
mod servers;
mod side;
mod table;
mod words;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Bounds, Context, Div, Entity, FocusHandle, Focusable as _,
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, ScrollHandle,
    SharedString, Styled as _, Subscription, Task, WeakEntity, Window, deferred, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        RemoteAct, RemoteApi, RemoteAuth, RemoteConnected, RemoteEdit, RemoteFault, RemoteServer,
        RemoteServerAct, RemoteTorrent, RemoteView,
    },
    app::{AddTorrent, CloseTop, FindTorrent, PasteLink},
    i18n::{L, count},
    model::{AppModel, ToastTone},
    prefs::Look,
    theme::{self, Palette},
    views::{
        dialogs::{DialogFocus, Menus, Shown},
        tablo::anim,
    },
};

use self::{
    details::Details,
    dialogs::Ask,
    list::{Derived, Filter, Sort},
    words::said,
};

/// How often the list is asked for, unless the server says how often its own page asks.
const POLL: Duration = Duration::from_millis(1500);
/// The slowest: a server that does not answer is asked again after 2 s, then rarer up to this.
const POLL_MOST: Duration = Duration::from_secs(30);
/// While the window is hidden or minimized nothing is asked; how soon to look again.
const HIDDEN: Duration = Duration::from_secs(1);

/// The page's own colour: Air is green, Intake blue, warnings amber; another machine is violet.
fn page_tone(dark: bool) -> Hsla {
    gpui_kit::rgb(if dark { 0xa78bfa } else { 0x6d43d9 }).into()
}

/// The window's palette with the page's own colour in place of the open tab's and the accent.
fn page_palette(cx: &App) -> Palette {
    let mut p = theme::colors(cx);
    p.k = page_tone(p.dark);
    p.k_ink = if p.dark { gpui_kit::rgb(0x140f26).into() } else { gpui_kit::white() };
    p.select = p.k;
    // Classic's picked rows: a wash of the same colour, not of this computer's blue.
    p.sel = theme::mix(p.k, p.bg, if p.dark { 0.24 } else { 0.12 });
    p
}

/// What the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The saved servers and the form of one.
    Servers,
    /// The torrents of the server we are signed in to.
    Torrents,
}

/// The text boxes, made once a window is at hand.
struct Boxes {
    url: Entity<InputState>,
    name: Entity<InputState>,
    user: Entity<InputState>,
    /// The password or the key, masked; emptied when the page closes or a sign-in worked.
    secret: Entity<InputState>,
    query: Entity<InputState>,
    /// Limits in KB/s.
    down: Entity<InputState>,
    up: Entity<InputState>,
    /// A new category or tag, and the category's folder.
    fresh: Entity<InputState>,
    folder: Entity<InputState>,
    _subs: Vec<Subscription>,
}

/// Where a menu hangs: a corner of it stands at the point, the lower one when it opens upwards.
#[derive(Clone, Copy)]
struct Hook {
    at: Point<Pixels>,
    up: bool,
}

impl From<Point<Pixels>> for Hook {
    fn from(at: Point<Pixels>) -> Self {
        Self { at, up: false }
    }
}

/// Where the buttons that open a menu were last drawn, by their ids.
type Spots = Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>;

/// An open menu, where it hangs, and what closes it.
struct Hanging(Entity<PopupMenu>, Hook, #[allow(dead_code)] Subscription);

pub struct RemoteScreen {
    model: Entity<AppModel>,
    api: Arc<dyn RemoteApi>,
    /// The page was open when it was last drawn.
    open: bool,
    look: Look,
    focus: DialogFocus,
    table_focus: FocusHandle,
    boxes: Option<Boxes>,
    place: Place,
    servers: Vec<RemoteServer>,
    form: servers::Form,
    /// The name of the server being signed in to, and whether its form asked for it (else the
    /// page itself did, and says so in place of the form).
    connecting: Option<(String, bool)>,
    /// Servers not to be signed in to by the page itself: the person left them, or they did
    /// not let us in. A saved wrong password tried at every opening would get us blocked.
    held: HashSet<String>,
    /// Every sign-in, leave and close; answers of an earlier one are dropped.
    run: u64,
    view: Option<Arc<RemoteView>>,
    /// The last time nobody answered, how many times in a row.
    offline: Option<(RemoteFault, u32)>,
    poll: Option<Task<()>>,

    filter: Filter,
    sort: Sort,
    derived: Derived,
    deriving: Option<Task<()>>,
    /// The rows an action is for; the row whose details show; where Shift counts from.
    picked: HashSet<String>,
    cursor: Option<String>,
    anchor: Option<String>,
    scroll: ScrollHandle,
    side_scroll: ScrollHandle,
    table_w: f32,
    details: Details,

    add: add::Form,
    ask: Option<Ask>,
    shown: Shown<Ask>,
    ask_focus: DialogFocus,
    /// The box a question that has just opened starts in.
    ask_first: Option<FocusHandle>,
    menus: Menus,
    menu: Option<Hanging>,
    menu_gone: Option<(Entity<PopupMenu>, Hook)>,
    spots: Spots,
}

impl RemoteScreen {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        // The local list changes every second; the page cares only for its opening and the look.
        cx.observe(&model, |this, m, cx| {
            let m = m.read(cx);
            if m.remote_open != this.open || (this.open && m.look() != this.look) {
                cx.notify();
            }
        })
        .detach();
        let api = model.read(cx).backend().remote();
        Self {
            look: model.read(cx).look(),
            api,
            model,
            open: false,
            focus: DialogFocus::new(cx),
            table_focus: cx.focus_handle(),
            boxes: None,
            place: Place::Servers,
            servers: Vec::new(),
            form: servers::Form::default(),
            connecting: None,
            held: HashSet::new(),
            run: 0,
            view: None,
            offline: None,
            poll: None,
            filter: Filter::default(),
            sort: Sort::default(),
            derived: Derived::default(),
            deriving: None,
            picked: HashSet::new(),
            cursor: None,
            anchor: None,
            scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
            table_w: 0.,
            details: Details::default(),
            add: add::Form::default(),
            ask: None,
            shown: Shown::default(),
            ask_focus: DialogFocus::new(cx),
            ask_first: None,
            menus: Menus::default(),
            menu: None,
            menu_gone: None,
            spots: Spots::default(),
        }
    }

    // ---- opening and closing -----------------------------------------------------------------

    /// Made anew at every opening: their hints are in the language of the moment.
    fn make_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let one = |window: &mut Window, cx: &mut Context<Self>, hint: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let url = one(window, cx, "http://192.168.1.20:8080");
        let name = one(window, cx, L("From the address", "По адресу"));
        let user = one(window, cx, "admin");
        let secret = cx.new(|cx| InputState::new(window, cx).masked(true));
        let words = self.filter.words.clone();
        let query = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L("Search", "Найти")).default_value(words)
        });
        let down = one(window, cx, L("no limit", "без предела"));
        let up = one(window, cx, L("no limit", "без предела"));
        let fresh = one(window, cx, "");
        let folder = one(window, cx, L("The server's own", "Обычная папка сервера"));
        let mut subs = Vec::new();
        for b in [&url, &name, &user, &secret] {
            subs.push(cx.subscribe(b, |this: &mut Self, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => this.form_changed(cx),
                InputEvent::PressEnter { .. } => this.submit_form(None, cx),
                _ => {}
            }));
        }
        subs.push(cx.subscribe(&query, |this: &mut Self, q, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.filter.words = q.read(cx).value().to_string();
                this.rederive(cx);
            }
        }));
        for b in [&down, &up, &fresh, &folder] {
            subs.push(cx.subscribe(b, |this: &mut Self, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.answer(cx),
                _ => {}
            }));
        }
        self.boxes = Some(Boxes {
            url,
            name,
            user,
            secret,
            query,
            down,
            up,
            fresh,
            folder,
            _subs: subs,
        });
    }

    /// Follows the model: the page opened or closed since it was last drawn.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let (open, look) = (m.remote_open, m.look());
        self.look = look;
        if open == self.open {
            return;
        }
        self.open = open;
        self.focus.sync(open, window, cx);
        if open {
            self.make_boxes(window, cx);
            self.opened(window, cx);
        } else {
            self.closed(window, cx);
        }
    }

    fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.read_servers(cx);
        self.offline = None;
        if let Some(s) = self.api.connected() {
            // The session outlived the page: the list goes on from where it was.
            if self.view.as_ref().is_none_or(|v| v.server.id != s.id) {
                self.forget_list(window, cx);
            }
            self.run += 1;
            self.place = Place::Torrents;
            self.poll(Duration::ZERO, cx);
            crate::views::dialogs::focus_later(self.table_focus.clone(), window, cx);
            return;
        }
        self.reset_list();
        self.place = Place::Servers;
        let was = last.and_then(|id| self.servers.iter().find(|s| s.id == id).cloned());
        let first = was.clone().or_else(|| self.servers.first().cloned());
        self.load_form(first.as_ref(), window, cx);
        match was {
            // The one that was open last, with everything it takes to sign in.
            Some(s) if s.has_secret && !self.held.contains(&s.id) => {
                self.connect(RemoteEdit::from(&s), None, false, cx);
            }
            _ => self.focus_form(window, cx),
        }
    }

    /// The saved servers as they are now, and the one that was open last. The window's bar has a
    /// button for the page once there is one.
    fn read_servers(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let (servers, last) = self.api.servers();
        self.servers = servers;
        let some = !self.servers.is_empty();
        self.model.update(cx, |m, cx| {
            if m.remote_saved != some {
                m.remote_saved = some;
                cx.notify();
            }
        });
        last
    }

    fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run += 1;
        self.poll = None;
        self.deriving = None;
        self.details.stop();
        if self.connecting.take().is_some() {
            self.give_up(cx);
        }
        self.ask = None;
        (self.menu, self.menu_gone) = (None, None);
        self.menus.close();
        self.form.forget_words();
        if let Some(b) = &self.boxes {
            // A typed password does not wait in the box for the next visit.
            b.secret.clone().update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Where the keys go when what had the focus is gone (a menu, a question, the form after a
    /// sign-in): the list, or the page itself.
    pub fn home(&self) -> Option<FocusHandle> {
        self.open.then(|| match self.place {
            Place::Torrents if self.ask.is_none() && self.view.is_some() => self.table_focus.clone(),
            _ => self.focus.handle.clone(),
        })
    }

    /// Back to this computer's torrents. The session stays, unasked, until the program closes
    /// or the person leaves the server: the way back is quick.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_remote(false, cx));
    }

    /// Esc: what lies on top goes first, the page last.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.close_menu(cx);
        } else if self.menus.close() {
            cx.notify();
        } else if self.ask.is_some() {
            self.close_ask(cx);
        } else if self.connecting.is_some() {
            self.cancel_connect(cx);
        } else if self.place == Place::Servers {
            if self.form.cert.take().is_some() {
                cx.notify();
            } else if self.api.connected().is_some() {
                self.show_torrents(window, cx);
            } else {
                self.close(cx);
            }
        } else if self.in_search(window, cx) {
            self.clear_search(window, cx);
            window.focus(&self.table_focus.clone(), cx);
        } else if self.picked.len() > 1 {
            self.pick_only(self.cursor.clone(), cx);
        } else {
            self.close(cx);
        }
    }

    fn in_search(&self, window: &Window, cx: &App) -> bool {
        self.boxes
            .as_ref()
            .is_some_and(|b| b.query.read(cx).focus_handle(cx).is_focused(window))
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(b) = &self.boxes {
            b.query.clone().update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.filter.words.clear();
        self.rederive(cx);
    }

    // ---- the session -------------------------------------------------------------------------

    /// Signs in. `by_form`: the person pressed «Connect» in the form, which stays in sight.
    fn connect(
        &mut self,
        edit: RemoteEdit,
        accept: Option<String>,
        by_form: bool,
        cx: &mut Context<Self>,
    ) {
        self.run += 1;
        let run = self.run;
        self.poll = None;
        self.details.stop();
        self.form.forget_words();
        let name = if edit.name.trim().is_empty() {
            words::host(&edit.url).to_owned()
        } else {
            edit.name.trim().to_owned()
        };
        self.connecting = Some((name, by_form));
        let (id, call) = (edit.id.clone(), self.api.connect(edit, accept));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.run != run {
                    return;
                }
                this.connecting = None;
                match got {
                    Ok(c) => this.entered(c, cx),
                    Err(f) => this.not_let_in(id, f, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn entered(&mut self, c: RemoteConnected, cx: &mut Context<Self>) {
        let RemoteConnected { view, unsaved } = c;
        self.read_servers(cx);
        self.held.remove(&view.server.id);
        if self.view.as_ref().is_none_or(|v| v.server.id != view.server.id) {
            self.reset_list();
        }
        self.form.entered(&view.server);
        self.place = Place::Torrents;
        self.offline = None;
        let wait = pace(&view);
        self.set_view(view, cx);
        self.ask_details(cx);
        self.poll(wait, cx);
        if let Some(f) = unsaved {
            self.toast(said(&f, RemoteAuth::Password).line(), ToastTone::Error, cx);
        }
    }

    /// A sign-in that did not work: the form says why. The server that was open before, if any,
    /// is still there.
    fn not_let_in(&mut self, id: Option<String>, f: RemoteFault, cx: &mut Context<Self>) {
        if let Some(id) = id {
            self.held.insert(id);
        }
        self.place = Place::Servers;
        self.form.failed(f);
        cx.notify();
    }

    fn cancel_connect(&mut self, cx: &mut Context<Self>) {
        self.run += 1;
        if let Some((_, by_form)) = self.connecting.take()
            && !by_form
            && let Some(id) = self.form.id.clone()
        {
            self.held.insert(id);
        }
        self.give_up(cx);
        self.place = Place::Servers;
        cx.notify();
    }

    /// The sign-in under way comes to nothing; the server that was open before stays so.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        self.api.give_up();
        let open = self.api.connected().map(|s| s.id);
        if open.is_none() || open != self.server().map(|s| s.id.clone()) {
            // None was, or the new one let us in a moment ago.
            self.drop_session(cx);
            self.reset_list();
        }
    }

    fn drop_session(&mut self, cx: &mut Context<Self>) {
        let call = self.api.disconnect();
        cx.background_spawn(async move {
            let _ = call.await;
        })
        .detach();
    }

    /// The person leaves the server: the session ends there too.
    fn disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let server = self.server().cloned();
        self.run += 1;
        self.poll = None;
        self.drop_session(cx);
        self.forget_list(window, cx);
        if let Some(s) = &server {
            self.held.insert(s.id.clone());
        }
        self.place = Place::Servers;
        let now = server.and_then(|s| self.servers.iter().find(|x| x.id == s.id).cloned());
        self.load_form(now.as_ref(), window, cx);
        self.focus_form(window, cx);
        cx.notify();
    }

    /// The server ended the session, or will not take it any more: back to its form, which says
    /// why.
    fn thrown_out(&mut self, f: RemoteFault, cx: &mut Context<Self>) {
        let server = self.server().cloned().or_else(|| self.api.connected());
        self.run += 1;
        self.poll = None;
        self.ask = None;
        self.drop_session(cx);
        self.reset_list();
        if let Some(s) = server {
            self.held.insert(s.id.clone());
            self.form.wants = Some(Some(s));
        }
        self.place = Place::Servers;
        self.form.failed(f);
        cx.notify();
    }

    /// The server on screen.
    fn server(&self) -> Option<&RemoteServer> {
        self.view.as_ref().map(|v| &v.server)
    }

    /// Nothing of the last server is left on the page.
    fn reset_list(&mut self) {
        self.view = None;
        self.derived = Derived::default();
        self.deriving = None;
        self.filter = Filter::default();
        self.picked.clear();
        (self.cursor, self.anchor) = (None, None);
        self.details.stop();
        self.scroll.set_offset(Default::default());
        self.offline = None;
        self.form.clear_query = true;
    }

    fn forget_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_list();
        self.clear_search(window, cx);
    }

    fn show_torrents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.place = Place::Torrents;
        self.poll(Duration::ZERO, cx);
        window.focus(&self.table_focus.clone(), cx);
        cx.notify();
    }

    /// The saved servers, with the form of `of` (or of the open one).
    fn show_servers(&mut self, of: Option<RemoteServer>, window: &mut Window, cx: &mut Context<Self>) {
        // The list is not on screen: nothing is asked meanwhile.
        self.poll = None;
        self.details.stop();
        self.read_servers(cx);
        self.place = Place::Servers;
        self.load_form(of.as_ref(), window, cx);
        self.focus_form(window, cx);
        cx.notify();
    }

    // ---- asking the server -------------------------------------------------------------------

    /// Asks for the list after `first`, then again and again while the page is on screen.
    fn poll(&mut self, first: Duration, cx: &mut Context<Self>) {
        let run = self.run;
        self.poll = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut wait = first;
            loop {
                if !wait.is_zero() {
                    cx.background_executor().timer(wait).await;
                }
                let Ok(ask) = this.update(cx, |this, cx| {
                    let m = this.model.read(cx);
                    if this.run != run || !m.remote_open {
                        return None;
                    }
                    // Behind the lock or in the tray nobody looks at it.
                    let seen = m.shown && !m.win.locked;
                    let id = this
                        .server()
                        .map(|s| s.id.clone())
                        .or_else(|| this.api.connected().map(|s| s.id))?;
                    Some(seen.then(|| this.api.refresh(id)))
                }) else {
                    return;
                };
                let call = match ask {
                    None => return,
                    Some(None) => {
                        wait = HIDDEN;
                        continue;
                    }
                    Some(Some(call)) => call,
                };
                let got = call.await;
                match this.update(cx, |this, cx| (this.run == run).then(|| this.got(got, cx)).flatten()) {
                    Ok(Some(next)) => wait = next,
                    _ => return,
                }
            }
        }));
    }

    /// The list came, or did not. How long to wait before asking again; None: no more.
    fn got(&mut self, got: Result<RemoteView, RemoteFault>, cx: &mut Context<Self>) -> Option<Duration> {
        match got {
            Ok(v) => {
                self.offline = None;
                let wait = pace(&v);
                self.set_view(v, cx);
                self.ask_details(cx);
                Some(wait)
            }
            Err(f) if f.ends_session() => {
                self.thrown_out(f, cx);
                None
            }
            Err(f) => {
                let n = self.offline.as_ref().map_or(0, |o| o.1) + 1;
                self.offline = Some((f, n));
                cx.notify();
                Some((Duration::from_secs(1) * 2u32.pow(n.min(5))).min(POLL_MOST))
            }
        }
    }

    /// At once, not at the next turn: an action was done, or «Try now» was pressed.
    fn refresh_now(&mut self, cx: &mut Context<Self>) {
        if self.place == Place::Torrents {
            self.poll(Duration::ZERO, cx);
        }
    }

    fn set_view(&mut self, v: RemoteView, cx: &mut Context<Self>) {
        self.filter.keep_known(&v);
        if self.cursor.as_ref().is_some_and(|c| !v.torrents.iter().any(|t| t.hash == *c)) {
            self.cursor = None;
            self.details.stop();
        }
        self.view = Some(Arc::new(v));
        self.rederive(cx);
        cx.notify();
    }

    /// Filters and sorts what the server has, off the window's thread.
    fn rederive(&mut self, cx: &mut Context<Self>) {
        let Some(v) = self.view.clone() else {
            return;
        };
        let (f, s) = (self.filter.clone(), self.sort);
        let job = cx.background_spawn(async move { list::derive(&v, &f, s) });
        self.deriving = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let d = job.await;
            let _ = this.update(cx, |this, cx| {
                this.derived = d;
                // What the filters hide is not acted on.
                if !this.picked.is_empty() {
                    let here: HashSet<&str> = this.derived.rows.iter().map(|t| t.hash.as_str()).collect();
                    this.picked.retain(|h| here.contains(h.as_str()));
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn set_filter(&mut self, edit: impl FnOnce(&mut Filter), cx: &mut Context<Self>) {
        edit(&mut self.filter);
        self.scroll.set_offset(Default::default());
        self.rederive(cx);
    }

    // ---- the selection -----------------------------------------------------------------------

    fn index_of(&self, hash: &str) -> Option<usize> {
        self.derived.rows.iter().position(|t| t.hash == hash)
    }

    fn torrent(&self, hash: &str) -> Option<&Arc<RemoteTorrent>> {
        self.view.as_ref()?.torrents.iter().find(|t| t.hash == hash)
    }

    /// The picked rows, as they stand in the list.
    fn targets(&self) -> Vec<Arc<RemoteTorrent>> {
        self.derived
            .rows
            .iter()
            .filter(|t| self.picked.contains(&t.hash))
            .cloned()
            .collect()
    }

    fn set_cursor(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        if self.cursor != hash {
            self.cursor = hash;
            self.details.stop();
            self.ask_details_soon(cx);
        }
        cx.notify();
    }

    fn pick_only(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        self.picked = hash.iter().cloned().collect();
        self.anchor = hash.clone();
        self.set_cursor(hash, cx);
    }

    /// A click on a row: alone, Ctrl adds or takes it out, Shift picks up to it.
    fn click_row(&mut self, hash: &str, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        if shift {
            self.pick_to(hash, cx);
        } else if ctrl {
            if !self.picked.remove(hash) {
                self.picked.insert(hash.to_owned());
            }
            self.anchor = Some(hash.to_owned());
            self.set_cursor(Some(hash.to_owned()), cx);
        } else {
            self.pick_only(Some(hash.to_owned()), cx);
        }
    }

    fn pick_to(&mut self, hash: &str, cx: &mut Context<Self>) {
        let Some(to) = self.index_of(hash) else {
            return;
        };
        let from = self.anchor.as_deref().and_then(|h| self.index_of(h)).unwrap_or(to);
        self.picked = self.derived.rows[from.min(to)..=from.max(to)]
            .iter()
            .map(|t| t.hash.clone())
            .collect();
        self.anchor.get_or_insert_with(|| hash.to_owned());
        self.set_cursor(Some(hash.to_owned()), cx);
    }

    /// The arrows, Home and End.
    fn step(&mut self, to: Step, extend: bool, cx: &mut Context<Self>) {
        let n = self.derived.rows.len();
        if n == 0 {
            return;
        }
        let now = self.cursor.as_deref().and_then(|h| self.index_of(h));
        let i = match (to, now) {
            (Step::First, _) => 0,
            (Step::Last, _) => n - 1,
            (Step::Up, None) | (Step::Down, None) => 0,
            (Step::Up, Some(i)) => i.saturating_sub(1),
            (Step::Down, Some(i)) => (i + 1).min(n - 1),
        };
        let hash = self.derived.rows[i].hash.clone();
        crate::views::list::viewport::Rows::reveal(&self.scroll, i, table::row_h());
        if extend {
            self.pick_to(&hash, cx);
        } else {
            self.pick_only(Some(hash), cx);
        }
    }

    // ---- actions -----------------------------------------------------------------------------

    fn toast(&self, text: String, tone: ToastTone, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.toast(text, tone, None, None, cx);
        });
    }

    /// Something the person asked for did not work.
    fn failed(&mut self, f: RemoteFault, cx: &mut Context<Self>) {
        if f.ends_session() {
            return self.thrown_out(f, cx);
        }
        let s = said(&f, RemoteAuth::Password);
        let text = match s.detail.as_str() {
            "" => s.line(),
            d => format!("{} ({d})", s.line()),
        };
        self.toast(text, ToastTone::Error, cx);
    }

    /// Runs `act` on the server's torrents, tells `done`, and asks for the list at once.
    fn act(&mut self, hashes: Vec<String>, act: RemoteAct, done: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = self.server().map(|s| s.id.clone()).filter(|_| !hashes.is_empty()) else {
            return;
        };
        let (run, call) = (self.run, self.api.act(id, hashes, act));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.run != run {
                    return;
                }
                match got {
                    Ok(()) => {
                        if let Some(text) = done {
                            this.toast(text, ToastTone::Ok, cx);
                        }
                        this.details.stale();
                        this.refresh_now(cx);
                    }
                    Err(f) => this.failed(f, cx),
                }
            });
        })
        .detach();
    }

    /// `act` on the picked torrents that `takes` it.
    fn act_on(&mut self, act: RemoteAct, takes: impl Fn(&RemoteTorrent) -> bool, cx: &mut Context<Self>) {
        let hashes = self
            .targets()
            .iter()
            .filter(|t| takes(t))
            .map(|t| t.hash.clone())
            .collect();
        self.act(hashes, act, None, cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.act_on(RemoteAct::Start, |t| t.status.stopped() || t.status.failed(), cx);
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.act_on(RemoteAct::Stop, |t| !t.status.stopped(), cx);
    }

    /// Space: what stands goes on, else everything picked stops.
    fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.can().0 { self.start(cx) } else { self.stop(cx) }
    }

    /// Whether something picked can be started, and something stopped.
    fn can(&self) -> (bool, bool) {
        let t = self.targets();
        (
            t.iter().any(|t| t.status.stopped() || t.status.failed()),
            t.iter().any(|t| !t.status.stopped()),
        )
    }

    fn server_act(&mut self, act: RemoteServerAct, then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        let Some(id) = self.server().map(|s| s.id.clone()) else {
            return;
        };
        let (run, call) = (self.run, self.api.server_act(id, act));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.run != run {
                    return;
                }
                match got {
                    Ok(()) => {
                        then(this, cx);
                        this.refresh_now(cx);
                    }
                    Err(f) => this.failed(f, cx),
                }
            });
        })
        .detach();
    }

    // ---- what the window hands over ------------------------------------------------------------

    /// Files dropped on the page: .torrent files go into its «Add». Never to this computer.
    pub fn take_files(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        if self.place != Place::Torrents || self.view.is_none() {
            self.toast(
                L("Connect to a server first.", "Сначала подключитесь к серверу.").to_owned(),
                ToastTone::Info,
                cx,
            );
            return;
        }
        let files: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("torrent")))
            .cloned()
            .collect();
        if files.is_empty() {
            self.toast(
                L(
                    "Only .torrent files can be sent to the server.",
                    "На сервер можно отправить только .torrent-файлы.",
                )
                .to_owned(),
                ToastTone::Info,
                cx,
            );
            return;
        }
        self.open_add(Vec::new(), files, window, cx);
    }

    /// Ctrl+V outside a text box: the links in the clipboard.
    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.place != Place::Torrents || self.view.is_none() || self.ask.is_some() {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        let links = add::links_in(&text).0;
        if !links.is_empty() {
            self.open_add(links, Vec::new(), window, cx);
        }
    }

    // ---- menus -------------------------------------------------------------------------------

    /// A child of a button that opens a menu: remembers where the button stands.
    fn spot(&self, id: impl Into<SharedString>) -> AnyElement {
        let (id, spots) = (id.into(), self.spots.clone());
        gpui_kit::canvas(
            move |b, _, _| {
                spots.borrow_mut().insert(id.clone(), b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// Under the button `id` (above it, when `up`); `or`: at the pointer, had it not been drawn.
    fn under(&self, id: &str, up: bool, or: Point<Pixels>) -> Hook {
        let gap = px(4.);
        match self.spots.borrow().get(id) {
            Some(b) if up => Hook { at: gpui_kit::point(b.left(), b.top() - gap), up },
            Some(b) => Hook { at: gpui_kit::point(b.left(), b.bottom() + gap), up },
            None => Hook { at: or, up },
        }
    }

    fn hang(&mut self, menu: Entity<PopupMenu>, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let sub = cx.subscribe_in(&menu, window, |this, _, _: &gpui_kit::DismissEvent, _, cx| {
            this.close_menu(cx);
        });
        let fh = menu.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        self.menu_gone = None;
        self.menu = Some(Hanging(menu, at.into(), sub));
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(Hanging(menu, at, _)) = self.menu.take() {
            self.menu_gone = Some((menu, at));
        }
        cx.notify();
    }

    fn menu_el(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = anim::pop(window, cx, "rq-menu", self.menu.is_some());
        if v.is_none() {
            self.menu_gone = None;
        }
        let live = self.menu.as_ref().map(|m| (m.0.clone(), m.1, true));
        let gone = self.menu_gone.clone().map(|(m, at)| (m, at, false));
        let (v, (menu, at, live)) = v.zip(live.or(gone))?;
        let card = div().relative().child(menu).when(!live, |d| {
            d.child(crate::views::dialogs::inert_cover("rq-menu"))
        });
        Some(
            deferred(
                gpui_kit::anchored()
                    .position(at.at)
                    .when(at.up, |a| a.anchor(gpui_kit::Anchor::BottomLeft))
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v, false)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Up,
    Down,
    First,
    Last,
}

/// How long to wait after an answer: as the server's own page does.
fn pace(v: &RemoteView) -> Duration {
    v.transfer
        .refresh_ms
        .map_or(POLL, Duration::from_millis)
        .clamp(Duration::from_secs(1), Duration::from_secs(10))
}

/// «3 torrents» / «3 торрента».
fn torrents(n: usize) -> String {
    count(n as u64, ["torrent", "torrents"], ["торрент", "торрента", "торрентов"])
}

/// A name in the reader's quotes, or how many there are.
fn named(list: &[Arc<RemoteTorrent>]) -> String {
    match list {
        [t] => crate::views::classic::ui::quoted(&t.name),
        _ => torrents(list.len()),
    }
}

impl Render for RemoteScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        if !self.open {
            return div().into_any_element();
        }
        self.form_wishes(window, cx);
        let p = page_palette(cx);
        let body: Div = match (self.place, &self.connecting) {
            (_, Some((name, false))) => self.render_connecting(&name.clone(), &p, cx),
            (Place::Servers, _) => self.render_servers(&p, window, cx),
            (Place::Torrents, _) => self.render_torrents(&p, window, cx),
        };
        let strip = self.render_strip(&p, window, cx);
        let menu = self.menu_el(window, cx);
        let ask = self.render_ask(&p, window, cx);
        div()
            .id("remote-page")
            .debug_selector(|| "remote-page".into())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus.handle)
            .on_action(cx.listener(|this, _: &CloseTop, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &FindTorrent, window, cx| {
                if this.place == Place::Torrents
                    && this.ask.is_none()
                    && let Some(b) = &this.boxes
                {
                    let h = b.query.read(cx).focus_handle(cx);
                    window.focus(&h, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AddTorrent, window, cx| {
                if this.ask.is_none() {
                    this.open_add(Vec::new(), Vec::new(), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PasteLink, window, cx| this.paste(window, cx)))
            .child(strip)
            .child(body)
            .children(ask)
            .children(menu)
            .into_any_element()
    }
}

/// The room a card of Tablo leaves around itself; Classic's panels stand edge to edge.
fn gutter(look: Look) -> f32 {
    if look == Look::Tablo { 12. } else { 0. }
}

/// A panel of the page: Tablo's rounded card, or Classic's plain ground.
fn panel(look: Look, p: &Palette) -> Div {
    div().flex().flex_col().min_w_0().min_h_0().map(|d| match look {
        Look::Tablo => d
            .bg(p.raise)
            .border_1()
            .border_color(p.line)
            .rounded(theme::r(16.))
            .overflow_hidden(),
        Look::Classic => d.bg(p.bg),
    })
}
