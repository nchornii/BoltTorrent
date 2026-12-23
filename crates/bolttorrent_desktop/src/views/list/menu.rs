//! The row menu (`rowMenu` of List.tsx) and the choices of the two selects, as data: what each
//! entry says and does. Tablo's list draws them in its own popup (Menu.tsx), the Classic table
//! in a gpui-component menu; both run the picked one through `actions::run_row`, which applies
//! it to every picked row when the clicked row is one of them.

use crate::{
    api::{ContentHint, Kind, StateName, Torrent},
    i18n::L,
    layout::{Column, GroupBy, ListTable},
    model::{Filter, Order, SortKey, ViewMode},
    theme::glyph,
};

use super::{
    dht_search::can_search_dht,
    sort::{filter_label_in, sort_label_in, sorts_in, starts},
};

/// What a torrent command does. The row menu offers most of them; the rest (`CopyHash`,
/// `QueueBottom`) come from Classic's menu bar, the palette and the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAct {
    /// The menu says which of the two it is when it opens, and the click does that one, also
    /// when the torrent has changed under the open menu.
    Pause,
    Resume,
    Details,
    /// The same in a window of their own.
    DetailsWindow,
    OpenFolder,
    Check,
    SaveTorrent,
    AddPeers,
    Options,
    /// The name the list shows: the Options tab with its box in focus.
    Rename,
    Force,
    CopyMagnet,
    MoveFiles,
    QueueUp,
    QueueDown,
    QueueTop,
    Remove,
    /// Ask every tracker now.
    Announce,
    /// Ask the DHT for its peers now: a public torrent only (issue #37).
    SearchDht,
    CopyName,
    CopyHash,
    /// Category, tags and limits of all the targets in one dialog.
    Edit,
    /// The whole torrent as a playlist in the owner's player.
    Play,
    SuperSeed,
    /// "Use existing folder…": go on from a folder that holds its files already (issue #14).
    UseFolder,
    /// A download that found only a part of its files there downloads the rest there.
    DownloadRest,
    QueueBottom,
    /// qBittorrent's "Download in sequential order".
    Sequential,
    /// qBittorrent's "Download first and last pieces first".
    FirstLast,
    /// These three open a list of their own (`submenu`): "Queue ›", "Copy ›" and "More ›".
    /// Tablo's menu shows it in its place, Classic's beside it.
    QueueMenu,
    CopyMenu,
    MoreMenu,
    /// The comment of the .torrent.
    CopyComment,
    /// Where the torrent's content is on disk (qBittorrent's "Copy content path").
    CopyPath,
    /// The BEP 52 info hash of a v2 or hybrid torrent.
    CopyHashV2,
    /// A download waiting for its check gets the next free one (issue #10).
    CheckFirst,
    /// "Mark as complete…": its files are taken as they are, without a check (issue #29).
    MarkComplete,
    /// The start of the tracker addresses of all the targets changes, keys kept (issue #28).
    ReplaceTrackers,
}

/// The commands that mean something for a file from a link (issue #46), too: it has no pieces, no
/// peers, no trackers and no place among the torrents of the queue, and it stays where it was put.
pub fn for_a_file(act: RowAct) -> bool {
    use RowAct::*;
    matches!(
        act,
        Pause | Resume | Details | DetailsWindow | OpenFolder | Options | Rename | Force | CopyMagnet
            | Remove | CopyName | Edit | Play | CopyMenu | CopyPath
    )
}

/// The menu of a file from a link.
fn file_menu(t: &Torrent) -> Vec<Entry> {
    let mut items = Vec::new();
    if !super::sort::rests(t) {
        let start = starts(t);
        items.push(hinted(
            pause_label(t),
            if start { glyph::PLAY } else { glyph::PAUSE },
            if start { RowAct::Resume } else { RowAct::Pause },
            L("Space", "Пробел"),
        ));
        if waits(t) || t.forced {
            items.push(force_entry(t));
        }
    }
    items.push(hinted(L("Open folder", "Открыть папку"), glyph::FOLDER_OPEN, RowAct::OpenFolder, "Ctrl+E"));
    if playable(t) {
        items.push(Entry::Item(row(L("Play in your player", "Смотреть в плеере"), glyph::PLAYER, RowAct::Play)));
    }
    items.extend([
        hinted(L("Details", "Подробнее"), glyph::INFO, RowAct::Details, "Enter"),
        Entry::Sep,
        hinted(L("Category and tags…", "Категория и метки…"), glyph::EDIT, RowAct::Edit, "Alt+Enter"),
        hinted(L("Rename in the list…", "Переименовать в списке…"), glyph::RENAME, RowAct::Rename, "F2"),
        Entry::Sep,
        hinted(L("Copy link", "Скопировать ссылку"), glyph::COPY, RowAct::CopyMagnet, "Ctrl+Shift+C"),
        hinted(L("Copy name", "Скопировать название"), glyph::COPY, RowAct::CopyName, "Ctrl+C"),
        Entry::Item(row(L("Copy the path", "Скопировать путь"), glyph::PATH, RowAct::CopyPath)),
        Entry::Sep,
        Entry::Item(Item {
            hint: Some("Del"),
            danger: true,
            ..row(L("Remove…", "Убрать…"), glyph::DELETE, RowAct::Remove)
        }),
    ]);
    items
}

