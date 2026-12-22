//! The options of one category (issues #33, #27, #19), under its row in Downloads → Categories:
//! its folder for unfinished files, its share limits and the action at them, its speed limits,
//! the tags its new downloads get, and the names and files that file a new torrent under it.
//! Each left at «As in Settings» follows the global setting; a torrent's own setting still wins
//! over its category's (`bolttorrent_core::share::resolve`).
//!
//! One category is open at a time (`Page::open`); its boxes are `Key::Cat(..)`. A change of its
//! share limits asks first when it would remove downloads at once (`ask_removals`, with the
//! categories as they would be).

use gpui_kit::{Context, Focusable as _, ParentElement as _, SharedString, Styled as _, Window, div, px};

use super::{Key, SettingsView, tr, ui};
use crate::{
    api::{Category, CategoryRules, DownloadPath, EngineSettings, LimitChoice, ShareAction},
    i18n::{L, Lang, lang},
    theme::Palette,
};

/// The boxes of the open category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::views) enum CatBox {
    Ratio,
    SeedTime,
    Inactive,
    Up,
    Down,
    Tags,
    Names,
    Files,
}

/// What this part of the page keeps between frames.
#[derive(Default)]
pub(super) struct Page {
    /// The category whose options are open.
    pub open: Option<String>,
}

/// One limit's choice: the global value, none, or the category's own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    General,
    None,
    Own,
}

fn pick_of<T>(c: LimitChoice<T>) -> Pick {
    match c {
        LimitChoice::Global => Pick::General,
        LimitChoice::Unlimited => Pick::None,
        LimitChoice::Own(_) => Pick::Own,
    }
}

/// The longest seeding time a box takes: a year.
const YEAR_MINS: u32 = 525_600;

/// A ratio as typed: "1.5" or "1,5", above zero, up to qBittorrent's 9998.
pub(super) fn ratio_typed(s: &str) -> Option<f32> {
    match s.trim().replace(',', ".").parse::<f32>() {
        Ok(r) if r.is_finite() && r > 0. && r <= 9998. => Some(r),
        _ => None,
    }
}

/// A ratio as the box shows it: with its decimals, a comma in Russian.
fn ratio_shown(r: f32) -> String {
    let s = r.to_string();
    let s = if s.contains('.') { s } else { format!("{r:.1}") };
    match lang() {
        Lang::En => s,
        Lang::Ru => s.replace('.', ","),
    }
}

/// What the box of `b` holds when its text is `t`: Err says what is wrong.
pub(super) fn check(b: CatBox, t: &str) -> Result<(), String> {
    let t = t.trim();
    let whole = |max: u32| -> Result<(), String> {
        match t.parse::<u32>() {
            Ok(n) if (1..=max).contains(&n) => Ok(()),
            _ => Err(tr(
                format!("Enter a whole number from 1 to {max}."),
                format!("Введите целое число от\u{a0}1 до\u{a0}{max}."),
            )),
        }
    };
    match b {
        CatBox::Ratio => ratio_typed(t).map(drop).ok_or_else(|| {
            L(
                "Enter a ratio above zero, such as 1.5.",
                "Введите рейтинг больше нуля, например 1,5.",
            )
            .to_owned()
        }),
        CatBox::SeedTime | CatBox::Inactive => whole(YEAR_MINS),
        CatBox::Up | CatBox::Down if t.is_empty() => Ok(()),
        CatBox::Up | CatBox::Down => whole(10_000_000),
        CatBox::Tags | CatBox::Names | CatBox::Files => Ok(()),
    }
}

/// The tags typed, comma-separated, without empty ones or repeats.
fn tags_typed(t: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in t.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if !out.iter().any(|x| x == tag) {
            out.push(tag.to_owned());
        }
    }
    out
}

