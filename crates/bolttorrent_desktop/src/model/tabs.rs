//! The tabs of the bar, one list or two, and what is selected, picked and looked for in the open one.

use super::*;
use crate::views::after::After as _;

impl AppModel {
    /// The tabs as they show: one list while there is one network (`air_on`).
    pub fn tabs(&self) -> Tabs {
        Tabs {
            merged: self.merged(),
            ..self.prefs.layout.tabs.clone()
        }
    }

    /// All torrents show in one list: the way it is until the user gives the two networks a
    /// tab each, and always while seeding through a VPN is off.
    pub fn merged(&self) -> bool {
        self.prefs.layout.tabs.merged || !self.air_on()
    }

    /// A tab's name: the user's, or its own.
    pub fn tab_name(&self, t: TabId) -> String {
        self.prefs.layout.tabs.name(t)
    }

    /// The name of a network's tab («Загрузки», or what the user called it).
    pub fn kind_name(&self, k: Kind) -> String {
        self.tab_name(TabId::of(k))
    }

    /// The torrents the open list shows: its tab's, or all of them in the merged tab.
    pub fn list_torrents(&self) -> Vec<&Torrent> {
        if self.merged() {
            self.snap
                .as_deref()
                .map(|s| s.torrents.iter().collect())
                .unwrap_or_default()
        } else {
            self.torrents_of(self.mode)
        }
    }

    /// The network the list is limited to; none in the merged tab.
    pub fn scope(&self) -> Option<Kind> {
        (!self.merged()).then_some(self.mode)
    }

    /// The tab the bar lights up.
    pub fn active_tab(&self) -> TabId {
        if self.stats_open {
            TabId::Stats
        } else if self.merged() {
            TabId::All
        } else {
            TabId::of(self.mode)
        }
    }

    /// The list's filter: each tab keeps its own, the merged tab too.
    pub fn cur_filter(&self) -> Filter {
        if self.merged() {
            self.merged_filter
        } else {
            *self.filter.get(self.mode)
        }
    }

    /// The list's order: each tab keeps its own, the merged tab too.
    pub fn cur_order(&self) -> Order {
        let mut o = self.prefs.layout.tablo.orders;
        *o.of(self.scope())
    }

    /// The torrents of a network in its first filter chip («Отдают», «Качаются»): what the
    /// tab's number says.
    pub fn active_count(&self, kind: Kind) -> usize {
        self.torrents_of(kind)
            .into_iter()
            .filter(|t| crate::views::list::sort::passes(kind, Filter::Active, t))
            .count()
    }

    pub fn set_mode(&mut self, m: Kind, cx: &mut Context<Self>) {
        let m = self.open_kind(m);
        // In the merged tab both lists stay: only what the tiles speak of changes.
        if self.merged() {
            self.mode = m;
            self.stats_open = false;
            cx.notify();
            return;
        }
        self.mode = m;
        self.stats_open = false;
        self.details = None;
        self.search.clear();
        self.picked.clear();
        self.range_anchor = None;
        cx.notify();
    }

    /// Opens a tab of the bar.
    pub fn open_tab(&mut self, t: TabId, cx: &mut Context<Self>) {
        match t {
            TabId::Stats => self.open_stats(cx),
            TabId::All => self.close_stats(cx),
            TabId::Air | TabId::Intake => {
                if let Some(k) = t.kind() {
                    self.set_mode(k, cx);
                }
            }
        }
    }

    /// Ctrl+1, 2, 3: the tab in that place of the bar. Past the last one, Ctrl+3 still opens a
    /// hidden Statistics.
    pub fn open_tab_at(&mut self, i: usize, cx: &mut Context<Self>) {
        let shown = self.tabs().shown();
        match shown.get(i) {
            Some(&t) => self.open_tab(t, cx),
            None if self.tabs().stats_hidden => self.open_stats(cx),
            None => {}
        }
    }

    /// How many tabs Ctrl and a number open: a hidden Statistics too.
    pub fn tabs_by_keys(&self) -> usize {
        let tabs = self.tabs();
        tabs.shown().len() + usize::from(tabs.stats_hidden)
    }