/// "Copy ›" (qBittorrent 5.3): name, info hashes v1 and v2, magnet link, comment, content
/// path. "Info hash v2" works only for a v2 or hybrid torrent (BEP 52).
pub fn copy_menu(t: &Torrent) -> Vec<Entry> {
    vec![
        hinted(
            L("Name", "Название"),
            glyph::COPY,
            RowAct::CopyName,
            "Ctrl+C",
        ),
        Entry::Item(row(
            L("Info hash v1", "Инфо-хеш v1"),
            glyph::HASH,
            RowAct::CopyHash,
        )),
        Entry::Item(Item {
            disabled: t.info_hash_v2.is_none(),
            ..row(
                L("Info hash v2", "Инфо-хеш v2"),
                glyph::HASH,
                RowAct::CopyHashV2,
            )
        }),
        hinted(
            L("Magnet link", "Magnet-ссылка"),
            glyph::MAGNET,
            RowAct::CopyMagnet,
            "Ctrl+Shift+C",
        ),
        Entry::Item(row(
            L("Comment", "Комментарий"),
            glyph::COMMENT,
            RowAct::CopyComment,
        )),
        Entry::Item(row(
            L("Content path", "Путь к содержимому"),
            glyph::PATH,
            RowAct::CopyPath,
        )),
    ]
}

/// The piece order is for downloads that still fetch something.
pub fn can_order(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished
}

pub fn sequential_label() -> &'static str {
    L("Download in sequential order", "Качать по порядку")
}

pub fn first_last_label() -> &'static str {
    L(
        "Download first and last pieces first",
        "Сначала начало и конец файлов",
    )
}

/// The two toggles of the piece order, ticked when on.
fn order_toggles(t: &Torrent) -> Vec<Entry> {
    let toggle = |label: &str, on: bool, act: RowAct| {
        Entry::Item(Item {
            glyph: None,
            on,
            ..row(label, glyph::ORDER, act)
        })
    };
    vec![
        toggle(sequential_label(), t.sequential, RowAct::Sequential),
        toggle(first_last_label(), t.first_last_pieces, RowAct::FirstLast),
    ]
}

/// Whether a torrent has something to play in the owner's player now.
pub fn playable(t: &Torrent) -> bool {
    matches!(t.content, ContentHint::Video | ContentHint::Audio)
        && (t.kind == Kind::Air || t.progress_bytes > 0)
        // A file from a link (issue #46) is opened as it is, once it is whole.
        && (t.direct.is_none() || t.finished)
}

/// Super seeding is for torrents that are complete: Air's, and downloads once finished.
pub fn can_super_seed(t: &Torrent) -> bool {
    t.kind == Kind::Air || t.finished
}

/// "Mark as complete…" (issue #29): a download that is not complete yet, and not being checked
/// or moved now.
pub fn can_mark_complete(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && !t.state.on_files()
}

/// Force start jumps the queue, and Air never waits in one.
pub fn can_force(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !super::sort::rests(t)
}

/// It has a place in the queue of downloads.
fn in_queue(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.queue_pos.is_some()
}

/// It stands in a queue now: what one wants of it then is to start it past the others.
fn waits(t: &Torrent) -> bool {
    can_force(t) && t.state == StateName::Queued && !t.forced
}

fn force_entry(t: &Torrent) -> Entry {
    hinted(
        force_label(t),
        glyph::FORCE,
        RowAct::Force,
        "Ctrl+Shift+F",
    )
}

/// "Queue ›": past it or back into it, and the place in it.
fn queue_menu(t: &Torrent) -> Vec<Entry> {
    let first = t.queue_pos == Some(0);
    let step = |label: &str, g: char, act: RowAct, hint: &'static str, disabled: bool| {
        Entry::Item(Item {
            hint: Some(hint),
            disabled,
            ..row(label, g, act)
        })
    };
    let mut items = Vec::new();
    // While it waits that line stands in the menu itself.
    if !waits(t) {
        items.extend([force_entry(t), Entry::Sep]);
    }
    items.extend([
        step(
            L("Move up in queue", "Выше в очереди"),
            glyph::QUEUE_UP,
            RowAct::QueueUp,
            "Alt+↑",
            first,
        ),
        step(
            L("Move down in queue", "Ниже в очереди"),
            glyph::QUEUE_DOWN,
            RowAct::QueueDown,
            "Alt+↓",
            false,
        ),
        step(
            L("Move to top of queue", "Первой в очереди"),
            glyph::QUEUE_TOP,
            RowAct::QueueTop,
            "Alt+Home",
            first,
        ),
        step(
            L("Move to bottom of queue", "Последней в очереди"),
            glyph::QUEUE_BOTTOM,
            RowAct::QueueBottom,
            "Alt+End",
            false,
        ),
    ]);
    items
}

/// "Use existing folder…" (issue #14).
fn use_folder_entry() -> Entry {
    Entry::Item(row(
        crate::views::dialogs::use_folder::label(),
        glyph::PLACE,
        RowAct::UseFolder,
    ))
}