/// `rules` with the box `b` saved as `t` (checked already).
fn with_box(mut rules: CategoryRules, b: CatBox, t: &str) -> CategoryRules {
    let t = t.trim();
    let mins = || t.parse::<u32>().ok().map_or(LimitChoice::Global, LimitChoice::Own);
    match b {
        CatBox::Ratio => {
            rules.share.ratio = ratio_typed(t).map_or(LimitChoice::Global, LimitChoice::Own)
        }
        CatBox::SeedTime => rules.share.seed_time_mins = mins(),
        CatBox::Inactive => rules.share.inactive_mins = mins(),
        CatBox::Up => rules.up_limit_kib = t.parse().ok().filter(|&k| k > 0),
        CatBox::Down => rules.down_limit_kib = t.parse().ok().filter(|&k| k > 0),
        CatBox::Tags => rules.tags = tags_typed(t),
        CatBox::Names => rules.auto.names = bolttorrent_core::adding::parse_masks(t),
        CatBox::Files => rules.auto.files = bolttorrent_core::adding::parse_masks(t),
    }
    rules
}

/// The text of the box `b` for `rules`.
fn box_text(rules: &CategoryRules, b: CatBox) -> String {
    let own = |c: LimitChoice<u32>| match c {
        LimitChoice::Own(m) => m.to_string(),
        _ => String::new(),
    };
    match b {
        CatBox::Ratio => match rules.share.ratio {
            LimitChoice::Own(r) => ratio_shown(r),
            _ => String::new(),
        },
        CatBox::SeedTime => own(rules.share.seed_time_mins),
        CatBox::Inactive => own(rules.share.inactive_mins),
        CatBox::Up => rules.up_limit_kib.map(|k| k.to_string()).unwrap_or_default(),
        CatBox::Down => rules.down_limit_kib.map(|k| k.to_string()).unwrap_or_default(),
        CatBox::Tags => rules.tags.join(", "),
        CatBox::Names => rules.auto.names.join("; "),
        CatBox::Files => rules.auto.files.join("; "),
    }
}

fn action_word(a: ShareAction) -> &'static str {
    match a {
        ShareAction::Stop => L("Stop", "Остановить"),
        ShareAction::Remove => L("Remove from list", "Убрать из списка"),
        ShareAction::RemoveWithFiles => L("Delete with files", "Удалить с\u{a0}файлами"),
        ShareAction::SuperSeed => L("Super seed", "Суперсид"),
    }
}

/// The global value of a limit, as the choice «As in Settings» says it.
fn general_text(which: CatBox, s: &EngineSettings) -> String {
    let mins = |m: Option<u32>| {
        m.map_or_else(
            || L("none", "нет").to_owned(),
            |m| tr(format!("{m} min"), format!("{m} мин")),
        )
    };
    match which {
        CatBox::Ratio => s
            .default_ratio_limit
            .map_or_else(|| L("none", "нет").to_owned(), |r| format!("{}×", ratio_shown(r))),
        CatBox::SeedTime => mins(s.default_seed_time_mins),
        _ => mins(s.share.inactive_mins),
    }
}

impl SettingsView {
    /// The ⚙ of a category's row: its options open under it, or close.
    pub(super) fn toggle_cat_rules(&mut self, name: &str, cx: &mut Context<Self>) {
        let open = &mut self.cat_page.open;
        *open = if open.as_deref() == Some(name) { None } else { Some(name.to_owned()) };
        cx.notify();
    }

    /// Moves a category one place up: of the categories whose names or files a new torrent
    /// matches, the first in the list takes it.
    pub(super) fn move_category_up(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        if i == 0 || i >= s.categories.len() {
            return;
        }
        let mut next = s.categories.clone();
        next.swap(i - 1, i);
        let (old, shown, sent) = (s.categories, next.clone(), next);
        self.change_engine(
            L("Couldn't save the categories", "Не удалось сохранить категории"),
            cx,
            move |s| s.categories = shown.clone(),
            move |b| b.set_categories(sent),
            move |this, cx| {
                let back = old.clone();
                this.change_engine(
                    L("Couldn't save the categories", "Не удалось сохранить категории"),
                    cx,
                    move |s| s.categories = back.clone(),
                    move |b| b.set_categories(old),
                    |_, _| {},
                );
            },
        );
    }

