//! How a change is saved: at once, one after another, with the toast «Сохранено · Отменить» once the engine
//! said yes.

use super::*;
use crate::views::after::After as _;

/// The saves of one file, one at a time and the newest last. The engine runs calls side by
/// side, so two quick changes could land in the wrong order and the older one win; here a save
/// asked for while another is on its way waits for it, and of those waiting only the newest
/// goes (`merge` folds a waiting one into the next, e.g. to keep a typed password).
pub(in crate::views) struct Turns<T> {
    pub(super) busy: bool,
    pub(super) next: Option<T>,
    /// The toast of the change saved last with the save on its way, and with the next one.
    pub(super) said: Option<Announce>,
    next_said: Option<Announce>,
}

impl<T> Default for Turns<T> {
    fn default() -> Self {
        Self {
            busy: false,
            next: None,
            said: None,
            next_said: None,
        }
    }
}

impl<T> Turns<T> {
    /// `v` is to be saved: it goes now (`Some`) or after the save on its way (`None`).
    pub(in crate::views) fn ask(&mut self, v: T, merge: impl FnOnce(T, T) -> T) -> Option<T> {
        if !self.busy {
            self.busy = true;
            return Some(v);
        }
        self.next = Some(match self.next.take() {
            Some(old) => merge(old, v),
            None => v,
        });
        None
    }

    /// The toast for the change `ask` was just called with.
    pub(in crate::views) fn announce(&mut self, a: Option<Announce>) {
        if self.next.is_some() {
            self.next_said = a;
        } else {
            self.said = a;
        }
    }

    /// The save on its way came back (`ok`: it was saved): the one to send next, if any (else
    /// the turn is over), and the toast to show now.
    pub(in crate::views) fn done(&mut self, ok: bool) -> (Option<T>, Option<Announce>) {
        let next = self.next.take();
        self.busy = next.is_some();
        let said = std::mem::replace(&mut self.said, self.next_said.take());
        (next, said.filter(|_| ok))
    }

    /// Whether a save is on its way (a reload now could show the value before it).
    pub(in crate::views) fn busy(&self) -> bool {
        self.busy
    }
}

/// The newer of two waiting saves (most files have nothing to keep from the older one).
pub(in crate::views) fn newest<T>(_: T, new: T) -> T {
    new
}

/// What «Отменить» runs: it saves what was there before the change.
pub(super) type Undo = Box<dyn FnOnce(&mut SettingsView, &mut Context<SettingsView>)>;

/// What a folder row does with the folder picked (or None: cleared).
pub(in crate::views) type SaveFolder = Rc<dyn Fn(&mut SettingsView, Option<String>, &mut Context<SettingsView>)>;

/// The toast of a change still on its way to the engine: the row it names and how to take the
/// change back (`announce_later`).
pub(in crate::views) struct Announce {
    pub(super) name: Option<SharedString>,
    pub(super) undo: Undo,
}

/// The change saved last: what the toast names, and how to take it back.
pub(super) struct Saved {
    pub(super) name: Option<SharedString>,
    /// The name is the whole text (no «Сохранено:» before it).
    pub(super) whole: bool,
    pub(super) undo: Option<Undo>,
    pub(super) gen_: u64,
}

/// How long the toast «Сохранено · Отменить» stays.
const SAVED_FOR: Duration = Duration::from_secs(6);

/// `fn $name(cur, from, to)`: the fields that differ between `from` and `to` are set in `cur`
/// as in `to`; the others keep what `cur` has (so «Отменить» takes back one change, not what
/// changed elsewhere meanwhile). Every field must be listed: a new one breaks the build here.
macro_rules! carry_fields {
    ($name:ident, $ty:ident { $($f:ident),* $(,)? }) => {
        fn $name(cur: &mut $ty, from: &$ty, to: &$ty) {
            let $ty { $($f: _),* } = to;
            $(
                if from.$f != to.$f {
                    cur.$f = to.$f.clone();
                }
            )*
        }
    };
}

carry_fields!(carry_app, AppSettings {
    theme,
    after_done,
    download_dir,
    interface,
    config_path,
    data_dir,
    watch_enabled,
    watch_dir,
    api_enabled,
    api_port,
    log_level,
    tray,
    start_minimized,
    start_with_windows,
    notify_done,
    keep_awake,
    disk_guard,
    disk_guard_min_gb,
    run_on_done,
    watch_dirs,
    schedule,
    rss_refresh_mins,
    notify_adapter,
    resolve_peer_countries,
    resolve_peer_hosts,
    eta_seconds,
    behaviour,
});

carry_fields!(carry_engine, EngineOptions {
    peer_limit_global,
    peer_limit_default,
    max_active_seeds,
    default_seed_time_mins,
    move_completed_to,
    blocklist,
    intake_proxy,
});

/// `carry_fields` for a struct the engine keeps as JSON (`AddingSettings`, `ShareSettings`,
/// `PeerRules`, …): `cur` with the top-level fields that differ between `from` and `to` as in
/// `to`.
pub(in crate::views) fn carry<T: Serialize + DeserializeOwned + Clone>(cur: &T, from: &T, to: &T) -> T {
    use serde_json::Value;
    let (Ok(Value::Object(mut c)), Ok(Value::Object(f)), Ok(Value::Object(t))) = (
        serde_json::to_value(cur),
        serde_json::to_value(from),
        serde_json::to_value(to),
    ) else {
        return to.clone();
    };
    for (k, v) in t {
        if f.get(&k) != Some(&v) {
            c.insert(k, v);
        }
    }
    serde_json::from_value(Value::Object(c)).unwrap_or_else(|_| to.clone())
}

