//! Settings the engine keeps as one record (the Web UI, the network extras, I2P): read when their page
//! opens, shown changed at once, saved one change after another with «Отменить» in the toast, and the text
//! boxes they are typed into. A record says what is its own in [`Record`]; everything else is here once.

use std::{collections::HashMap, fmt::Debug, hash::Hash};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, SharedString, Subscription, Window,
};
use serde::{Serialize, de::DeserializeOwned};

use super::{SettingsView, Turns, carry, ui};
use crate::{
    api::{Backend, Call},
    i18n::{Lang, Lf, lang},
    theme::Palette,
    views::after::After as _,
};

/// One record of settings, told by the boxes it has: `Self` is one of them.
pub(super) trait Record: Copy + Eq + Hash + Debug + 'static {
    type Settings: Clone + PartialEq + Default + Serialize + DeserializeOwned + 'static;
    /// What the engine answers: the settings, and how things stand.
    type View: Clone + 'static;
    /// What the id of a box's row begins with: `set-net-`.
    const ID: &'static str;

    fn form(v: &SettingsView) -> &Form<Self>;
    fn form_mut(v: &mut SettingsView) -> &mut Form<Self>;
    fn settings(view: &mut Self::View) -> &mut Self::Settings;
    /// The settings as installed: they decide the «changed» marks.
    fn installed() -> Self::Settings;
    fn read(b: &dyn Backend) -> Call<Self::View>;
    /// `password`: a new one, saved with the settings that name it.
    fn write(b: &dyn Backend, s: Self::Settings, password: Option<String>) -> Call<()>;
    /// What is said when they could not be saved.
    fn not_saved() -> &'static str;

    /// The saved value the box shows; a box that is only written into shows none.
    fn value(self, s: &Self::Settings) -> String;
    /// Checks the box's text and writes it into `s`, or says what is wrong.
    fn apply(self, t: &str, s: &mut Self::Settings) -> Result<(), String>;
    /// Puts `from`'s value of the box into `to` («Вернуть как было»); of one that is only written into,
    /// nothing.
    fn copy(self, to: &mut Self::Settings, from: &Self::Settings) {
        if !self.write_only() {
            let done = self.apply(&self.value(from), to);
            debug_assert!(done.is_ok(), "{self:?} refuses what is installed: {done:?}");
        }
    }
    /// The text would do: its error goes as soon as it is right.
    fn right(self, t: &str) -> bool {
        self.apply(t, &mut Self::Settings::default()).is_ok()
    }
    /// A password: its letters do not show.
    fn masked(self) -> bool {
        false
    }
    /// The box is not kept in step with the saved value, and has no default.
    fn write_only(self) -> bool {
        self.masked()
    }
    /// Enter was pressed in the box; true when that did something of its own.
    fn entered(self, _: &mut SettingsView, _: &mut Window, _: &mut Context<SettingsView>) -> bool {
        false
    }
    /// The box was left with a right text `t`; true when it was dealt with here and `next` is not to be saved.
    fn taken(
        self,
        _: &mut SettingsView,
        _t: &str,
        _next: &Self::Settings,
        _: &mut Window,
        _: &mut Context<SettingsView>,
    ) -> bool {
        false
    }
    /// Whether the change from `old` to `new` can be taken back.
    fn undoable(_old: &Self::Settings, _new: &Self::Settings) -> bool {
        true
    }
}

/// What a page keeps of a record between frames.
pub(super) struct Form<B: Record> {
    pub(super) view: Option<B::View>,
    /// A reading that began before the last change would show the old value: it is dropped.
    gen_: u64,
    pub(super) boxes: HashMap<B, Entity<InputState>>,
    /// The saved value each box showed last: a new one replaces the text.
    synced: HashMap<B, String>,
    pub(super) errors: HashMap<B, String>,
    /// The title of each box's row: the toast names the box that was left.
    titles: HashMap<B, SharedString>,
    placeholders: HashMap<B, (Lang, String)>,
    subs: Vec<Subscription>,
    pub(super) turns: Turns<(B::Settings, Option<String>)>,
    /// The settings couldn't be read (else «Loading…» would stay for good).
    pub(super) failed: bool,
}

impl<B: Record> Default for Form<B> {
    fn default() -> Self {
        Form {
            view: None,
            gen_: 0,
            boxes: HashMap::new(),
            synced: HashMap::new(),
            errors: HashMap::new(),
            titles: HashMap::new(),
            placeholders: HashMap::new(),
            subs: Vec::new(),
            turns: Turns::default(),
            failed: false,
        }
    }
}