    /// Saves the open category's options as `edit` leaves them. A change of its share limits
    /// first asks about the downloads it would remove at once.
    fn save_cat_rules(
        &mut self,
        name: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut CategoryRules),
    ) {
        let Some(s) = self.engine(cx) else { return };
        let Some(c) = s.categories.iter().find(|c| c.name == name) else { return };
        let mut rules = c.rules.clone();
        edit(&mut rules);
        if rules == c.rules {
            return;
        }
        let share_changed = rules.share != c.rules.share;
        let probe = put(&s.categories, name, &rules);
        let name = name.to_owned();
        let save = move |this: &mut Self, cx: &mut Context<Self>| {
            let Some(s) = this.engine(cx) else { return };
            let next = put(&s.categories, &name, &rules);
            this.send_categories(s.categories, next, cx);
        };
        if !share_changed {
            return save(self, cx);
        }
        let probe = probe.iter().map(Category::to_core).collect();
        let Some(t) = self.share_try(cx, |t| t.categories = Some(probe)) else {
            return;
        };
        // Answered «no»: the boxes show what holds.
        for b in [CatBox::Ratio, CatBox::SeedTime, CatBox::Inactive] {
            if let Some(f) = self.fields.get_mut(&Key::Cat(b)) {
                f.synced = None;
            }
        }
        self.ask_removals(t, cx, save);
    }

    /// A box of the open category was left (or Enter pressed in it): checked, then saved.
    pub(super) fn commit_cat_box(&mut self, b: CatBox, cx: &mut Context<Self>) {
        let key = Key::Cat(b);
        let Some(name) = self.cat_page.open.clone() else { return };
        let text = self.text_of(key, cx);
        if let Err(why) = check(b, &text) {
            self.set_error(key, Some(why), cx);
            return;
        }
        self.set_error(key, None, cx);
        self.save_cat_rules(&name, cx, |r| *r = with_box(r.clone(), b, &text));
    }

    /// The rows of the open category `c`, to stand right under its own row.
    pub(super) fn category_rule_rows(
        &mut self,
        c: &Category,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let words = "category categories категория категории";
        let r = c.rules.clone();
        let name = c.name.clone();
        let mut rows = Vec::new();

        // ---- the folder for unfinished files ----
        let part_now = match &r.download_path {
            DownloadPath::Global => 0,
            DownloadPath::Off => 1,
            DownloadPath::Folder(_) => 2,
        };
        let part_choice = {
            let name = name.clone();
            ui::choice(
                "set-catrule-part",
                &[
                    (0, L("As in Settings", "Как в\u{a0}настройках")),
                    (1, L("None", "Нет")),
                    (2, L("Own folder…", "Своя папка…")),
                ],
                part_now,
                p,
                |v| {
                    let name = name.clone();
                    Box::new(cx.listener(move |this, _, _, cx| {
                        let name = name.clone();
                        match v {
                            0 => this.save_cat_rules(&name, cx, |r| r.download_path = DownloadPath::Global),
                            1 => this.save_cat_rules(&name, cx, |r| r.download_path = DownloadPath::Off),
                            _ => this.pick_path(true, cx, move |this, f, cx| {
                                this.save_cat_rules(&name, cx, |r| {
                                    r.download_path = DownloadPath::Folder(f.into())
                                })
                            }),
                        }
                    }))
                },
            )
        };
        let part_hint = match &r.download_path {
            DownloadPath::Folder(f) => tr(
                format!("Its downloads stay in {} until they are finished.", f.display()),
                format!("Её загрузки лежат в\u{a0}{}, пока не\u{a0}докачаются.", f.display()),
            ),
            DownloadPath::Off => L(
                "Its downloads go straight to their folder.",
                "Её загрузки сразу пишутся в\u{a0}свою папку.",
            )
            .to_owned(),
            DownloadPath::Global => match &s.incomplete_folder {
                Some(f) => tr(
                    format!("As in Settings: {f}."),
                    format!("Как в\u{a0}настройках: {f}."),
                ),
                None => L(
                    "As in Settings: none, downloads go straight to their folder.",
                    "Как в\u{a0}настройках: нет, загрузки сразу пишутся в\u{a0}свою папку.",
                )
                .to_owned(),
            },
        };
        rows.push(
            ui::Row::new("set-catrule-part-row", L("Folder for unfinished files", "Папка для недокачанного"))
                .hint(part_hint)
                .keywords(words)
                .wide()
                .control(div().flex().child(part_choice)),
        );

        // ---- share limits ----
        let limits = [
            (
                CatBox::Ratio,
                L("Ratio limit", "Предел рейтинга"),
                pick_of(r.share.ratio),
                "",
            ),
            (
                CatBox::SeedTime,
                L("Seeding time limit", "Предел времени раздачи"),
                pick_of(r.share.seed_time_mins),
                L("min", "мин"),
            ),
            (
                CatBox::Inactive,
                L("Inactive seeding time limit", "Предел раздачи без отдачи"),
                pick_of(r.share.inactive_mins),
                L("min", "мин"),
            ),
        ];
        for (b, title, now, unit) in limits {
            let general = tr(
                format!("As in Settings: {}", general_text(b, s)),
                format!("Как в\u{a0}настройках: {}", general_text(b, s)),
            );
            let id = format!("set-catrule-{b:?}").to_lowercase();
            let choice = {
                let name = name.clone();
                ui::choice(
                    &id,
                    &[
                        (Pick::General, general.as_str()),
                        (Pick::None, L("No limit", "Без предела")),
                        (Pick::Own, L("Own", "Свой")),
                    ],
                    now,
                    p,
                    |v| {
                        let name = name.clone();
                        let global = (s.default_ratio_limit, s.default_seed_time_mins, s.share.inactive_mins);
                        Box::new(cx.listener(move |this, _, _, cx| {
                            this.save_cat_rules(&name, cx, |r| set_pick(r, b, v, global))
                        }))
                    },
                )
            };
            let mut control = div().flex().flex_wrap().items_center().gap(px(8.)).child(choice);
            let mut error = None;
            if now == Pick::Own {
                let key = Key::Cat(b);
                let state = self.field(key, Some(box_text(&r, b)), "", window, cx);
                let focus = state.read(cx).focus_handle(cx);
                error = self.fields.get(&key).and_then(|f| f.error.clone());
                self.titles.insert(key, title.into());
                control = control.child(ui::num_box(
                    &state,
                    focus.clone(),
                    focus.is_focused(window),
                    error.is_some(),
                    unit,
                    false,
                    p,
                ));
            }
            rows.push(
                ui::Row::new(SharedString::from(format!("{id}-row")), title)
                    .keywords(words)
                    .error(error)
                    .wide()
                    .control(control),
            );
        }

        // ---- the action and «all limits» ----
        let action_now = r.share.action;
        let actions: Vec<(Option<ShareAction>, String)> = std::iter::once((
            None,
            L("As in Settings", "Как в\u{a0}настройках").to_owned(),
        ))
        .chain(
            [ShareAction::Stop, ShareAction::Remove, ShareAction::RemoveWithFiles, ShareAction::SuperSeed]
                .into_iter()
                .map(|a| (Some(a), action_word(a).to_owned())),
        )
        .collect();
        let items: Vec<(Option<ShareAction>, &str)> =
            actions.iter().map(|(a, t)| (*a, t.as_str())).collect();
        let action = {
            let name = name.clone();
            ui::choice("set-catrule-action", &items, action_now, p, |v| {
                let name = name.clone();
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.save_cat_rules(&name, cx, |r| r.share.action = v)
                }))
            })
        };
        // Five choices: in Russian they take two lines in a narrow window.
        let action = div().flex().child(action.flex_wrap().max_w_full());
        let general = action_word(s.share.action).to_lowercase();
        rows.push(
            ui::Row::new("set-catrule-action-row", L("When a limit is reached", "Когда предел достигнут"))
                .hint(tr(
                    format!("For its downloads without an action of their own. In Settings: {general}."),
                    format!("Для её загрузок без своего действия. В\u{a0}настройках: {general}."),
                ))
                .keywords(words)
                .wide()
                .control(action),
        );
        let all_general = if s.share.match_all {
            L("As in Settings: all", "Как в\u{a0}настройках: все")
        } else {
            L("As in Settings: any one", "Как в\u{a0}настройках: любой")
        };
        let all = {
            let name = name.clone();
            ui::choice(
                "set-catrule-all",
                &[
                    (None, all_general),
                    (Some(false), L("Any one", "Любой")),
                    (Some(true), L("All that are set", "Все заданные")),
                ],
                r.share.match_all,
                p,
                |v| {
                    let name = name.clone();
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.save_cat_rules(&name, cx, |r| r.share.match_all = v)
                    }))
                },
            )
        };
        rows.push(
            ui::Row::new("set-catrule-all-row", L("Limits that must be reached", "Какие пределы нужны"))
                .keywords(words)
                .wide()
                .control(div().flex().flex_wrap().child(all)),
        );

        // ---- speed limits, tags, the names and files it takes ----
        let up_title = L("Upload limit of each download", "Предел отдачи каждой загрузки");
        let down_title = L("Download limit of each download", "Предел загрузки каждой загрузки");
        for (b, title) in [(CatBox::Up, up_title), (CatBox::Down, down_title)] {
            let key = Key::Cat(b);
            let empty = L("no limit", "без предела");
            let state = self.field(key, Some(box_text(&r, b)), empty, window, cx);
            let focus = state.read(cx).focus_handle(cx);
            let error = self.fields.get(&key).and_then(|f| f.error.clone());
            self.titles.insert(key, title.into());
            rows.push(
                ui::Row::new(SharedString::from(format!("set-catrule-{b:?}-row").to_lowercase()), title)
                    .hint(L(
                        "For each of its downloads without a limit of its own.",
                        "Для каждой её загрузки без своего предела.",
                    ))
                    .keywords(words)
                    .error(error)
                    .focus_on_label(focus.clone())
                    .control(ui::num_box_saying(
                        &state,
                        focus.clone(),
                        focus.is_focused(window),
                        self.fields.get(&key).is_some_and(|f| f.error.is_some()),
                        L("KB/s", "КБ/с"),
                        empty,
                        false,
                        p,
                    )),
            );
        }
        let texts = [
            (
                CatBox::Tags,
                L("Tags of its new downloads", "Метки её новых загрузок"),
                L("Separated by commas.", "Через запятую."),
                L("hd, film", "hd, кино"),
            ),
            (
                CatBox::Names,
                L("Takes new torrents named", "Забирает торренты с\u{a0}названием"),
                L(
                    "Words or masks, separated by “;”: podcast; *S0?E*. A word is found anywhere in the name.",
                    "Слова или маски через «;»: podcast; *S0?E*. Слово ищется в\u{a0}любом месте названия.",
                ),
                L("podcast; *2160p*", "подкаст; *2160p*"),
            ),
            (
                CatBox::Files,
                L("Takes new torrents with files", "Забирает торренты с\u{a0}файлами"),
                L(
                    "Masks or extensions, separated by “;”: *.mkv; mp4. One file is enough. When several categories match, the one higher in this list wins; a category chosen when adding always wins.",
                    "Маски или расширения через «;»: *.mkv; mp4. Хватит одного файла. Если подходят несколько категорий, побеждает та, что выше в\u{a0}списке; категория, выбранная при добавлении, важнее.",
                ),
                L("*.mkv; *.mp4", "*.mkv; *.mp4"),
            ),
        ];
        for (b, title, hint, example) in texts {
            let key = Key::Cat(b);
            let state = self.field(key, Some(box_text(&r, b)), example, window, cx);
            let focus = state.read(cx).focus_handle(cx);
            self.titles.insert(key, title.into());
            rows.push(
                ui::Row::new(SharedString::from(format!("set-catrule-{b:?}-row").to_lowercase()), title)
                    .hint(hint)
                    .keywords(words)
                    .focus_on_label(focus.clone())
                    .control(ui::text_box(&state, focus.clone(), focus.is_focused(window), false, Some(230.), p)),
            );
        }
        rows.into_iter().map(|row| row.sub(true)).collect()
    }
}

