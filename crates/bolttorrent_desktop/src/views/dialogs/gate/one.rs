//! One torrent of the add dialog: where it comes from, its files once they are known, what of it
//! was chosen. The dialog has one, or a list of them (`several.rs`); the folder, the category and
//! the options are the dialog's own.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashSet},
    rc::Rc,
};

use gpui_kit::{App, AsyncApp, Context, Entity, WeakEntity};

use super::{GateView, WAIT_H, files, names, opts, why_not};
use crate::{
    api::{AddRequest, Kind, Preview, Snapshot, Source},
    i18n::{L, Lf, count},
    model::{AppModel, ToastAction, ToastTone},
    views::dialogs::links,
};

/// So many links are looked for at the same time; the others wait for one of these to end.
const AT_ONCE: usize = 6;

/// An add waiting for the files of its link: what to add, the note that says the search goes on,
/// and the folder to remember once the torrent is in.
pub(super) struct Early {
    req: AddRequest,
    note: SearchNote,
    keep: Option<String>,
}

/// «Ищем файлы…», on screen until the last of the links it tells of is settled.
#[derive(Clone)]
pub(super) struct SearchNote {
    toast: u64,
    left: Rc<Cell<usize>>,
    /// «Отменить» was pressed: what is found is not added.
    off: Rc<Cell<bool>>,
}

impl SearchNote {
    /// For these links; `start`: the downloads begin as soon as they can.
    fn say(of: &[Source], start: bool, m: &mut AppModel, cx: &mut Context<AppModel>) -> Self {
        let n = of.len();
        let text = match (of, start) {
            ([one], true) => Lf!(
                "Looking for the files of “{name}”. The download starts once they are found.",
                "Ищем файлы: «{name}». Начнём, как найдутся.",
                name = links::name_of(one),
            ),
            ([one], false) => Lf!(
                "Looking for the files of “{name}”. It is added once they are found.",
                "Ищем файлы: «{name}». Добавим, как найдутся.",
                name = links::name_of(one),
            ),
            _ => Lf!(
                "Looking for the files of {links}. Each is added once they are found.",
                "Ищем файлы {links}. Добавим, как найдутся.",
                links = count(n as u64, ["link", "links"], ["ссылки", "ссылок", "ссылок"]),
            ),
        };
        let off = Rc::new(Cell::new(false));
        let stop = {
            let off = off.clone();
            ToastAction {
                label: L("Cancel", "Отменить").to_owned(),
                run: Rc::new(move |_: &mut AppModel, _: &mut Context<AppModel>| off.set(true)),
            }
        };
        // It stays: a link may be looked for for a minute.
        let toast = m.toast(text, ToastTone::Info, Some(0), Some(stop), cx);
        Self { toast, left: Rc::new(Cell::new(n)), off }
    }

    /// One of its links is settled.
    fn settle(&self, m: &mut AppModel, cx: &mut Context<AppModel>) {
        self.left.set(self.left.get().saturating_sub(1));
        if self.left.get() == 0 {
            m.dismiss(self.toast, cx);
        }
    }
}

/// The search of an early one is over: it is added, unless it was called off meanwhile.
async fn settle(
    model: &Entity<AppModel>,
    early: Early,
    found: anyhow::Result<Preview>,
    cx: &mut AsyncApp,
) {
    let Early { req, note, keep } = early;
    model.update(cx, |m, cx| note.settle(m, cx));
    if note.off.get() {
        return;
    }
    if links::add_found(model, req, found, cx).await
        && let Some(folder) = keep
    {
        // The folder chosen by hand is kept once the torrent is in.
        model.update(cx, |m, cx| m.remember_add_folder(&folder, cx));
    }
}

/// The names of the torrents in the dialog, for the answers that come late.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(super) struct Id(u64);