/// "More ›": what is wanted once in a while.
fn more_menu(t: &Torrent) -> Vec<Entry> {
    let mut items = vec![];
    if t.kind == Kind::Intake {
        items.push(use_folder_entry());
    }
    if can_mark_complete(t) {
        items.push(Entry::Item(row(
            crate::views::mark_complete::label(),
            glyph::RECHECK,
            RowAct::MarkComplete,
        )));
    }
    items.extend([
        hinted(
            L("Announce now", "Обновить трекеры"),
            glyph::ANNOUNCE,
            RowAct::Announce,
            "Ctrl+Shift+U",
        ),
    ]);
    if can_search_dht(t) {
        items.push(Entry::Item(row(
            L("Search DHT now", "Искать в DHT"),
            glyph::DHT,
            RowAct::SearchDht,
        )));
    }
    items.extend([
        Entry::Item(row(
            L("Add peers…", "Добавить пиров…"),
            glyph::ADD_PEER,
            RowAct::AddPeers,
        )),
        Entry::Item(row(
            crate::views::dialogs::replace_trackers::label(),
            glyph::REPLACE,
            RowAct::ReplaceTrackers,
        )),
        hinted(
            L("Save .torrent…", "Сохранить .torrent…"),
            glyph::SAVE,
            RowAct::SaveTorrent,
            "Ctrl+S",
        ),
    ]);
    if can_super_seed(t) {
        items.push(Entry::Item(row(
            super_seed_label(t),
            glyph::SUPER_SEED,
            RowAct::SuperSeed,
        )));
    }
    // A finished download has no place in the queue to speak of, but may seed past the limits.
    if can_force(t) && !in_queue(t) && !waits(t) {
        items.push(force_entry(t));
    }
    if can_order(t) {
        items.push(Entry::Sep);
        items.extend(order_toggles(t));
    }
    items
}

/// The list a line of the row menu opens; none for a command.
pub fn submenu(t: &Torrent, act: RowAct) -> Option<Vec<Entry>> {
    match act {
        RowAct::QueueMenu => Some(queue_menu(t)),
        RowAct::CopyMenu => Some(copy_menu(t)),
        RowAct::MoreMenu => Some(more_menu(t)),
        _ => None,
    }
}

fn submenu_title(act: RowAct) -> &'static str {
    match act {
        RowAct::QueueMenu => L("Queue", "Очередь"),
        RowAct::CopyMenu => L("Copy", "Скопировать"),
        _ => L("More", "Ещё"),
    }
}

/// `submenu` as it stands in the menu's own place: under the line that leads back.
pub fn in_place(t: &Torrent, act: RowAct) -> Vec<Entry> {
    let back = Item {
        pick: Pick::Back,
        ..row(submenu_title(act), glyph::BACK, act)
    };
    let mut items = vec![Entry::Item(back), Entry::Sep];
    items.extend(submenu(t, act).unwrap_or_default());
    items
}

/// The category filter of the list (`cat` of List.tsx): local to the list, like there.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Cat {
    #[default]
    All,
    None,
    Named(String),
    /// A line of the tracker filter (qBittorrent's), under the categories in the same select.
    Tracker(super::find::TrackerFilter),
}

impl Cat {
    pub fn passes(&self, t: &Torrent) -> bool {
        match self {
            Cat::All => true,
            Cat::None => t.category.is_none(),
            Cat::Named(c) => t.category.as_deref() == Some(c.as_str()),
            Cat::Tracker(f) => f.passes(t),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Cat::All => L("All categories", "Все категории").to_owned(),
            Cat::None => L("No category", "Без категории").to_owned(),
            Cat::Named(c) => c.clone(),
            Cat::Tracker(f) => f.label(),
        }
    }
}

/// What a popup entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Row(RowAct),
    /// From a list in the row menu's place back to the menu.
    Back,
    Sort(SortKey),
    /// The order turned round.
    Turn,
    /// The column beside the table.
    Side,
    Cat(Cat),
    Filter(Filter),
    /// The table's columns (`columns_menu`).
    Table(TableAct),
}

/// What the menu of the table's heading does. The first three leave it open: several are set in a
/// row, and the table behind shows each at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAct {
    Column(Column),
    Group(GroupBy),
    Totals,
    Reset,
}

impl TableAct {
    pub fn stays(self) -> bool {
        self != TableAct::Reset
    }
}

/// One line of the popup (`MenuItem` of Menu.tsx); `on` marks the chosen value of a select.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub glyph: Option<char>,
    pub hint: Option<&'static str>,
    /// A filter's count, faint on the right as on its chip.
    pub count: Option<usize>,
    pub danger: bool,
    pub disabled: bool,
    pub on: bool,
    pub pick: Pick,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Sep,
    /// The small heading over the lines that follow.
    Head(&'static str),
    Item(Item),
}

impl Entry {
    pub fn item(&self) -> Option<&Item> {
        match self {
            Entry::Item(i) if !i.disabled => Some(i),
            _ => None,
        }
    }
}

fn row(label: &str, g: char, act: RowAct) -> Item {
    Item {
        label: label.to_owned(),
        glyph: Some(g),
        hint: None,
        count: None,
        danger: false,
        disabled: false,
        on: false,
        pick: Pick::Row(act),
    }
}

fn hinted(label: &str, g: char, act: RowAct, hint: &'static str) -> Entry {
    Entry::Item(Item {
        hint: Some(hint),
        ..row(label, g, act)
    })
}