/// The line under a category's name: its folder, then what it has of its own (a ratio limit,
/// the action, the masks that file torrents under it).
pub(super) fn rules_line(c: &Category, folder: SharedString) -> SharedString {
    let r = &c.rules;
    let mut parts = vec![folder.to_string()];
    match r.share.ratio {
        LimitChoice::Own(x) => parts.push(tr(
            format!("ratio {}×", ratio_shown(x)),
            format!("рейтинг {}×", ratio_shown(x)),
        )),
        LimitChoice::Unlimited => parts.push(L("no ratio limit", "без предела рейтинга").to_owned()),
        LimitChoice::Global => {}
    }
    if let LimitChoice::Own(m) = r.share.seed_time_mins {
        parts.push(tr(format!("{m} min of seeding"), format!("{m} мин раздачи")));
    }
    if let Some(a) = r.share.action {
        parts.push(action_word(a).to_lowercase());
    }
    if !r.auto.is_empty() {
        let n = r.auto.names.len() + r.auto.files.len();
        parts.push(tr(
            format!("takes new torrents by {n} mask{}", if n == 1 { "" } else { "s" }),
            format!("забирает новые торренты по\u{a0}маскам: {n}"),
        ));
    }
    parts.join(" · ").into()
}

/// The list with the rules of category `name` replaced.
fn put(list: &[Category], name: &str, rules: &CategoryRules) -> Vec<Category> {
    let mut next = list.to_vec();
    if let Some(c) = next.iter_mut().find(|c| c.name == name) {
        c.rules = rules.clone();
    }
    next
}