pub(super) struct One {
    pub(super) id: Id,
    /// None: the page that asks for one.
    pub(super) source: Option<Source>,
    pub(super) preview: Option<Rc<Preview>>,
    /// The files of `preview`, worked out once: a torrent may have thousands.
    pub(super) listed: Rc<files::Listed>,
    pub(super) finder: files::Finder,
    /// The list keeps this height: a link's files take the place that was held for them.
    pub(super) held_h: f32,
    /// Where the dialog's foot stood while its files were looked for.
    pub(super) foot: super::dialogs::Foot,
    pub(super) loading: bool,
    /// It waits for its turn to be looked for (`AT_ONCE`).
    pub(super) waits: bool,
    /// What to add once the files are found: «Скачать» was pressed before that. The search takes
    /// it along, so a new one has its own.
    early: Rc<RefCell<Option<Early>>>,
    pub(super) error: Option<String>,
    /// Its address gave a web page: the way on is to open it.
    pub(super) page: bool,
    /// The engine did not take it: why.
    pub(super) refused: Option<String>,
    pub(super) sel: BTreeSet<u32>,
    /// The torrent whose files are on screen: switching Air/Intake keeps the choice.
    last_hash: Option<String>,
    /// Drops late answers to an older question.
    req: u64,
    /// Folders opened or closed by hand (`files::Listed` says which start open).
    pub(super) toggled: HashSet<String>,
    /// Files the excluded names of the settings left out (shown as such in the tree).
    pub(super) excluded: BTreeSet<u32>,
    /// The name given to the download's own folder; None: the torrent's.
    pub(super) root_name: Option<String>,
    /// The names of the files and folders (`names.rs`).
    pub(super) names: names::Names,
    /// Ticked in the list of several.
    pub(super) on: bool,
    /// What the ticked files weigh, as the list of several says it: counted when they come and
    /// when its page is left, for a torrent may have thousands.
    pub(super) weight: u64,
    /// A line above has the same torrent.
    pub(super) double: bool,
    /// It is in the list of the window already, and brings trackers that one does not have.
    pub(super) gives: bool,
    /// Where in the window's list it stood when it was last looked for (`GateView::twin_of`).
    pub(super) twin_at: Cell<usize>,
    /// The category whose names or files it matches (issue #19); empty: none.
    pub(super) filed: String,
}

impl One {
    pub(super) fn new(id: Id, source: Option<Source>, cx: &mut Context<GateView>) -> Self {
        Self {
            id,
            source,
            preview: None,
            listed: Rc::default(),
            finder: files::Finder::default(),
            held_h: 0.,
            foot: super::dialogs::Foot::default(),
            loading: false,
            waits: false,
            early: Rc::default(),
            error: None,
            page: false,
            refused: None,
            sel: BTreeSet::new(),
            last_hash: None,
            req: 0,
            toggled: HashSet::new(),
            excluded: BTreeSet::new(),
            root_name: None,
            names: names::Names::new(cx),
            on: true,
            weight: 0,
            double: false,
            gives: false,
            twin_at: Cell::new(0),
            filed: String::new(),
        }
    }

    pub(super) fn is_link(&self) -> bool {
        matches!(self.source, Some(Source::Magnet(_) | Source::Url(_)))
    }

    /// A link that can be downloaded before its files are known. An address that may be a page
    /// has to answer first.
    pub(super) fn is_sure_link(&self) -> bool {
        self.is_link() && self.source.as_ref().is_some_and(links::surely_torrent)
    }

    /// Its files are looked for, now or in its turn.
    pub(super) fn sought(&self) -> bool {
        self.loading || self.waits
    }

    /// The sum of the ticked files.
    pub(super) fn ticked_bytes(&self) -> u64 {
        let ticked = self.listed.files.iter().filter(|f| self.sel.contains(&f.index));
        ticked.map(|f| f.length).sum()
    }

    /// Its files came: which of them are taken, what they are called, which category wants it.
    fn take(&mut self, p: Preview, kind: Kind, snap: Option<&Snapshot>) {
        let same = self.last_hash.as_deref() == Some(p.info_hash.as_str());
        self.last_hash = Some(p.info_hash.clone());
        let settings = snap.map(|s| &s.settings);
        if same {
            self.names.look_again();
        } else {
            // Another torrent: its folder and its files have their own names.
            self.root_name = None;
            let ending = settings.map_or("", |s| s.incomplete_suffix.as_str());
            self.names.reset(Some(&p), ending);
        }
        // The excluded names of Settings → Downloads leave files unticked.
        self.excluded = settings.map(|s| opts::excluded(&p, &s.adding)).unwrap_or_default();
        if !same || self.sel.is_empty() {
            // A magnet's `so=` ticks only the files it names.
            let offered: BTreeSet<u32> = match &p.select_only {
                Some(so) => so.iter().copied().collect(),
                None => p.files.iter().map(|f| f.index).collect(),
            };
            self.sel = offered.difference(&self.excluded).copied().collect();
            if self.sel.is_empty() {
                // Every file excluded: all offered ticked, the owner decides.
                self.sel = offered;
            }
        }
        self.listed = Rc::new(files::Listed::of(&p, (kind == Kind::Intake).then_some(&self.names)));
        let categories = settings.map(|s| s.categories.as_slice()).unwrap_or_default();
        self.filed = opts::auto_category(categories, &p, &self.sel).unwrap_or_default();
        self.preview = Some(Rc::new(p));
        self.weight = self.ticked_bytes();
    }
}