/// The label of the pause entry: what it will do to this torrent.
pub fn pause_label(t: &Torrent) -> &'static str {
    if starts(t) {
        if t.state == StateName::Error {
            L("Try again", "Попробовать ещё раз")
        } else if crate::stops::asks(t) {
            // Past its limit it would stop again at once: the click asks first (issue #39).
            L("Resume seeding…", "Продолжить раздачу…")
        } else if t.state == StateName::Done || (t.kind == Kind::Intake && t.finished) {
            // Tablo's panel opens the folder of a finished download with its wide button and
            // leaves seeding again to this line (round 13).
            L("Resume seeding", "Продолжить раздачу")
        } else {
            L("Resume", "Продолжить")
        }
    } else {
        L("Pause", "Пауза")
    }
}

pub fn force_label(t: &Torrent) -> &'static str {
    if t.forced {
        L("Back to the queue", "Вернуть в очередь")
    } else {
        L("Force start", "Запустить вне очереди")
    }
}

pub fn super_seed_label(t: &Torrent) -> &'static str {
    if t.super_seeding {
        L("Stop super seeding", "Выключить суперсид")
    } else {
        L("Start super seeding", "Включить суперсид")
    }
}

/// The menu of a torrent whose details already stand in the panel beside the list: «Подробнее»
/// would do nothing there, so its place goes to the details in a window of their own.
pub fn with_details_shown(mut menu: Vec<Entry>) -> Vec<Entry> {
    for e in &mut menu {
        if let Entry::Item(it) = e
            && matches!(it.pick, Pick::Row(RowAct::Details))
        {
            *it = row(
                L("Details in a separate window", "Подробнее в отдельном окне"),
                glyph::OPEN,
                RowAct::DetailsWindow,
            );
        }
    }
    menu
}

/// The menu of a row, the ten things it is opened for: run it and look at it, change what it is
/// and where it lies, three lists for the rest (`submenu`), and removing it last. Shortcuts are
/// the window's (`actions::bind_keys`); a command picked on one of several picked rows applies
/// to all of them.
pub fn row_menu(t: &Torrent, kind: Kind) -> Vec<Entry> {
    if t.direct.is_some() {
        return file_menu(t);
    }
    let start = starts(t);
    let mut items = vec![if t.found_part.is_some() {
        // A download pointed at a folder that holds a part of its files goes on only when it is
        // told to download the rest there (issue #14): that stands where Resume would.
        Entry::Item(row(
            crate::views::dialogs::use_folder::rest_label(),
            glyph::DOWNLOAD,
            RowAct::DownloadRest,
        ))
    } else {
        hinted(
            pause_label(t),
            if start { glyph::PLAY } else { glyph::PAUSE },
            if start { RowAct::Resume } else { RowAct::Pause },
            L("Space", "Пробел"),
        )
    }];
    if waits(t) {
        items.push(force_entry(t));
    }
    items.push(hinted(
        L("Open folder", "Открыть папку"),
        glyph::FOLDER_OPEN,
        RowAct::OpenFolder,
        "Ctrl+E",
    ));
    if playable(t) {
        items.push(Entry::Item(row(
            L("Play in your player", "Смотреть в плеере"),
            glyph::PLAYER,
            RowAct::Play,
        )));
    }
    items.extend([
        hinted(
            L("Details", "Подробнее"),
            glyph::INFO,
            RowAct::Details,
            "Enter",
        ),
        Entry::Sep,
        hinted(
            L("Category, tags, limits…", "Категория, метки, пределы…"),
            glyph::EDIT,
            RowAct::Edit,
            "Alt+Enter",
        ),
        hinted(
            L("Rename…", "Переименовать…"),
            glyph::RENAME,
            RowAct::Rename,
            "F2",
        ),
    ]);
    // A download's files are moved; Air's are seeded where they are, so its menu points it at
    // another folder in that place. A download has that once in a while, under "More".
    items.push(if kind == Kind::Intake {
        Entry::Item(row(
            L("Move files…", "Перенести файлы…"),
            glyph::MOVE,
            RowAct::MoveFiles,
        ))
    } else {
        use_folder_entry()
    });
    items.extend([
        hinted(
            L("Check files", "Проверить файлы"),
            glyph::RECHECK,
            RowAct::Check,
            "Ctrl+Shift+R",
        ),
        Entry::Sep,
    ]);
    if t.in_check_line() {
        // Before the separator: beside "Check files", where one looks for it.
        items.insert(
            items.len() - 1,
            Entry::Item(row(
                L("Check first", "Проверить первым"),
                glyph::RECHECK,
                RowAct::CheckFirst,
            )),
        );
    }
    let list = |g: char, act: RowAct| hinted(submenu_title(act), g, act, "›");
    if in_queue(t) {
        items.push(list(glyph::QUEUE, RowAct::QueueMenu));
    }
    items.push(list(glyph::COPY, RowAct::CopyMenu));
    items.push(list(glyph::MORE, RowAct::MoreMenu));
    items.push(Entry::Sep);
    items.push(Entry::Item(Item {
        hint: Some("Del"),
        danger: true,
        ..row(
            if kind == Kind::Air {
                L("Remove from Air…", "Убрать из Эфира…")
            } else {
                L("Remove…", "Убрать…")
            },
            glyph::DELETE,
            RowAct::Remove,
        )
    }));
    items
}

fn choice(label: String, on: bool, pick: Pick) -> Entry {
    Entry::Item(Item {
        label,
        glyph: None,
        hint: None,
        count: None,
        danger: false,
        disabled: false,
        on,
        pick,
    })
}