impl SettingsView {
    /// The app's settings as they are now, with some changed («Отменить» puts the fields that
    /// changed back).
    pub(super) fn edit_app(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut AppSettings)) {
        let old = self.app(cx);
        let saved = self.model.update(cx, |m, cx| {
            m.save_app_settings(
                L(
                    "Couldn't save the settings",
                    "Не удалось сохранить настройки",
                ),
                edit,
                cx,
            )
        });
        self.app_saved(old, saved, cx);
    }

    /// The app's settings were saved over `old`: «Отменить» puts back what changed. (Apart
    /// from `edit_app`: a closure made in a generic fn would make the next call generic again.)
    fn app_saved(
        &mut self,
        old: Option<AppSettings>,
        saved: Saving,
        cx: &mut Context<Self>,
    ) {
        if let (Some(old), Some(new)) = (old, self.app(cx))
            && old != new
        {
            self.saved_when(
                saved.ok(),
                move |this, cx| this.edit_app(cx, move |a| carry_app(a, &new, &old)),
                cx,
            );
        }
    }

    /// `saveEngine`: set_engine_options takes every option, read at call time («Отменить» puts
    /// the options that changed back).
    pub(super) fn save_engine(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut EngineOptions),
    ) {
        let what = what.to_owned();
        let old = self.model.read(cx).engine_options_now();
        let w = what.clone();
        let saved = self
            .model
            .update(cx, |m, cx| m.save_engine_options(w, edit, cx));
        self.engine_saved(what, old, saved, cx);
    }

    /// The engine options were saved over `old`: «Отменить» puts back what changed.
    fn engine_saved(
        &mut self,
        what: String,
        old: Option<EngineOptions>,
        saved: Saving,
        cx: &mut Context<Self>,
    ) {
        let new = self.model.read(cx).engine_options_now();
        if let (Some(old), Some(new)) = (old, new)
            && old != new
        {
            self.saved_when(
                saved.ok(),
                move |this, cx| this.save_engine(&what, cx, move |o| carry_engine(o, &new, &old)),
                cx,
            );
        }
    }

    /// Changes the engine's settings with one of its calls (`AppModel::save_engine_settings`:
    /// `shown` is what the rows show meanwhile); `undo` is what «Отменить» runs.
    pub(in crate::views) fn change_engine(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        shown: impl Fn(&mut EngineSettings) + 'static,
        call: impl FnOnce(&dyn crate::api::Backend) -> crate::api::Call<()> + 'static,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let saved = self.model.update(cx, |m, cx| {
            m.save_engine_settings(Lane::Settings, what, shown, call, cx)
        });
        self.saved_when(saved.ok(), undo, cx);
    }

    /// A change was saved: the toast «Сохранено: <row> · Отменить» comes for 6 s, named after
    /// the row pressed last (or the box left), and `undo` waits for «Отменить» (it saves what
    /// was there before; that save shows no toast). For what is saved at once; a change sent to
    /// the engine or a service goes through `saved_when`.
    pub(in crate::views) fn saved(
        &mut self,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let a = self.announce_later(Box::new(undo));
        self.say(a, cx);
    }

    /// `saved` for a change on its way: the toast comes once `done` says it was saved. A failed
    /// one has the toast of its own that says why.
    pub(in crate::views) fn saved_when(
        &mut self,
        done: impl Future<Output = bool> + 'static,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let a = self.announce_later(Box::new(undo));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if done.await {
                let _ = this.update(cx, |this, cx| this.say(a, cx));
            }
        })
        .detach();
    }

    /// The toast for a change just sent, named after the row pressed. None for a change that
    /// «Отменить» makes, and during «Вернуть всё», which keeps the undo for its own toast.
    pub(in crate::views) fn announce_later(&mut self, undo: Undo) -> Option<Announce> {
        if self.undoing {
            return None;
        }
        self.saved_gen += 1;
        if let Some(b) = self.bulk.as_mut() {
            b.undos.push(undo);
            return None;
        }
        Some(Announce {
            name: ui::take_touched(),
            undo,
        })
    }

    /// Shows the toast of a change that was saved.
    pub(in crate::views) fn say(&mut self, a: Option<Announce>, cx: &mut Context<Self>) {
        if let Some(a) = a {
            self.show_saved(a.name, false, a.undo, cx);
        }
    }

    /// The toast «Сохранено: <name> · Отменить» (`whole`: «<name> · Отменить») for 6 s;
    /// «Отменить» runs `undo`.
    pub(super) fn show_saved(
        &mut self,
        name: Option<SharedString>,
        whole: bool,
        undo: Undo,
        cx: &mut Context<Self>,
    ) {
        self.saved_gen += 1;
        let gen_ = self.saved_gen;
        self.saved = Some(Saved {
            name,
            whole,
            undo: Some(undo),
            gen_,
        });
        cx.after_time(SAVED_FOR, move |this, cx| {
            if this.saved.as_ref().is_some_and(|s| s.gen_ == gen_) {
                this.saved = None;
                cx.notify();
            }
        }).detach();
        cx.notify();
    }

    /// «Отменить» in the toast: the change saved last is taken back.
    pub(super) fn undo_saved(&mut self, cx: &mut Context<Self>) {
        let Some(mut s) = self.saved.take() else {
            return;
        };
        if let Some(undo) = s.undo.take() {
            self.undoing = true;
            undo(self, cx);
            self.undoing = false;
        }
        cx.notify();
    }

    /// Runs an engine call with the toast of a failure.
    pub(super) fn call<T: Send + 'static>(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        make: impl FnOnce(&dyn crate::api::Backend) -> crate::api::Call<T>,
    ) {
        let what = what.to_owned();
        self.model.update(cx, |m, cx| {
            let b = m.backend();
            let call = make(b.as_ref());
            m.act(what, call, cx).detach();
        });
    }
}