/// One limit set to `v`. Its own value starts from the global one (`global`: ratio, seeding
/// minutes, inactive minutes), else from qBittorrent's usual 2.0, a day and an hour.
fn set_pick(r: &mut CategoryRules, b: CatBox, v: Pick, global: (Option<f32>, Option<u32>, Option<u32>)) {
    let share = &mut r.share;
    match b {
        CatBox::Ratio => {
            share.ratio = match v {
                Pick::General => LimitChoice::Global,
                Pick::None => LimitChoice::Unlimited,
                Pick::Own => LimitChoice::Own(global.0.unwrap_or(2.0)),
            }
        }
        CatBox::SeedTime | CatBox::Inactive => {
            let start = if b == CatBox::SeedTime { global.1.unwrap_or(1440) } else { global.2.unwrap_or(60) };
            let c = match v {
                Pick::General => LimitChoice::Global,
                Pick::None => LimitChoice::Unlimited,
                Pick::Own => LimitChoice::Own(start),
            };
            if b == CatBox::SeedTime {
                share.seed_time_mins = c;
            } else {
                share.inactive_mins = c;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_are_checked_and_saved_into_the_rules() {
        let _g = crate::i18n::TEST_LOCK.lock();
        assert!(check(CatBox::Ratio, "1,5").is_ok() && check(CatBox::Ratio, "0").is_err());
        assert!(check(CatBox::SeedTime, "60").is_ok() && check(CatBox::SeedTime, "").is_err());
        assert!(check(CatBox::Up, "").is_ok() && check(CatBox::Up, "x").is_err());
        let r = with_box(CategoryRules::default(), CatBox::Ratio, "1,5");
        assert_eq!(r.share.ratio, LimitChoice::Own(1.5));
        let r = with_box(r, CatBox::Files, "*.mkv; mp4;;*.MKV");
        assert_eq!(r.auto.files, ["*.mkv", "mp4"]);
        let r = with_box(r, CatBox::Tags, " hd, film ,hd");
        assert_eq!(r.tags, ["hd", "film"]);
        assert_eq!(box_text(&r, CatBox::Tags), "hd, film");
        let r = with_box(r, CatBox::Up, "");
        assert_eq!(r.up_limit_kib, None);
        let mut r = with_box(r, CatBox::Down, "500");
        assert_eq!(r.down_limit_kib, Some(500));
        set_pick(&mut r, CatBox::SeedTime, Pick::Own, (None, Some(90), None));
        assert_eq!(r.share.seed_time_mins, LimitChoice::Own(90));
        set_pick(&mut r, CatBox::Inactive, Pick::Own, (None, None, None));
        assert_eq!(r.share.inactive_mins, LimitChoice::Own(60));
        set_pick(&mut r, CatBox::Ratio, Pick::None, (Some(1.), None, None));
        assert_eq!(r.share.ratio, LimitChoice::Unlimited);
    }
}
