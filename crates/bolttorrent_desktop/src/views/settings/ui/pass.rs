//! A pass over a page: shown, searched, or combed for what is not as installed. And what the rows tell the
//! frame meanwhile: the parts of the page, the row that is lit, the row pressed last.

use super::*;
use crate::theme::Words as _;

/// What a pass over a page is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// The page is shown.
    Page,
    /// The page is searched, not shown.
    Search,
    /// The page's changed rows are collected for «Изменено вами», not shown; while such rows
    /// are drawn, «Вернуть» is a button of its own on each of them.
    Changed,
}

/// Where a row was laid out in the last frame (none until it is drawn).
pub type Spot = Rc<Cell<Option<Bounds<Pixels>>>>;

/// How a page of Settings is being built (`mod.rs` sets it around each page it builds).
///
/// * A page pass: the page is shown. `ask` is the search that led to it (empty: none); the words
///   of it are marked. `jump` is the row a «Часто нужно» link, a search or a link from elsewhere
///   in the window asked for: it tells its own cell where it was laid out.
/// * A search pass: the page is not shown. Groups hand over all their rows (`families`); which of
///   them answer, and in what order they stand, is the frame's business (`Family`, `ask`).
/// * A changed pass: groups hand the rows whose value differs from the default to `found`.
pub(super) struct Pass {
    pub(super) ask: Rc<Ask>,
    pub(super) mode: Mode,
    /// The changed rows of a changed pass.
    pub(super) found: Vec<Row>,
    /// Every row of a search pass.
    pub(super) families: Vec<Family>,
    pub(super) jump: Option<(SharedString, Spot)>,
}

impl Pass {
    pub(super) fn new(ask: Rc<Ask>, mode: Mode) -> Self {
        Pass {
            ask,
            mode,
            found: Vec::new(),
            families: Vec::new(),
            jump: None,
        }
    }
}

/// A row with its dependents, as a search pass hands it over, and what stands over them.
pub struct Family {
    pub(super) group: SharedString,
    pub(super) about: SharedString,
    pub(super) rows: Vec<Row>,
}

impl Family {
    /// What the row says for itself in the section called `section`, and what stands over it.
    pub(super) fn said<'a>(&'a self, r: &'a Row, section: &'a str) -> Said<'a> {
        Said {
            title: &r.title,
            keywords: r.keywords,
            hint: r.hint.as_deref().unwrap_or_default(),
            wishes: sayings::of(&r.id),
            group: &self.group,
            about: &self.about,
            section,
        }
    }

    /// Shows `see` what each of its rows says.
    pub fn each_said(&self, section: &str, see: &mut dyn FnMut(&Said)) {
        self.rows.iter().for_each(|r| see(&self.said(r, section)));
    }

    /// How well one of its rows answers `ask` in the section called `section`.
    fn row_score(&self, i: usize, ask: &Ask, section: &str) -> Option<u16> {
        ask.score(&self.said(&self.rows[i], section))
    }

    /// Whether any of its rows answers.
    pub fn answers(&self, ask: &Ask, section: &str) -> bool {
        (0..self.rows.len()).any(|i| self.row_score(i, ask, section).is_some())
    }

    /// The family as an answer to `ask`; none when none of its rows is one.
    pub fn hit(self, ask: &Ask, section: &str) -> Option<Hit> {
        let scores: Vec<Option<u16>> =
            (0..self.rows.len()).map(|i| self.row_score(i, ask, section)).collect();
        let best = scores.iter().flatten().max().copied()?;
        Some(Hit { best, scores, rows: self.rows })
    }

    /// Each of its rows that answers, with how well.
    pub fn each(&self, ask: &Ask, section: &str) -> Vec<(u16, &Row)> {
        let at = |i| self.row_score(i, ask, section).map(|s| (s, &self.rows[i]));
        (0..self.rows.len()).filter_map(at).collect()
    }

    /// Its rows that say a word that starts with `q` (small letters), or all when what stands
    /// over them does, by id.
    #[cfg(test)]
    pub fn saying(&self, q: &str) -> Vec<String> {
        let over = [&self.group, &self.about].iter().any(|t| word_at(t, q).is_some());
        let says = |r: &&Row| {
            over || word_at(&r.title, q).is_some()
                || r.hint.as_ref().is_some_and(|h| word_at(h, q).is_some())
                || word_at(r.keywords, q).is_some()
        };
        self.rows.iter().filter(says).map(|r| r.id.to_string()).collect()
    }
}