    /// Changes the tabs' arrangement (and saves it with the layout). Merging carries the
    /// selection over to both lists; splitting gives each list back only its own.
    pub fn edit_tabs(&mut self, edit: impl FnOnce(&mut Tabs), cx: &mut Context<Self>) {
        let was = self.merged();
        // Edited as they show. While one list is all there can be, the choice to split it
        // stays as it was.
        let mut tabs = self.tabs();
        edit(&mut tabs);
        if tabs.merged == was {
            tabs.merged = self.prefs.layout.tabs.merged;
        }
        let tabs = tabs.normalized();
        if tabs == self.prefs.layout.tabs {
            return;
        }
        self.edit_layout(|l| l.tabs = tabs, cx);
        self.relist(was);
        cx.notify();
    }

    /// The lists became one or two (`was`: one before): the selection goes over to both, or
    /// each list gets back only its own.
    pub(super) fn relist(&mut self, was: bool) {
        let now = self.merged();
        if was != now {
            self.range_anchor = None;
        }
        if now && !was {
            let sel = self.selected.get(self.mode).clone();
            self.selected = PerKind {
                air: sel.clone(),
                intake: sel,
            };
            self.picked.clear();
        } else if was && !now {
            for k in [Kind::Air, Kind::Intake] {
                let keep = self
                    .selected
                    .get(k)
                    .as_deref()
                    .is_some_and(|h| self.kind_of(h) == Some(k));
                if !keep {
                    *self.selected.get_mut(k) = None;
                }
            }
            self.picked.clear();
            self.search.clear();
        }
    }

    pub fn open_stats(&mut self, cx: &mut Context<Self>) {
        // Statistics in a window of their own come forward instead.
        if self.prefs.layout.windows.stats.open {
            cx.emit(RaisePanel(Panel::Stats));
            return;
        }
        self.stats_open = true;
        self.details = None;
        cx.notify();
    }

    /// What Statistics tells of and over which period (its key, "30d"), kept for the next start.
    pub fn edit_stats(
        &mut self,
        edit: impl FnOnce(&mut crate::prefs::StatsPrefs),
        cx: &mut Context<Self>,
    ) {
        let was = self.prefs.stats.clone();
        edit(&mut self.prefs.stats);
        if self.prefs.stats == was {
            return;
        }
        let stats = self.prefs.stats.clone();
        self.keep(|path| stats.save_to(path), cx);
        cx.notify();
    }