/// The filters a narrow header has no room for as chips (`chips` from the first hidden one),
/// with their counts.
pub fn filter_menu(scope: Option<Kind>, chips: &[(Filter, usize)], current: Filter) -> Vec<Entry> {
    chips
        .iter()
        .map(|&(f, n)| {
            Entry::Item(Item {
                label: filter_label_in(scope, f).to_owned(),
                glyph: None,
                hint: None,
                count: Some(n),
                danger: false,
                disabled: false,
                on: f == current,
                pick: Pick::Filter(f),
            })
        })
        .collect()
}

/// The menu of the order: the orders (that of a table's column with no line here comes last while it
/// is on), the other way round, and beside the table the summary. The view has its own switch.
pub fn order_menu(scope: Option<Kind>, now: Order, view: ViewMode, side: bool) -> Vec<Entry> {
    let mut keys = sorts_in(scope);
    if !keys.contains(&now.by) {
        keys.push(now.by);
    }
    let mut v = vec![Entry::Head(L("Order", "Порядок"))];
    v.extend(
        keys.into_iter()
            .map(|k| choice(capital(sort_label_in(scope, k)), k == now.by, Pick::Sort(k))),
    );
    v.push(Entry::Sep);
    v.push(choice(
        L("The other way round", "В обратном порядке").to_owned(),
        now.turned,
        Pick::Turn,
    ));
    if view == ViewMode::Table {
        v.push(Entry::Sep);
        v.push(choice(L("Summary and queue beside it", "Сводка и очередь рядом").to_owned(), side, Pick::Side));
    }
    v
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |a| a.to_uppercase().chain(c).collect())
}

/// The menu of the table's heading, all of it in sight: the columns in the groups Classic's menu
/// has, what the rows are gathered under, the line of sums, the way back. `note`: why a column
/// that is on is not there.
pub fn columns_menu(l: &ListTable, note: impl Fn(Column) -> Option<&'static str>) -> Vec<Entry> {
    let heads = [
        L("Download", "Загрузка"),
        L("Network", "Сеть"),
        L("Seeding and dates", "Раздача и даты"),
        L("Labels and place", "Метки и место"),
    ];
    let table = |label: &str, on: bool, act: TableAct| match choice(
        label.to_owned(),
        on,
        Pick::Table(act),
    ) {
        Entry::Item(i) => i,
        _ => unreachable!("a choice is an item"),
    };
    let mut v = Vec::new();
    for (head, cols) in heads.into_iter().zip(Column::GROUPS) {
        v.push(Entry::Head(head));
        for &c in cols.iter().filter(|c| ListTable::ALL.contains(c)) {
            let on = !l.hidden.contains(&c);
            let name = match c {
                Column::Progress => L("Done and copies", "Готово и копии"),
                Column::Day => L("Sent in 24 hours", "Отдано за сутки"),
                Column::Status => L("State", "Состояние"),
                c => c.name(),
            };
            v.push(Entry::Item(Item {
                hint: note(c).filter(|_| on),
                ..table(name, on, TableAct::Column(c))
            }));
        }
    }
    v.push(Entry::Head(L("Group rows", "Группировка")));
    for g in GroupBy::ALL {
        let name = if g == GroupBy::Status {
            L("By state", "По состоянию")
        } else {
            g.name()
        };
        v.push(Entry::Item(table(name, l.group == g, TableAct::Group(g))));
    }
    v.push(Entry::Sep);
    v.push(Entry::Item(table(
        L("Sums under the list", "Итоги под списком"),
        l.totals,
        TableAct::Totals,
    )));
    v.push(Entry::Item(table(
        L("Reset the columns", "Сбросить колонки"),
        false,
        TableAct::Reset,
    )));
    v
}