/// A family that answers the search: how well its best row does, and each of them.
pub struct Hit {
    pub best: u16,
    scores: Vec<Option<u16>>,
    pub(super) rows: Vec<Row>,
}

impl Hit {
    /// Its best row; of two alike the first, the one the others hang on.
    pub fn id(&self) -> SharedString {
        let i = self.scores.iter().position(|s| *s == Some(self.best)).unwrap_or(0);
        self.rows[i].id.clone()
    }

    /// The rows to show: the first one, and the dependents that answer with `least` or more; all
    /// of them when the first is what was asked for.
    pub fn rows(self, least: u16) -> Vec<Row> {
        let all = self.scores[0].is_some_and(|s| s >= ABOUT_IT);
        let keep = |(i, s): (usize, &Option<u16>)| i == 0 || all || s.is_some_and(|s| s >= least);
        let keep: Vec<bool> = self.scores.iter().enumerate().map(keep).collect();
        self.rows.into_iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| r).collect()
    }
}

/// `rows` in families: each row that hangs on none begins one.
pub(super) fn families(group: &SharedString, about: &Option<SharedString>, rows: Vec<Row>) -> Vec<Family> {
    let mut out: Vec<Family> = Vec::new();
    for r in rows {
        match out.last_mut() {
            Some(f) if r.sub.is_some() => f.rows.push(r),
            _ => out.push(Family {
                group: group.clone(),
                about: about.clone().unwrap_or_default(),
                rows: vec![r],
            }),
        }
    }
    out
}

thread_local! {
    pub(super) static PASS: RefCell<Option<Pass>> = const { RefCell::new(None) };
    /// The title of the row last pressed, and when: the toast «Сохранено: …» names it.
    pub(super) static TOUCHED: RefCell<Option<(SharedString, Instant)>> = const { RefCell::new(None) };
    /// What the «?» of the rows need from the frame (`help_begin`).
    pub(super) static HELP: RefCell<Option<HelpCtx>> = const { RefCell::new(None) };
    /// The row a «Часто нужно» link brought into view, and how strongly it is lit (1 → 0).
    pub(super) static FLASH: RefCell<Option<(SharedString, f32)>> = const { RefCell::new(None) };
    /// The parts of the page being built, for its table of contents (`parts_begin`).
    pub(super) static PARTS: RefCell<Option<Vec<Part>>> = const { RefCell::new(None) };
}

/// A part of a page, as the table of contents beside it lists it: its name, and where it was laid
/// out.
#[derive(Clone)]
pub struct Part {
    pub name: SharedString,
    /// Air's part where the regular network has one of the same name.
    pub air: bool,
    pub at: Spot,
}

/// From here on the parts of the page are written down ([`part`]).
pub fn parts_begin() {
    PARTS.with(|f| *f.borrow_mut() = Some(Vec::new()));
}

/// The parts of the page built since [`parts_begin`], from its top to its end.
pub fn parts_end() -> Vec<Part> {
    PARTS.with(|f| f.borrow_mut().take().unwrap_or_default())
}

/// The id [`flash`] takes for the whole part `nth` of the page.
pub fn part_id(nth: usize) -> SharedString {
    format!("part:{nth}").into()
}