impl<B: Record> Form<B> {
    /// The section opens again: the boxes show the saved values again, without errors.
    pub(super) fn forget(&mut self) {
        self.synced.clear();
        self.errors.clear();
    }

    /// The engine answered, one way or the other: the groups have the rows they will have.
    pub(super) fn settled(&self) -> bool {
        self.view.is_some() || self.failed
    }

    pub(super) fn text(&self, b: B, cx: &Context<SettingsView>) -> String {
        self.boxes.get(&b).map(|s| s.read(cx).value().to_string()).unwrap_or_default()
    }
}

/// How a box looks: a number with its unit, or a line of text so many px wide.
pub(super) enum Look {
    Num(&'static str),
    Text(f32),
}

impl SettingsView {
    /// Reads a record from the engine: when its page opens, and after a change.
    pub(super) fn load<B: Record>(&mut self, cx: &mut Context<Self>) {
        let form = B::form_mut(self);
        form.gen_ += 1;
        let gen_ = form.gen_;
        let call = B::read(self.model.read(cx).backend().as_ref());
        cx.after(call, move |this, got, cx| {
            let form = B::form_mut(this);
            if form.gen_ != gen_ {
                return;
            }
            form.failed = got.is_err() && form.view.is_none();
            if let Ok(view) = got {
                form.view = Some(view);
            }
            cx.notify();
        });
    }

    /// Saves a record with one change. «Отменить» puts back the fields that changed; a new password has
    /// nothing to put back, so its save shows no toast.
    pub(super) fn save<B: Record>(
        &mut self,
        cx: &mut Context<Self>,
        password: Option<String>,
        edit: impl FnOnce(&mut B::Settings),
    ) {
        let Some(view) = &mut B::form_mut(self).view else { return };
        let settings = B::settings(view);
        let old = settings.clone();
        edit(settings);
        let new = settings.clone();
        if new != old || password.is_some() {
            self.save_changed::<B>(old, new, password, cx);
        }
    }

