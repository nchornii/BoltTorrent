//! The right-click menu of a sidebar filter (qBittorrent 5.3): start, force start, stop or
//! remove every torrent the filter holds, whatever is picked in the table.

use std::rc::Rc;

use gpui_kit::{Context, Pixels, Point, Window};

use crate::{
    api::Torrent,
    i18n::{L, Lang, lang},
    views::list::{actions as row_actions, menu::can_force, sort::starts},
};

use super::{ClassicView, Pop};

/// Which torrents a filter holds.
pub(super) type Pass = Rc<dyn Fn(&Torrent) -> bool>;

/// What the menu does to the filter's torrents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterAct {
    Start,
    ForceStart,
    Stop,
    Remove,
}

/// The torrents `act` changes among `list`: paused ones start and failed ones try again, running
/// ones stop, those not forced yet start forced; remove takes them all.
pub(super) fn affected<'a>(list: &[&'a Torrent], act: FilterAct) -> Vec<&'a Torrent> {
    list.iter()
        .copied()
        .filter(|t| match act {
            FilterAct::Start => starts(t),
            FilterAct::ForceStart => can_force(t) && !t.forced,
            FilterAct::Stop => !starts(t),
            FilterAct::Remove => true,
        })
        .collect()
}

impl ClassicView {
    /// The torrents of the open network (or of both, merged) that `pass` holds.
    fn filter_members(&self, pass: &Pass, cx: &Context<Self>) -> Vec<Torrent> {
        let scope = self.filters_for;
        self.model
            .read(cx)
            .list_torrents()
            .into_iter()
            .filter(|t| scope.is_none_or(|k| t.kind == k) && pass(t))
            .cloned()
            .collect()
    }

    fn run_filter_act(&mut self, pass: &Pass, act: FilterAct, cx: &mut Context<Self>) {
        let all = self.filter_members(pass, cx);
        let refs: Vec<&Torrent> = all.iter().collect();
        let targets = affected(&refs, act);
        let hash = |t: &&Torrent| t.info_hash.clone();
        let hashes: Vec<String> = targets.iter().map(hash).collect();
        if hashes.is_empty() {
            return;
        }
        match act {
            FilterAct::Start | FilterAct::Stop => {
                row_actions::set_paused(&self.model, hashes, act == FilterAct::Stop, cx)
            }
            FilterAct::ForceStart => {
                let (past, rest): (Vec<&Torrent>, Vec<&Torrent>) =
                    targets.into_iter().partition(|t| crate::stops::asks(t));
                let model = self.model.clone();
                let of = |list: Vec<&Torrent>| list.iter().map(hash).collect();
                row_actions::force(&model, of(rest), of(past), true, cx);
            }
            FilterAct::Remove => self
                .model
                .update(cx, |m, cx| m.ask_remove(Some(hashes), cx)),
        }
    }

    /// The menu of a filter's line; `more` stands over what it does to the torrents.
    pub(super) fn filter_menu(
        &mut self,
        pass: Pass,
        mut more: Vec<Pop>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !more.is_empty() {
            more.push(Pop::Sep);
        }
        more.extend(self.filter_lines(&pass, cx));
        self.popup(at, more, window, cx);
    }

    /// The menu of a group's heading in the table.
    pub(super) fn group_menu(
        &mut self,
        pass: Pass,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = pass.clone();
        let more = vec![
            Pop::item(
                L("Select the group", "Выделить группу"),
                Some("list-checks"),
                move |this, _, cx| {
                    let hashes: Vec<String> = {
                        let m = this.model.read(cx);
                        this.rows
                            .iter()
                            .filter(|h| m.torrent(h).is_some_and(|t| all(t)))
                            .cloned()
                            .collect()
                    };
                    this.model.update(cx, |m, cx| m.set_picked(hashes, cx));
                },
            ),
            Pop::Sep,
            Pop::item(
                L("Fold every group", "Свернуть все группы"),
                Some("chevron-right"),
                |this, _, cx| this.fold_groups(true, cx),
            ),
            Pop::item(
                L("Unfold every group", "Развернуть все группы"),
                Some("chevron-down"),
                |this, _, cx| this.fold_groups(false, cx),
            ),
        ];
        self.filter_menu(pass, more, at, window, cx);
    }

    /// What can be done to every torrent of a filter at once.
    fn filter_lines(&self, pass: &Pass, cx: &Context<Self>) -> Vec<Pop> {
        let all = self.filter_members(pass, cx);
        let refs: Vec<&Torrent> = all.iter().collect();
        let n = |act| affected(&refs, act).len();
        let line = |en: &str, ru: &str, act: FilterAct| {
            let count = n(act);
            let label = match lang() {
                Lang::En => format!("{en} ({count})"),
                Lang::Ru => format!("{ru} ({count})"),
            };
            let icon = match act {
                FilterAct::Start => "play",
                FilterAct::ForceStart => "fast-forward",
                FilterAct::Stop => "pause",
                FilterAct::Remove => "trash",
            };
            let pass = pass.clone();
            Pop::Item {
                label,
                icon: Some(icon),
                checked: false,
                disabled: count == 0,
                run: Rc::new(move |this, _, cx| this.run_filter_act(&pass, act, cx)),
            }
        };
        vec![
            line("Start torrents", "Запустить раздачи", FilterAct::Start),
            line(
                "Force start torrents",
                "Запустить вне очереди",
                FilterAct::ForceStart,
            ),
            line("Stop torrents", "Остановить раздачи", FilterAct::Stop),
            Pop::Sep,
            line("Remove torrents…", "Убрать раздачи…", FilterAct::Remove),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Kind, StateName};
    use crate::views::list::sort::tests::torrent;

    #[test]
    fn a_filter_acts_on_the_torrents_it_would_change() {
        let a = torrent("a", Kind::Intake, StateName::Downloading);
        let b = torrent("b", Kind::Intake, StateName::Paused);
        let mut c = torrent("c", Kind::Intake, StateName::Seeding);
        c.forced = true;
        let e = torrent("e", Kind::Intake, StateName::Error);
        let list = [&a, &b, &c, &e];
        let names = |v: Vec<&Torrent>| v.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(affected(&list, FilterAct::Start)), ["b", "e"]);
        assert_eq!(names(affected(&list, FilterAct::Stop)), ["a", "c"]);
        assert_eq!(
            names(affected(&list, FilterAct::ForceStart)),
            ["a", "b", "e"]
        );
        assert_eq!(affected(&list, FilterAct::Remove).len(), 4);
        let air = torrent("air", Kind::Air, StateName::Seeding);
        assert!(affected(&[&air], FilterAct::ForceStart).is_empty(), "Air has no queue");
    }
}