impl GateView {
    pub(super) fn new_id(&mut self) -> Id {
        self.last_id += 1;
        Id(self.last_id)
    }

    /// All the torrents of the dialog, in their order; the one whose page is open is among them.
    pub(super) fn ones(&self) -> impl Iterator<Item = &One> {
        let alone = self.all.is_empty().then_some(&self.one);
        let list = self.all.iter().enumerate().map(|(i, one)| {
            if self.at == Some(i) { &self.one } else { one }
        });
        alone.into_iter().chain(list)
    }

    pub(super) fn one_mut(&mut self, id: Id) -> Option<&mut One> {
        if self.one.id == id {
            return Some(&mut self.one);
        }
        self.all.iter_mut().find(|one| one.id == id)
    }

    /// Asks for the files of one (and, for Air, checks the chosen folder), or lets it wait for
    /// its turn.
    pub(super) fn load(&mut self, id: Id, cx: &mut Context<Self>) {
        let busy = self.ones().filter(|one| one.loading && one.id != id).count();
        let Some(one) = self.one_mut(id) else { return };
        if one.source.is_none() {
            return;
        }
        one.preview = None;
        one.error = None;
        one.page = false;
        one.refused = None;
        one.waits = busy >= AT_ONCE;
        if one.waits {
            return cx.notify();
        }
        self.look_for(id, cx);
    }