/// The choices of the category select: all, each category, none; then the tracker filter's
/// lines with their counts (`find::tracker_groups`), when a torrent has a tracker.
pub fn cat_menu(
    cats: &[String],
    current: &Cat,
    trackers: &[(super::find::TrackerFilter, usize)],
) -> Vec<Entry> {
    let mut v = vec![choice(
        Cat::All.label(),
        *current == Cat::All,
        Pick::Cat(Cat::All),
    )];
    for c in cats {
        let cat = Cat::Named(c.clone());
        v.push(choice(c.clone(), *current == cat, Pick::Cat(cat)));
    }
    v.push(choice(
        Cat::None.label(),
        *current == Cat::None,
        Pick::Cat(Cat::None),
    ));
    if !trackers.is_empty() {
        v.push(Entry::Head(L("Trackers", "Трекеры")));
        for (f, n) in trackers {
            let cat = Cat::Tracker(f.clone());
            v.push(Entry::Item(Item {
                count: Some(*n),
                ..match choice(f.label(), *current == cat, Pick::Cat(cat)) {
                    Entry::Item(i) => i,
                    _ => unreachable!("a choice is an item"),
                }
            }));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    fn labels(v: &[Entry]) -> Vec<String> {
        v.iter()
            .map(|e| match e {
                Entry::Sep | Entry::Head(_) => "—".to_owned(),
                Entry::Item(i) => i.label.clone(),
            })
            .collect()
    }

    fn item(menu: &[Entry], act: RowAct) -> Option<&Item> {
        menu.iter().find_map(|e| match e {
            Entry::Item(i) if i.pick == Pick::Row(act) => Some(i),
            _ => None,
        })
    }

    /// The menu's lines and those of its lists.
    fn whole(t: &Torrent) -> Vec<String> {
        let menu = row_menu(t, t.kind);
        let mut all = labels(&menu);
        for e in &menu {
            if let Entry::Item(i) = e
                && let Pick::Row(act) = i.pick
            {
                all.extend(labels(&submenu(t, act).unwrap_or_default()));
            }
        }
        all
    }

    #[test]
    fn the_columns_menu_has_every_column_and_group_once() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let l = ListTable::default();
        let menu = columns_menu(&l, |c| (c == Column::Tracker).then_some("no room"));
        let of = |act| {
            let mut found = menu.iter().filter_map(|e| match e {
                Entry::Item(i) if i.pick == Pick::Table(act) => Some(i),
                _ => None,
            });
            let one = found.next().unwrap_or_else(|| panic!("no line for {act:?}"));
            assert!(found.next().is_none(), "two lines for {act:?}");
            one
        };
        for c in ListTable::ALL.into_iter().filter(|c| *c != Column::Name) {
            let i = of(TableAct::Column(c));
            assert_eq!(i.on, !l.hidden.contains(&c), "{c:?}");
            assert_eq!(i.hint.is_some(), c == Column::Tracker);
        }
        assert!(of(TableAct::Group(GroupBy::Status)).on);
        assert!(of(TableAct::Totals).on);
        assert!(TableAct::Totals.stays() && !TableAct::Reset.stays());
    }

    #[test]
    fn air_menu_has_no_queue_and_removes_from_air() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Air, StateName::Seeding);
        t.content = ContentHint::Video;
        let got = labels(&row_menu(&t, Kind::Air));
        assert_eq!(
            got,
            [
                "Pause",
                "Open folder",
                "Play in your player",
                "Details",
                "—",
                "Category, tags, limits…",
                "Rename…",
                "Use existing folder…",
                "Check files",
                "—",
                "Copy",
                "More",
                "—",
                "Remove from Air…",
            ]
        );
        assert_eq!(
            labels(&submenu(&t, RowAct::MoreMenu).unwrap()),
            [
                "Announce now",
                "Add peers…",
                "Replace tracker address…",
                "Save .torrent…",
                "Start super seeding"
            ]
        );
    }

    #[test]
    fn intake_menu_moves_files_and_in_the_queue() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Queued);
        t.queue_pos = Some(0);
        let menu = row_menu(&t, Kind::Intake);
        let got = labels(&menu);
        assert_eq!(got[..3], ["Pause", "Force start", "Open folder"]);
        assert!(got.contains(&"Move files…".to_owned()));
        assert!(
            !got.contains(&"Use existing folder…".to_owned()),
            "a download has it under More: its menu stays short"
        );
        assert_eq!(labels(&submenu(&t, RowAct::MoreMenu).unwrap())[0], "Use existing folder…");
        // One that found a part of its files in a folder goes on by downloading the rest there.
        let mut part = torrent("p", Kind::Intake, StateName::Paused);
        part.found_part = Some(Default::default());
        let got = labels(&row_menu(&part, Kind::Intake));
        assert_eq!(got[0], "Download the rest here");
        assert!(!got.contains(&"Resume".to_owned()));
        assert!(
            !got.contains(&"Play in your player".to_owned()),
            "nothing to play before a byte came in"
        );
        assert!(
            !whole(&t).contains(&"Start super seeding".to_owned()),
            "super seeding waits for the download to finish"
        );
        assert_eq!(got.last().unwrap(), "Remove…");
        let queue = submenu(&t, RowAct::QueueMenu).unwrap();
        assert_eq!(
            labels(&queue),
            [
                "Move up in queue",
                "Move down in queue",
                "Move to top of queue",
                "Move to bottom of queue"
            ],
            "starting past the queue stands in the menu itself while it waits"
        );
        assert!(
            item(&queue, RowAct::QueueUp).unwrap().disabled,
            "the first in line cannot move up"
        );
        assert!(item(&queue, RowAct::QueueTop).unwrap().disabled);
        // Once it runs that line is the queue's, and it leads back when it was used.
        t.state = StateName::Downloading;
        t.forced = true;
        assert!(!labels(&row_menu(&t, Kind::Intake)).contains(&"Back to the queue".to_owned()));
        let queue = submenu(&t, RowAct::QueueMenu).unwrap();
        assert_eq!(labels(&queue)[..2], ["Back to the queue", "—"]);
        let mut done = torrent("d", Kind::Intake, StateName::Done);
        done.finished = true;
        done.super_seeding = true;
        let menu = row_menu(&done, Kind::Intake);
        assert!(item(&menu, RowAct::QueueMenu).is_none(), "no place in it");
        let got = whole(&done);
        assert!(got.contains(&"Force start".to_owned()));
        // Its limit raised since: it goes on. Past it, the line asks first (issue #39).
        assert_eq!(got[0], "Resume seeding");
        done.limits_hit.ratio = true;
        assert_eq!(labels(&row_menu(&done, Kind::Intake))[0], "Resume seeding…");
        // A finished download paused by hand: «⋯» is where seeding starts again, as Tablo's
        // panel opens the folder with its wide button.
        let mut stood = torrent("s", Kind::Intake, StateName::Paused);
        stood.finished = true;
        assert_eq!(labels(&row_menu(&stood, Kind::Intake))[0], "Resume seeding");
        let air = torrent("a", Kind::Air, StateName::Paused);
        assert_eq!(labels(&row_menu(&air, Kind::Air))[0], "Resume");
        assert!(!got.contains(&"Move up in queue".to_owned()));
        assert!(got.contains(&"Stop super seeding".to_owned()));
        assert!(
            !got.contains(&sequential_label().to_owned()),
            "nothing left to fetch, no order to choose"
        );
    }

    #[test]
    fn the_piece_order_is_two_ticked_toggles_for_downloads_only() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Downloading);
        t.queue_pos = Some(1);
        t.sequential = true;
        let more = submenu(&t, RowAct::MoreMenu).unwrap();
        assert_eq!(
            labels(&more)[7..],
            [
                "—",
                "Download in sequential order",
                "Download first and last pieces first"
            ]
        );
        assert!(item(&more, RowAct::Sequential).unwrap().on);
        assert!(!item(&more, RowAct::FirstLast).unwrap().on);
        assert!(
            item(&more, RowAct::Sequential).unwrap().glyph.is_none(),
            "a tick, not an icon"
        );
        let air = torrent("a", Kind::Air, StateName::Seeding);
        let more = submenu(&air, RowAct::MoreMenu).unwrap();
        assert!(item(&more, RowAct::Sequential).is_none());
    }

    /// Issue #29: "Mark as complete…" stands under "More" for a download that is not complete,
    /// beside "Use existing folder…"; never for Air, a finished download or one being checked.
    #[test]
    fn an_unfinished_download_can_be_marked_complete_from_more() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let t = torrent("x", Kind::Intake, StateName::Paused);
        let more = submenu(&t, RowAct::MoreMenu).unwrap();
        assert_eq!(labels(&more)[1], "Mark as complete…");
        assert!(item(&more, RowAct::MarkComplete).is_some());
        let air = torrent("a", Kind::Air, StateName::Seeding);
        let mut seeding = torrent("s", Kind::Intake, StateName::Seeding);
        seeding.finished = true;
        let checking = torrent("c", Kind::Intake, StateName::Checking);
        for t in [air, seeding, checking] {
            let more = submenu(&t, RowAct::MoreMenu).unwrap();
            assert!(item(&more, RowAct::MarkComplete).is_none(), "{}", t.name);
        }
        set_lang(Lang::Ru);
        let more = submenu(&t, RowAct::MoreMenu).unwrap();
        set_lang(Lang::En);
        assert_eq!(labels(&more)[1], "Отметить завершённой…");
    }

    /// A download waiting for its check offers to go first, beside "Check files"; one being
    /// checked or not checked at all does not (issue #10).
    #[test]
    fn a_download_waiting_for_its_check_can_go_first() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Checking);
        assert!(t.check_waits());
        let menu = row_menu(&t, Kind::Intake);
        let first = item(&menu, RowAct::CheckFirst).expect("waiting: it can go first");
        assert_eq!(first.label, "Check first");
        let at = |act| {
            menu.iter()
                .position(|e| matches!(e, Entry::Item(i) if i.pick == Pick::Row(act)))
                .unwrap()
        };
        assert_eq!(at(RowAct::CheckFirst), at(RowAct::Check) + 1);
        t.check_fraction = Some(0.3);
        assert!(item(&row_menu(&t, Kind::Intake), RowAct::CheckFirst).is_none());
        let seeding = torrent("s", Kind::Intake, StateName::Seeding);
        assert!(item(&row_menu(&seeding, Kind::Intake), RowAct::CheckFirst).is_none());
        // Issue #32: it downloads what is missing, and its files on the disk wait in the line.
        let mut part = torrent("p", Kind::Intake, StateName::Downloading);
        assert!(item(&row_menu(&part, Kind::Intake), RowAct::CheckFirst).is_none());
        part.rest = Some(crate::api::RestRow { bytes: 5, fraction: None });
        assert!(item(&row_menu(&part, Kind::Intake), RowAct::CheckFirst).is_some());
        part.rest = Some(crate::api::RestRow { bytes: 5, fraction: Some(0.1) });
        assert!(item(&row_menu(&part, Kind::Intake), RowAct::CheckFirst).is_none());
    }

    #[test]
    fn a_list_in_the_menus_place_leads_back() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Downloading);
        t.queue_pos = Some(1);
        let menu = row_menu(&t, Kind::Intake);
        for act in [RowAct::QueueMenu, RowAct::CopyMenu, RowAct::MoreMenu] {
            let line = item(&menu, act).unwrap();
            assert_eq!(line.hint, Some("›"));
            let list = in_place(&t, act);
            let Entry::Item(back) = &list[0] else {
                panic!("the way back comes first");
            };
            assert_eq!((&back.label, &back.pick), (&line.label, &Pick::Back));
            assert_eq!(list[2..], submenu(&t, act).unwrap());
        }
        assert!(submenu(&t, RowAct::Check).is_none());
    }

    #[test]
    fn every_command_with_a_key_says_which() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Downloading);
        t.queue_pos = Some(2);
        let mut menu = row_menu(&t, Kind::Intake);
        for act in [RowAct::QueueMenu, RowAct::CopyMenu, RowAct::MoreMenu] {
            menu.extend(submenu(&t, act).unwrap());
        }
        for (act, key) in [
            (RowAct::Pause, "Space"),
            (RowAct::Force, "Ctrl+Shift+F"),
            (RowAct::Check, "Ctrl+Shift+R"),
            (RowAct::Announce, "Ctrl+Shift+U"),
            (RowAct::Details, "Enter"),
            (RowAct::Edit, "Alt+Enter"),
            (RowAct::Rename, "F2"),
            (RowAct::OpenFolder, "Ctrl+E"),
            (RowAct::CopyName, "Ctrl+C"),
            (RowAct::CopyMagnet, "Ctrl+Shift+C"),
            (RowAct::SaveTorrent, "Ctrl+S"),
            (RowAct::QueueUp, "Alt+↑"),
            (RowAct::QueueDown, "Alt+↓"),
            (RowAct::QueueTop, "Alt+Home"),
            (RowAct::QueueBottom, "Alt+End"),
            (RowAct::Remove, "Del"),
        ] {
            assert_eq!(item(&menu, act).and_then(|i| i.hint), Some(key), "{act:?}");
            // A hint with a modifier names a key the window binds.
            if key.contains('+') && !key.starts_with("Alt+↑") && !key.starts_with("Alt+↓") {
                assert!(
                    super::super::actions::KEYS
                        .iter()
                        .any(|(_, shown)| *shown == key),
                    "{key} is not bound"
                );
            }
        }
    }

    #[test]
    fn the_menu_fits_a_short_window() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        // The longest menu: a queued download that plays and seeds.
        let mut t = torrent("x", Kind::Intake, StateName::Queued);
        t.queue_pos = Some(3);
        t.content = ContentHint::Video;
        t.progress_bytes = 10;
        let menu = row_menu(&t, Kind::Intake);
        let items = menu.iter().filter(|e| matches!(e, Entry::Item(_))).count();
        let seps = menu.len() - items;
        // A dozen and one lines at the very most; 34 px a line, 9 a separator, 10 of padding:
        // two thirds of a 960×640 window, and the rest of it stays in sight.
        assert!(items <= 13, "{items} lines");
        assert!(
            items * 34 + seps * 9 + 10 <= 490,
            "{items} lines, {seps} separators"
        );
        // An ordinary one has ten and the one that removes it.
        let t = torrent("x", Kind::Air, StateName::Seeding);
        let menu = row_menu(&t, Kind::Air);
        assert!(menu.iter().filter(|e| matches!(e, Entry::Item(_))).count() <= 11);
        set_lang(Lang::En);
    }

    #[test]
    fn only_a_public_download_offers_a_dht_search() {
        let offered = |t: &Torrent| item(&submenu(t, RowAct::MoreMenu).unwrap(), RowAct::SearchDht).is_some();
        let mut t = torrent("x", Kind::Intake, StateName::Downloading);
        assert!(offered(&t));
        t.private = true;
        assert!(!offered(&t));
        assert!(!offered(&torrent("y", Kind::Air, StateName::Seeding)));
    }

    #[test]
    fn copy_opens_name_hash_magnet_comment_and_path() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let t = torrent("x", Kind::Intake, StateName::Seeding);
        assert_eq!(
            item(&row_menu(&t, Kind::Intake), RowAct::CopyMenu).and_then(|i| i.hint),
            Some("›")
        );
        assert_eq!(
            labels(&copy_menu(&t)),
            [
                "Name",
                "Info hash v1",
                "Info hash v2",
                "Magnet link",
                "Comment",
                "Content path"
            ]
        );
        // The v2 hash only for a v2 or hybrid torrent.
        assert!(item(&copy_menu(&t), RowAct::CopyHashV2).unwrap().disabled);
        let mut v2 = t.clone();
        v2.info_hash_v2 = Some("ab".repeat(32));
        assert!(!item(&copy_menu(&v2), RowAct::CopyHashV2).unwrap().disabled);
    }

    #[test]
    fn selects_mark_the_current_choice() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let now = Order { by: SortKey::Name, turned: true };
        let s = order_menu(Some(Kind::Air), now, ViewMode::Rows, true);
        assert_eq!(
            labels(&s),
            [
                "—", "By state", "By name", "By speed", "By size", "By amount shared", "By date added",
                "—", "The other way round"
            ]
        );
        let on = |v: &[Entry]| {
            let on = v.iter().filter_map(|e| e.item()).filter(|i| i.on);
            on.map(|i| i.label.clone()).collect::<Vec<_>>()
        };
        assert_eq!(on(&s), ["By name", "The other way round"]);
        // The queue is seen in the order by state; the table's own column has a line while it is on.
        let peers = Order { by: SortKey::Col(Column::Peers), turned: false };
        let s = order_menu(None, peers, ViewMode::Table, true);
        assert_eq!(labels(&s)[1], "By state and queue");
        assert_eq!(on(&s), ["By peers", "Summary and queue beside it"]);
        let c = cat_menu(&["Linux".to_owned()], &Cat::None, &[]);
        assert_eq!(labels(&c), ["All categories", "Linux", "No category"]);
        assert!(matches!(&c[2], Entry::Item(i) if i.on));
        // The tracker filter follows the categories, with its counts.
        use crate::views::list::find::TrackerFilter;
        let picked = Cat::Tracker(TrackerFilter::Site("example.net".into()));
        let c = cat_menu(
            &[],
            &picked,
            &[
                (TrackerFilter::Trackerless, 1),
                (TrackerFilter::Site("example.net".into()), 3),
            ],
        );
        assert_eq!(
            labels(&c),
            ["All categories", "No category", "—", "Trackerless", "example.net"]
        );
        assert!(matches!(&c[4], Entry::Item(i) if i.on && i.count == Some(3)));
    }
}