/// `frame` ([`group_frame`]) as a part of its page: the table of contents lists it by `name`,
/// and a press there lights it for a moment.
pub fn part(name: impl Into<SharedString>, air: bool, frame: Div, p: &Palette) -> Div {
    let Some((at, nth)) = PARTS.with(|f| {
        let mut f = f.borrow_mut();
        let parts = f.as_mut()?;
        let (at, nth) = (Spot::default(), parts.len());
        parts.push(Part {
            name: name.into(),
            air,
            at: at.clone(),
        });
        Some((at, nth))
    }) else {
        return frame;
    };
    let id = part_id(nth);
    let lit = FLASH.with(|f| {
        (f.borrow().as_ref()).filter(|(i, v)| *i == id && *v > 0.001).map(|(_, v)| *v)
    });
    // The wash lies under the heading and the card, a little wider than both: a large area, so
    // half as strong as a row's.
    let tint = theme::mix(p.k, p.surface, if p.dark { 0.06 } else { 0.05 });
    div()
        .debug_selector(move || format!("set-part-at-{nth}"))
        .relative()
        .flex_shrink_0()
        .child(
            canvas(move |b, _, _| at.set(Some(b)), |_, _, _, _| {})
                .cover(),
        )
        .when_some(lit, |d, v| {
            d.child(
                div()
                    .absolute()
                    .top(px(GROUP_GAP - 10.))
                    .left(px(-12.))
                    .right(px(-12.))
                    .bottom(px(-12.))
                    .rounded(theme::r(18.))
                    .bg(tint.opacity(v)),
            )
        })
        .child(frame)
}

/// The page about to be built is shown; the words of `ask` (empty: none) are marked in it.
pub fn page_begin(ask: Rc<Ask>) {
    PASS.with(|f| *f.borrow_mut() = Some(Pass::new(ask, Mode::Page)));
}

/// On the page being built, the row `id` tells `at` where it was laid out (a «Часто нужно»
/// link scrolls to it).
pub fn page_jump(id: SharedString, at: Spot) {
    PASS.with(|f| {
        if let Some(f) = f.borrow_mut().as_mut() {
            f.jump = Some((id, at));
        }
    });
}

/// The page is built.
pub fn page_end() {
    PASS.with(|f| f.borrow_mut().take());
}

/// The page about to be built is searched, not shown.
pub fn search_begin() {
    PASS.with(|f| *f.borrow_mut() = Some(Pass::new(Rc::default(), Mode::Search)));
}

/// Every row of the page built since [`search_begin`], in order.
pub fn search_end() -> Vec<Family> {
    PASS.with(|f| f.borrow_mut().take().map(|f| f.families).unwrap_or_default())
}

/// The page about to be built gives up its changed rows (not shown).
pub fn changed_begin() {
    PASS.with(|f| *f.borrow_mut() = Some(Pass::new(Rc::default(), Mode::Changed)));
}

/// The page's rows whose value differs from the default, in order (not drawn yet: see
/// [`draw_changed`]).
pub fn changed_end() -> Vec<Row> {
    PASS.with(|f| f.borrow_mut().take().map(|f| f.found).unwrap_or_default())
}

/// A quiet text of the pages as it is shown, so that all of them end alike whoever wrote them: one
/// sentence has no full stop, several have each their own. The no-break spaces of `help::nb` too.
pub fn said(text: &str) -> SharedString {
    let text = text.trim_end();
    let bare = text.strip_suffix(crate::i18n::STOPS).filter(|t| !t.ends_with('.')).unwrap_or(text);
    let several = {
        let mut rest = bare.char_indices().peekable();
        let mut found = false;
        while let Some((i, c)) = rest.next() {
            let next = bare[i + c.len_utf8()..].trim_start();
            let gap = rest.peek().is_some_and(|(_, n)| n.is_whitespace());
            // Chinese writes no space between sentences.
            if matches!(c, '.' | '!' | '?' | '…') && gap && begins(next) || "。！？".contains(c) && !next.is_empty() {
                found = true;
                break;
            }
        }
        found
    };
    // An address or a folder at the end is not to be read with a stop in it.
    let last = bare.rsplit(char::is_whitespace).next().unwrap_or_default();
    let closed = bare.ends_with(['!', '?', '…', ':', '/', '\\', '！', '？', '：']) || last.contains("://") || last.contains(":\\");
    let stop = if bare.contains('。') { '。' } else { '.' };
    let text = if several && !closed { format!("{bare}{stop}") } else { bare.to_owned() };
    help::nb(&text).into()
}