    fn look_for(&mut self, id: Id, cx: &mut Context<Self>) {
        let (kind, air) = (self.kind, self.kind == Kind::Air);
        let folder = self.air_folder.clone().filter(|_| air);
        let Some(one) = self.one_mut(id) else { return };
        let Some(source) = one.source.clone() else { return };
        one.req += 1;
        one.loading = true;
        one.waits = false;
        // A link's files take a while: they get the place where they were waited for, and what is
        // more of them goes upward (`dialogs::Foot`).
        one.held_h = if one.is_link() { WAIT_H } else { 0. };
        one.early = Rc::default();
        let (req, early) = (one.req, one.early.clone());
        let call = self.model.read(cx).backend().preview(source, folder, kind);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let found = call.await;
            let order = early.borrow_mut().take();
            if let Some(order) = order {
                return settle(&model, order, found, cx).await;
            }
            let _ = this.update(cx, |this, cx| this.take_found(id, req, found, cx));
        })
        .detach();
        cx.notify();
    }

    fn take_found(&mut self, id: Id, req: u64, found: anyhow::Result<Preview>, cx: &mut Context<Self>) {
        // Air only seeds: what a link gives that is no .torrent is looked at as a download.
        if self.kind == Kind::Air
            && found.as_ref().is_err_and(links::gave_a_page)
            && self.one.id == id
            && self.one.req == req
        {
            return self.set_kind(Kind::Intake, cx);
        }
        let snap = self.model.read(cx).snap.clone();
        let (kind, alone) = (self.kind, self.all.is_empty());
        let Some(one) = self.one_mut(id).filter(|one| one.req == req) else {
            return self.look_for_next(cx);
        };
        one.loading = false;
        match found {
            Ok(p) => one.take(p, kind, snap.as_deref()),
            Err(e) => {
                one.error = Some(why_not(&e));
                one.page = links::gave_a_page(&e);
            }
        }
        if alone {
            self.file_alone_by_masks(cx);
        } else {
            self.mark_doubles();
            self.settle_twin(id, cx);
            self.file_list_by_masks(cx);
        }
        self.look_for_next(cx);
        cx.notify();
    }

    fn look_for_next(&mut self, cx: &mut Context<Self>) {
        while self.ones().filter(|one| one.loading).count() < AT_ONCE {
            let Some(next) = self.ones().find(|one| one.waits).map(|one| one.id) else {
                return;
            };
            self.look_for(next, cx);
        }
    }

    /// «Скачать» before the files of these were found: the dialog lets them go, the search goes
    /// on, and each is added whole as its files come.
    pub(super) fn start_early(&mut self, ids: &[Id], cx: &mut Context<Self>) {
        let start = self.start_now;
        let keep = self.keeps_folder(cx);
        let model = self.model.clone();
        let sought: Vec<&One> = self.ones().filter(|one| ids.contains(&one.id)).collect();
        let sources: Vec<Source> = sought.iter().filter_map(|one| one.source.clone()).collect();
        if sources.is_empty() {
            return;
        }
        let note = model.update(cx, |m, cx| SearchNote::say(&sources, start, m, cx));
        let mut waiting = Vec::new();
        for one in sought {
            let Some(req) = self.request(one, cx) else { continue };
            let order = Early { req, note: note.clone(), keep: keep.then(|| self.folder.clone()) };
            if one.loading {
                *one.early.borrow_mut() = Some(order);
            } else {
                waiting.push(order);
            }
        }
        // Those whose turn had not come go on by themselves, as many at once.
        let backend = model.read(cx).backend();
        let line = Rc::new(RefCell::new(waiting.into_iter()));
        for _ in 0..AT_ONCE.min(line.borrow().len()) {
            let (line, model, backend) = (line.clone(), model.clone(), backend.clone());
            cx.spawn(async move |_: WeakEntity<Self>, cx: &mut AsyncApp| {
                loop {
                    let Some(order) = line.borrow_mut().next() else { return };
                    if order.note.off.get() {
                        let gone = Err(anyhow::anyhow!("called off"));
                        settle(&model, order, gone, cx).await;
                        continue;
                    }
                    let found = backend.preview(order.req.source.clone(), None, Kind::Intake).await;
                    settle(&model, order, found, cx).await;
                }
            })
            .detach();
        }
    }

    /// A folder chosen by hand is remembered once something went in there. Asked for when the add
    /// starts: a later dialog can turn remembering back on before a magnet is found.
    pub(super) fn keeps_folder(&self, cx: &Context<Self>) -> bool {
        self.by_hand && self.model.read(cx).prefs.remembers_download_folder()
    }

    /// What the engine is asked for `one`, a download, with the dialog's choices.
    pub(super) fn request(&self, one: &One, cx: &Context<Self>) -> Option<AddRequest> {
        let known = one.preview.as_ref();
        // Chosen here, or by the files the dialog showed: that holds ("" is none). Before the
        // files are known the engine files it by them (issue #19).
        let category = match known {
            _ if self.cat_by_hand => Some(self.category.clone()),
            Some(_) => Some(one.filed.clone()),
            None => None,
        };
        let mut opts = self.adding.options(category);
        opts.folder_name = self.root_of(one);
        opts.renames = one.names.chosen();
        // Nobody ticked them: the excluded names of the settings hold.
        opts.files_chosen = known.is_some();
        Some(AddRequest {
            source: one.source.clone()?,
            kind: Kind::Intake,
            folder: self.folder_for(one, cx),
            only_files: known
                .filter(|p| one.sel.len() != p.files.len())
                .map(|_| one.sel.iter().copied().collect()),
            start_paused: !self.start_now,
            ratio_limit: self.ratio,
            opts,
        })
    }

    /// Where `one` goes: the dialog's folder, unless its category has one of its own and nothing
    /// was chosen by hand.
    pub(super) fn folder_for(&self, one: &One, cx: &App) -> String {
        if self.all.is_empty() || self.by_hand || self.cat_by_hand || one.filed.is_empty() {
            return self.folder.clone();
        }
        let m = self.model.read(cx);
        let auto = self.adding.auto_tmm;
        let categories = m.snap.as_deref().map(|s| s.settings.categories.as_slice());
        opts::folder_of(auto, categories.unwrap_or_default(), &one.filed, &m.add_folder(auto))
    }
}
