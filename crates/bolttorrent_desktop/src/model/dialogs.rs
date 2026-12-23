//! What is open over the window, one method each, and in what order Esc closes it.

use super::*;

impl AppModel {
    pub fn open_settings(
        &mut self,
        open: bool,
        section: Option<SettingsSection>,
        cx: &mut Context<Self>,
    ) {
        self.settings_open = open;
        if let Some(s) = section {
            self.settings_section = s;
        }
        cx.notify();
    }

    pub fn ask_remove(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        let hashes = hashes.filter(|h| !h.is_empty());
        // "Confirm when removing" off (qBittorrent): removed from the list at once, the files
        // stay.
        if let Some(list) = &hashes
            && self
                .app
                .as_ref()
                .is_some_and(|a| !a.behaviour.confirm_remove)
        {
            crate::views::list::actions::remove_now(self, list.clone(), cx);
            return;
        }
        self.removing = hashes;
        self.remove_ticked = false;
        cx.notify();
    }

    /// `ask_remove` with the box for the files ticked: Shift+Del. It always asks: "Confirm when
    /// removing" off is about torrents that can be brought back.
    pub fn ask_delete(&mut self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.removing = Some(hashes).filter(|h| !h.is_empty());
        self.remove_ticked = true;
        cx.notify();
    }

    pub fn open_logs(&mut self, open: bool, cx: &mut Context<Self>) {
        self.logs_open = open;
        cx.notify();
    }

    pub fn open_rss(&mut self, open: bool, cx: &mut Context<Self>) {
        self.rss_open = open;
        cx.notify();
    }

    /// Opens Search with `query` in its box and looks for it at once, when there is a source to ask;
    /// without one the words wait in the box.
    pub fn search_for(&mut self, query: String, cx: &mut Context<Self>) {
        let query = query.trim();
        self.search_words = (!query.is_empty()).then(|| query.to_owned());
        self.open_search(true, cx);
    }

    pub fn open_search(&mut self, open: bool, cx: &mut Context<Self>) {
        self.search_open = open;
        cx.notify();
    }

    /// The screen of a qBittorrent on another computer (`views::remote`).
    pub fn open_remote(&mut self, open: bool, cx: &mut Context<Self>) {
        self.remote_open = open;
        cx.notify();
    }

    /// The search plugins dialog, over the search window or on its own.
    pub fn open_plugins(&mut self, open: bool, cx: &mut Context<Self>) {
        self.plugins_open = open;
        cx.notify();
    }

    pub fn open_create(&mut self, open: bool, cx: &mut Context<Self>) {
        self.create_open = open;
        cx.notify();
    }

    /// The create dialog with this file or folder already chosen, to be seeded at once.
    pub fn open_create_from(&mut self, path: String, cx: &mut Context<Self>) {
        self.create_path = Some(path);
        self.open_create(true, cx);
    }

    /// Opens or closes the list «Что починить»; with nothing to mend it does not open.
    pub fn open_fixes(&mut self, open: bool, cx: &mut Context<Self>) {
        let open = open && !crate::views::fixes::of(self).is_empty();
        if self.fixes_open != open {
            self.fixes_open = open;
            self.fixes_hidden = false;
            cx.notify();
        }
    }

    pub fn ask_add_peers(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        self.add_peers_for = hash;
        cx.notify();
    }

    /// Opens or closes the session's Statistics.
    pub fn open_session_stats(&mut self, open: bool, cx: &mut Context<Self>) {
        self.session_stats_open = open;
        cx.notify();
    }

    /// Opens the picture of a month's summary, or closes it (None).
    pub fn open_month_picture(&mut self, month: Option<chrono::NaiveDate>, cx: &mut Context<Self>) {
        self.month_picture = month;
        cx.notify();
    }

    /// Opens «Освободить место»: `disk` ("D:", as `fixes::disk_of` names one) when somebody is
    /// short of room there; None: the disk new downloads go to. It lies over the dialog it was
    /// asked from.
    pub fn open_space(&mut self, disk: Option<String>, cx: &mut Context<Self>) {
        self.space_open = true;
        self.space_disk = disk;
        cx.notify();
    }

    pub fn close_space(&mut self, cx: &mut Context<Self>) {
        self.space_open = false;
        cx.notify();
    }

    /// Opens or closes «Здоровье Эфира»; with Air off, or before any adapter was chosen, it
    /// leads to the setting instead, where everything starts.
    pub fn open_health(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && (self.needs_adapter() || !self.air_on()) {
            return self.pick_adapter(cx);
        }
        self.health_open = open;
        cx.notify();
    }