/// Whether a sentence may begin so: with a capital, a figure or a sign that opens one.
fn begins(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() || "«“\"∞".contains(c))
}

/// Changed rows drawn as one card for «Изменено вами»: each with «Вернуть» on view, a
/// dependent one as a row of its own (it can be put back even while its switch is off).
pub fn draw_changed(rows: Vec<Row>, p: &Palette) -> Vec<AnyElement> {
    changed_begin();
    let rows: Vec<Row> = rows
        .into_iter()
        .map(|mut r| {
            r.sub = None;
            r
        })
        .collect();
    let drawn = in_card(rows, p);
    PASS.with(|f| f.borrow_mut().take());
    drawn
}

/// The row a «Часто нужно» link brought into view is lit at `v` (1 → 0), or none is.
pub fn flash(row: Option<(SharedString, f32)>) {
    FLASH.with(|f| *f.borrow_mut() = row);
}

/// `rows` found for `ask`, drawn as one card's rows with its words marked.
pub fn draw_found(ask: Rc<Ask>, rows: Vec<Row>, p: &Palette) -> Vec<AnyElement> {
    page_begin(ask);
    let drawn = in_card(rows, p);
    page_end();
    drawn
}

/// Rows drawn for one card: the first and the last know they sit in its rounded corners.
pub(super) fn in_card(rows: Vec<Row>, p: &Palette) -> Vec<AnyElement> {
    let n = rows.len();
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| r.ends(i == 0, i + 1 == n).draw(p))
        .collect()
}

/// Whether the page being built is only searched or combed for changed rows (nothing of it
/// will be shown but the rows picked). A page can skip work that matters only on screen.
pub fn searching() -> bool {
    PASS.with(|f| f.borrow().as_ref().is_some_and(|f| f.mode != Mode::Page))
}

/// The search of the pass under way (empty: none) and what the pass is for.
pub(super) fn pass_ask() -> (Rc<Ask>, Mode) {
    PASS.with(|f| f.borrow().as_ref().map_or((Rc::default(), Mode::Page), |f| (f.ask.clone(), f.mode)))
}

/// A row with `title` was pressed: a change saved soon after is named after it.
pub fn touch(title: SharedString) {
    TOUCHED.with(|t| *t.borrow_mut() = Some((title, Instant::now())));
}

/// The row pressed last, if it was pressed in the last few seconds; it is forgotten. (A folder
/// picker takes longer: `pick_path` keeps the name across it.)
pub fn take_touched() -> Option<SharedString> {
    TOUCHED.with(|t| {
        t.borrow_mut()
            .take()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(10))
            .map(|(name, _)| name)
    })
}

/// The row pressed last, kept (for a save that comes later, after a folder picker).
pub fn touched() -> Option<SharedString> {
    TOUCHED.with(|t| t.borrow().as_ref().map(|(name, _)| name.clone()))
}

/// A box was left: what `save` changes is named after the box's row (`title`), and the row pressed to
/// leave it keeps its name for its own change.
pub fn box_left(title: Option<SharedString>, save: impl FnOnce()) {
    let pressed = take_touched();
    if let Some(t) = title {
        touch(t);
    }
    save();
    untouch();
    if let Some(t) = pressed {
        touch(t);
    }
}

/// Forgets the row pressed last (a press beside the rows).
pub fn untouch() {
    TOUCHED.with(|t| *t.borrow_mut() = None);
}