    /// Sends `new`, which the page shows already. One save at a time: each may restart a session, and a
    /// password is hashed first, which takes a moment; a switch flipped meanwhile must not be overwritten by
    /// the older settings.
    fn save_changed<B: Record>(
        &mut self,
        old: B::Settings,
        new: B::Settings,
        password: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let form = B::form_mut(self);
        form.gen_ += 1;
        let undoable = password.is_none() && B::undoable(&old, &new);
        let merge = |(_, old): (B::Settings, Option<String>), (s, new): (B::Settings, Option<String>)| {
            (s, new.or(old))
        };
        if let Some(job) = form.turns.ask((new.clone(), password), merge) {
            self.send::<B>(job, cx);
        }
        if undoable {
            let said = self.announce_later(Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.save::<B>(cx, None, move |s| *s = carry(s, &new, &old))
            }));
            B::form_mut(self).turns.announce(said);
        }
        cx.notify();
    }

    /// One save; the next one waiting follows it, and the last reads the record back.
    fn send<B: Record>(&mut self, job: (B::Settings, Option<String>), cx: &mut Context<Self>) {
        let task = self.model.update(cx, |m, cx| {
            let call = B::write(m.backend().as_ref(), job.0, job.1);
            m.act(B::not_saved(), call, cx)
        });
        cx.after(task, |this, saved, cx| {
            let (next, said) = B::form_mut(this).turns.done(saved.is_some());
            this.say(said, cx);
            match next {
                Some(job) => this.send::<B>(job, cx),
                None => this.load::<B>(cx),
            }
        });
    }

    /// The box `b`, made the first time. It takes the saved value when that changed and nobody types in it.
    pub(super) fn form_box<B: Record>(
        &mut self,
        b: B,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !B::form(self).boxes.contains_key(&b) {
            let state = cx.new(|cx| InputState::new(window, cx).masked(b.masked()));
            let sub = cx.subscribe_in(&state, window, move |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } if b.entered(this, window, cx) => {}
                InputEvent::Blur | InputEvent::PressEnter { .. } => this.box_left(b, window, cx),
                InputEvent::Change => {
                    let form = B::form_mut(this);
                    if form.errors.contains_key(&b) && b.right(&form.text(b, cx)) {
                        form.errors.remove(&b);
                    }
                    cx.notify();
                }
                InputEvent::Focus => {}
            });
            let form = B::form_mut(self);
            form.subs.push(sub);
            form.boxes.insert(b, state);
        }
        let form = B::form_mut(self);
        let state = form.boxes[&b].clone();
        // The placeholder of the current language, and of the password's state.
        let want = (lang(), placeholder.to_owned());
        if form.placeholders.get(&b) != Some(&want) {
            state.update(cx, |s, cx| s.set_placeholder(want.1.clone(), window, cx));
            form.placeholders.insert(b, want);
        }
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if !focused && !b.write_only() && form.synced.get(&b) != Some(&value) {
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            form.synced.insert(b, value);
            form.errors.remove(&b);
        }
        state
    }

    /// A box was left, or Enter pressed in it: its text is checked and saved. The toast names this box's row;
    /// the row pressed to leave it keeps its name for its own change.
    fn box_left<B: Record>(&mut self, b: B, window: &mut Window, cx: &mut Context<Self>) {
        let title = B::form(self).titles.get(&b).cloned();
        ui::box_left(title, || self.commit_form_box(b, window, cx));
    }

    fn commit_form_box<B: Record>(&mut self, b: B, window: &mut Window, cx: &mut Context<Self>) {
        let form = B::form_mut(self);
        let t = form.text(b, cx);
        let Some(mut next) = form.view.as_mut().map(|v| B::settings(v).clone()) else {
            return;
        };
        match b.apply(&t, &mut next) {
            Err(e) => {
                form.errors.insert(b, e);
                cx.notify();
            }
            Ok(()) => {
                if !b.taken(self, &t, &next, window, cx) {
                    B::form_mut(self).errors.remove(&b);
                    self.save::<B>(cx, None, move |s| *s = next);
                }
            }
        }
    }

    /// A switch of the record, with its changed mark.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn form_switch<B: Record>(
        &mut self,
        id: &'static str,
        flag: fn(&mut B::Settings) -> &mut bool,
        s: &B::Settings,
        title: &str,
        hint: &str,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = *flag(&mut s.clone());
        let default = *flag(&mut B::installed());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .flips(on, default, cx, move |this, cx, to| this.save::<B>(cx, None, |s| to(flag(s))))
    }

    /// A box of the record as a row: its hint (or error), its changed mark, dimmed and inert under a switch
    /// that is off (`parent`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn form_field<B: Record>(
        &mut self,
        b: B,
        title: &str,
        hint: impl Into<SharedString>,
        placeholder: &str,
        look: Look,
        parent: Option<bool>,
        s: &B::Settings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let state = self.form_box(b, b.value(s), placeholder, window, cx);
        let title: SharedString = title.to_owned().into();
        let form = B::form_mut(self);
        form.titles.insert(b, title.clone());
        let error = form.errors.get(&b).cloned();
        let (bad, inert) = (error.is_some(), parent == Some(false));
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let control = match look {
            Look::Num(unit) => ui::num_box(&state, focus.clone(), focused, bad, unit, inert, p),
            Look::Text(w) => {
                ui::text_box_inert(&state, focus.clone(), focused, bad, Some(w), inert, p)
            }
        };
        let d = B::installed();
        let changed = !b.write_only() && b.value(s) != b.value(&d);
        let row = ui::Row::new(SharedString::from(format!("{}{b:?}", B::ID)), title)
            .hint(hint)
            .error(error)
            .focus_on_label(focus)
            .control(control)
            .changed(
                changed,
                cx.listener(move |this, _, _, cx| {
                    let d = d.clone();
                    this.save::<B>(cx, None, move |s| b.copy(s, &d))
                }),
            );
        match parent {
            Some(on) => row.sub(on),
            None => row,
        }
    }
}

/// A whole number from `lo` to `hi`, or the error in the reader's words.
pub(super) fn number<T: TryFrom<i64>>(t: &str, lo: i64, hi: i64) -> Result<T, String> {
    (t.trim().replace('−', "-").parse::<i64>().ok())
        .filter(|n| (lo..=hi).contains(n))
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| Lf!("A whole number from {lo} to {hi}", "Нужно целое число от {lo} до {hi}"))
}

/// «Вернуть как было» goes through the box's own check: what is installed has to pass it.
#[cfg(test)]
pub(super) fn installed_passes<B: Record>(boxes: &[B]) {
    for b in boxes.iter().filter(|b| !b.write_only()) {
        let mut s = B::installed();
        b.apply(&b.value(&B::installed()), &mut s).unwrap_or_else(|e| panic!("{b:?}: {e}"));
        assert!(s == B::installed(), "{b:?}");
    }
}