    /// The network's state in Tablo's title: Air's opens its health, Intake's its settings.
    pub fn open_net_state(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Kind::Air => self.open_health(true, cx),
            Kind::Intake => self.open_connection(cx),
        }
    }

    /// «Добавить ссылки»: the add dialog with these links in it, or, with none in the text, the
    /// page that asks for them. Links are downloaded, whatever tab is open: what Air seeds lies on
    /// this disk. None: the dialog goes.
    pub fn open_links(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let Some(text) = text else {
            return self.open_gate(None, cx);
        };
        let (links, _) = crate::views::dialogs::links::parse_links(&text);
        if links.is_empty() {
            let gate = Gate { kind: Kind::Intake, source: None };
            return self.open_gate(Some(gate), cx);
        }
        self.ask_about(Kind::Intake, links, cx);
    }

    /// Opens "Category, tags, limits" for these torrents, or closes it (None).
    pub fn ask_edit(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.editing = hashes.filter(|h| !h.is_empty());
        self.edit_limits = false;
        cx.notify();
    }

    /// The same dialog, opened for the limits of these torrents.
    pub fn ask_limits(&mut self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.ask_edit(Some(hashes), cx);
        self.edit_limits = true;
    }

    /// «Other…» of a menu with speeds: one for everything, or for these torrents.
    pub fn ask_speed(&mut self, up: bool, torrents: Vec<String>, cx: &mut Context<Self>) {
        self.speeds = Some(SpeedAsk::Once { up, torrents });
        cx.notify();
    }

    /// «Edit speeds…», the caret in `list`.
    pub fn edit_speeds(&mut self, list: SpeedList, cx: &mut Context<Self>) {
        self.speeds = Some(SpeedAsk::Lists(list));
        cx.notify();
    }

    pub fn close_speeds(&mut self, cx: &mut Context<Self>) {
        if self.speeds.take().is_some() {
            cx.notify();
        }
    }

    /// Opens «Заменить адрес трекера» for these torrents, or closes it with `None`.
    pub fn ask_replace_trackers(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.replacing_trackers = hashes.filter(|h| !h.is_empty());
        cx.notify();
    }

    /// Opens "Export settings" or the import of a file over what is open, or closes it (None).
    pub fn open_settings_file(&mut self, what: Option<SettingsFile>, cx: &mut Context<Self>) {
        self.settings_file_turn += u64::from(what.is_some());
        self.settings_file = what;
        cx.notify();
    }

    /// The log window on its Events page.
    pub fn open_events(&mut self, cx: &mut Context<Self>) {
        self.logs_events = true;
        self.logs_open = true;
        cx.notify();
    }

    pub fn open_palette(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.palette_open != open {
            self.palette_open = open;
            cx.notify();
        }
    }

    /// A command was run from the palette: it is the first of the last ones, `keep` of them, there
    /// and in window.json. A failure to write is of no importance.
    pub fn palette_ran(&mut self, key: String, keep: usize, cx: &mut Context<Self>) {
        let recent = &mut self.prefs.palette_recent;
        if recent.first() == Some(&key) {
            return;
        }
        recent.retain(|k| *k != key);
        recent.insert(0, key);
        recent.truncate(keep);
        if !self.is_demo()
            && let Some(path) = self.prefs_path.clone()
        {
            let keys = self.prefs.palette_recent.clone();
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = crate::prefs::save_palette_recent(&path, &keys) {
                        tracing::warn!("The palette's last commands were not saved: {e:#}");
                    }
                })
                .detach();
        }
    }

    /// F1, «?»: the shortcuts that work now. Not over the lock or the first choice of the look.
    pub fn open_keys(&mut self, open: bool, cx: &mut Context<Self>) {
        let open = open && !self.win.locked && !self.picking_look;
        if self.keys_open != open {
            self.keys_open = open;
            cx.notify();
        }
    }

    pub fn toggle_palette(&mut self, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        cx.notify();
    }

    /// Whether a dialog is open: the global shortcuts wait while one is.
    pub fn modal_open(&self) -> bool {
        self.remote_open || self.dialog_open()
    }

    /// The page of a remote server has the window, with no dialog over it.
    pub fn remote_on_top(&self) -> bool {
        self.remote_open && !self.dialog_open()
    }

    fn dialog_open(&self) -> bool {
        self.keys_open || self.dialog_under_keys()
    }

    /// A dialog, or the page of a remote server, has the keys under the card that tells of them.
    pub fn modal_open_under_keys(&self) -> bool {
        self.remote_open || self.dialog_under_keys()
    }

    fn dialog_under_keys(&self) -> bool {
        self.palette_open
            || self.picking_look
            || self.gate_here()
            || self.settings_open
            || self.removing.is_some()
            || self.logs_open
            || self.rss_open
            || self.search_open
            || self.create_open
            || self.add_peers_for.is_some()
            || self.replacing_trackers.is_some()
            || self.settings_file.is_some()
            || self.session_stats_open
            || self.space_open
            || self.month_picture.is_some()
            || self.news.is_some()
            || self.health_open
            || self.editing.is_some()
            || self.speeds.is_some()
            || self.achievements_open
            || self.plugins_open
            || self.win.confirm.is_some()
            || self.win.locked
    }

    /// Every dialog closes at once (the lock comes over the window).
    pub fn close_all_dialogs(&mut self, cx: &mut Context<Self>) {
        self.fixes_open = false;
        self.palette_open = false;
        self.keys_open = false;
        self.gate = None;
        self.settings_open = false;
        self.removing = None;
        self.logs_open = false;
        self.rss_open = false;
        self.search_open = false;
        self.remote_open = false;
        self.create_open = false;
        self.add_peers_for = None;
        self.replacing_trackers = None;
        self.settings_file = None;
        self.session_stats_open = false;
        self.space_open = false;
        self.month_picture = None;
        self.news = None;
        self.health_open = false;
        self.editing = None;
        self.speeds = None;
        self.achievements_open = false;
        self.plugins_open = false;
        self.win.confirm = None;
        cx.notify();
    }

    /// Closes the dialog on top, if one is open (in the order they are drawn, top first).
    /// Ported dialogs that handle Esc themselves never get here.
    pub fn close_top_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        // A question lies over every dialog: it goes first, unanswered. The add dialog lies over
        // the ones it can open from, and «Освободить место» over it.
        if self.gate_here() && !self.gate_covered() {
            self.open_gate(None, cx);
            return true;
        }
        if self.win.confirm.take().is_some()
            || std::mem::take(&mut self.palette_open)
            || std::mem::take(&mut self.space_open)
            || self.month_picture.take().is_some()
            || self.news.take().is_some()
            || self.removing.take().is_some()
            || self.add_peers_for.take().is_some()
            || self.replacing_trackers.take().is_some()
            || std::mem::take(&mut self.session_stats_open)
            || self.speeds.take().is_some()
            || self.editing.take().is_some()
            || std::mem::take(&mut self.plugins_open)
            || std::mem::take(&mut self.search_open)
            || std::mem::take(&mut self.remote_open)
            || std::mem::take(&mut self.rss_open)
            || std::mem::take(&mut self.logs_open)
            || std::mem::take(&mut self.create_open)
            || self.settings_file.take().is_some()
            || std::mem::take(&mut self.settings_open)
            || std::mem::take(&mut self.achievements_open)
            || std::mem::take(&mut self.health_open)
        {
            cx.notify();
            return true;
        }
        if self.gate_here() {
            self.open_gate(None, cx);
            return true;
        }
        false
    }

    /// Esc: closes the dialog on top; outside dialogs the list «Что починить», the drawer, else
    /// the brush, else the newest toast.
    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if self.close_top_dialog(cx) {
            return;
        }
        if self.fixes_open {
            self.open_fixes(false, cx);
            return;
        }
        if self.details.is_some() {
            self.open_details(None, None, cx);
        } else if self.tablo_panel() && self.selected.get(self.mode).is_some() {
            // The details panel stands for the selection: Esc lets the column show the tab.
            self.select(None, cx);
        } else if self.brush.is_some() {
            self.set_brush(None, cx);
        } else {
            self.dismiss_newest(cx);
        }
    }

    /// Ctrl+F: asks the list to focus its search box.
    pub fn focus_search(&mut self, cx: &mut Context<Self>) {
        self.close_stats(cx);
        cx.emit(UiEvent::FocusSearch);
    }

    /// Settings at `section`, brought to its row `row` (an id), which lights up for a moment.
    pub fn open_settings_at(
        &mut self,
        section: SettingsSection,
        row: &str,
        cx: &mut Context<Self>,
    ) {
        self.settings_start = Some(format!("jump:{row}"));
        self.open_settings(true, Some(section), cx);
    }

    /// Settings → Network, from the connection in the title and the status bar; Air without its
    /// adapter goes straight to the adapter's row.
    pub fn open_connection(&mut self, cx: &mut Context<Self>) {
        let waiting = self.mode == Kind::Air
            && self
                .snap
                .as_deref()
                .is_some_and(|s| matches!(s.link, Link::Waiting { .. }));
        if waiting {
            self.pick_adapter(cx);
        } else {
            self.open_settings(true, Some(SettingsSection::Network), cx);
        }
    }
}