    /// Back from Statistics to the tab that was open.
    pub fn close_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_open {
            self.stats_open = false;
            cx.notify();
        }
    }

    /// Selects a torrent named elsewhere than in the list, and brings its row into the list
    /// whatever the list is narrowed to.
    pub fn show_in_list(&mut self, hash: String, cx: &mut Context<Self>) {
        self.reveal_row = Some(hash.clone());
        self.select(Some(hash), cx);
    }

    pub fn select(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        self.set_selected(hash);
        cx.notify();
    }

    /// The selection of the open list; the merged tab has one for both networks, so the
    /// tiles' switch between them keeps it.
    pub(super) fn set_selected(&mut self, hash: Option<String>) {
        // E.g. right-clicking outside the old selection must retarget Delete as well.
        self.range_anchor = None;
        if hash.as_ref().is_none_or(|h| !self.picked.contains(h)) {
            self.picked.clear();
        }
        if self.merged() {
            self.selected = PerKind {
                air: hash.clone(),
                intake: hash,
            };
        } else {
            *self.selected.get_mut(self.mode) = hash;
        }
    }

    /// The selected torrent of the open tab, if it belongs to it (the merged tab has both).
    pub fn selected_torrent(&self) -> Option<&Torrent> {
        self.selected
            .get(self.mode)
            .as_deref()
            .and_then(|h| self.torrent(h))
            .filter(|t| self.merged() || t.kind == self.mode)
    }

    pub fn set_search(&mut self, s: String, cx: &mut Context<Self>) {
        self.search = s;
        cx.notify();
    }

    /// Picks a stretch of the graph and asks the engine what moved in it.
    pub fn set_brush(&mut self, brush: Option<Brush>, cx: &mut Context<Self>) {
        self.brush = brush;
        self.shares = None;
        cx.notify();
        let Some(b) = brush else { return };
        let call = self.backend.window(self.chart_span(), b.from, b.to);
        cx.after_ok(call, move |m, shares, cx| {
            // Drop a late answer for a band that was moved meanwhile.
            if m.brush == Some(b) {
                m.shares = Some(shares);
                cx.notify();
            }
        });
    }

    pub fn set_picked(&mut self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.range_anchor = None;
        self.picked = hashes;
        if !self.picked.is_empty()
            && self
                .selected
                .get(self.mode)
                .as_ref()
                .is_none_or(|h| !self.picked.contains(h))
        {
            self.set_selected(self.picked.first().cloned());
        }
        cx.notify();
    }

    /// Both views know their final rows only after applying their own sidebar/chip filters.
    /// Drop hidden targets together, including the fallback used by window shortcuts.
    pub(crate) fn retain_visible(&mut self, rows: &[String], cx: &mut Context<Self>) {
        let selected = self.selected.get(self.mode).as_ref();
        let hidden = selected.is_some_and(|h| !rows.contains(h) && self.torrent(h).is_some());
        let before = self.picked.len();
        if before > 0 {
            let visible: HashSet<_> = rows.iter().collect();
            self.picked.retain(|h| visible.contains(h));
        }
        if hidden {
            self.set_selected(self.picked.first().cloned());
        }
        if hidden || before != self.picked.len() {
            self.range_anchor = None;
            // A list asks for this while it is drawn, and GPUI drops what is told then: the
            // column of the torrent that has just left the list stood empty until the engine's
            // next second. Told after the frame, the window is drawn again at once.
            let me = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = me.update(cx, |_, cx| cx.notify());
            });
        }
    }

    /// Mouse and keyboard use the same range in the displayed order of either list.
    pub(crate) fn pick_row(
        &mut self,
        rows: &[String],
        hash: &str,
        toggle: bool,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        let current = self.selected.get(self.mode).as_ref();
        if toggle {
            if self.picked.is_empty() {
                self.picked
                    .extend(current.filter(|h| rows.contains(h)).cloned());
            }
            let next = if let Some(i) = self.picked.iter().position(|h| h == hash) {
                self.picked.remove(i);
                current
                    .filter(|h| self.picked.contains(h))
                    .or(self.picked.last())
                    .cloned()
            } else {
                self.picked.push(hash.to_owned());
                Some(hash.to_owned())
            };
            self.select(next, cx);
            return;
        }
        let index = |h: &String| rows.iter().position(|r| r == h);
        let anchor = self.range_anchor.as_ref().or(current).and_then(index);
        if extend
            && let Some(a) = anchor
            && let Some(b) = rows.iter().position(|h| h == hash)
        {
            self.picked = rows[a.min(b)..=a.max(b)].to_vec();
            self.set_selected(Some(hash.to_owned()));
            self.range_anchor = Some(rows[a].clone());
        } else {
            self.picked.clear();
            self.set_selected(Some(hash.to_owned()));
        }
        cx.notify();
    }

    pub(crate) fn invert_picked(&mut self, rows: &[String], cx: &mut Context<Self>) {
        let picked = if self.picked.is_empty() {
            self.selected.get(self.mode).as_slice()
        } else {
            &self.picked
        };
        let next = crate::views::list::find::inverted(rows, picked);
        if next.is_empty() {
            // Unlike Esc, inverting all must not leave the cursor as a fallback target.
            self.select(None, cx);
        } else {
            self.set_picked(next, cx);
        }
    }

    pub fn set_filter(&mut self, f: Filter, cx: &mut Context<Self>) {
        if self.merged() {
            self.merged_filter = f;
        } else {
            *self.filter.get_mut(self.mode) = f;
        }
        self.picked.clear();
        self.range_anchor = None;
        cx.notify();
    }

    /// The list in the order of `k`; picked again, the same order turns round.
    pub fn set_sort(&mut self, k: SortKey, cx: &mut Context<Self>) {
        let now = self.cur_order();
        let next = Order {
            by: k,
            turned: now.by == k && !now.turned,
        };
        let scope = self.scope();
        self.edit_layout(|l| *l.tablo.orders.of(scope) = next, cx);
    }

    /// The order of every torrent's file list (Classic's header, Tablo's select and ↑↓); kept
    /// in the layout.
    pub fn set_file_order(&mut self, order: crate::layout::FileOrder, cx: &mut Context<Self>) {
        if self.prefs.layout.files != order {
            self.edit_layout(|l| l.files = order, cx);
        }
    }

    /// The order of Classic's table of a torrent's trackers; kept in the layout.
    pub fn set_tracker_order(&mut self, order: crate::layout::TrackerOrder, cx: &mut Context<Self>) {
        if self.prefs.layout.trackers != order {
            self.edit_layout(|l| l.trackers = order, cx);
        }
    }

    pub fn set_view(&mut self, v: ViewMode, cx: &mut Context<Self>) {
        self.view = v;
        self.edit_layout(|l| l.tablo.view = v, cx);
        cx.notify();
    }

    pub fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.side_open = !self.side_open;
        cx.notify();
    }
}
