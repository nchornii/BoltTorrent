//! What the palette shows for what is typed: commands, torrents, settings, links, in what order.

use super::*;

#[cfg(test)]
pub(super) fn said(items: Vec<PaletteItem>) -> Vec<String> {
    let of = |i: PaletteItem| format!("{} · {}", i.title, i.subtitle.unwrap_or_default());
    items.into_iter().map(of).collect()
}

/// «5 раздач».
pub(super) fn torrents(n: usize) -> String {
    count(n as u64, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"])
}

/// A torrent among the answers.
fn torrent_line(t: &Torrent, p: &Palette) -> PaletteItem {
    let (k_color, _) = p.accent(t.kind);
    let through = match t.kind {
        Kind::Air => format!("{} · ", L("VPN seeding", "раздача через VPN")),
        Kind::Intake => String::new(),
    };
    let sp = if t.down_bps > 0 {
        format!("↓ {}", speed(t.down_bps))
    } else if t.up_bps > 0 {
        format!("↑ {}", speed(t.up_bps))
    } else {
        state_word(t).to_owned()
    };
    PaletteItem {
        group: Group::Torrents,
        svg: None,
        glyph: Some(content_glyph(t.content)),
        accent: Some(k_color),
        title: t.name.clone(),
        subtitle: Some(format!("{through}{} · {sp}", bytes(t.total_bytes))),
        shortcut: None,
        action: PaletteAction::OpenTorrent(t.kind, t.info_hash.clone()),
        keywords: String::new(),
    }
}

impl PaletteView {
    /// Looks for the rows of Settings that answer the query, while a frame is drawn.
    pub(super) fn find_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.query.trim().to_lowercase();
        let key = Some((q.clone(), lang()));
        if self.found_for == key {
            return;
        }
        self.found_for = key;
        self.found = match &self.settings {
            Some(s) if !q.is_empty() => s.update(cx, |s, cx| s.find_rows(&q, window, cx)),
            _ => Vec::new(),
        };
    }

    #[cfg(test)]
    pub fn look_for(&mut self, q: &str) {
        self.query = q.to_owned();
    }

    /// Every line as it reads for what was typed (or was not), for the tests of what the window
    /// says.
    #[cfg(test)]
    pub fn words(&self, cx: &App) -> Vec<String> {
        said(self.build_items(&self.commands(cx), &crate::theme::colors(cx), cx).0)
    }

    /// The commands with what they are known by, for the tests.
    #[cfg(test)]
    pub fn known(&self, cx: &App) -> Vec<(String, String, String)> {
        let of = |i: PaletteItem| Some((i.action.key()?, i.title, i.keywords));
        self.commands(cx).into_iter().filter_map(of).collect()
    }

    /// The lines for what is typed among `all` commands and the rest, and what is selected.
    pub(super) fn build_items(&self, all: &[PaletteItem], p: &Palette, cx: &App) -> (Vec<PaletteItem>, String) {
        let here = {
            let of = row_actions::targets(self.model.read(cx), None);
            match of.as_slice() {
                [] => String::new(),
                [one] => one.name.clone(),
                many => torrents(many.len()),
            }
        };
        let items = if self.query.trim().is_empty() {
            self.likely(all.to_vec(), cx)
        } else {
            self.answers(all, p, cx)
        };
        (items, here)
    }

    /// What it opens with: the last commands run, those that fit the selected torrent as it is
    /// now, the common ones. None is there twice.
    fn likely(&self, mut all: Vec<PaletteItem>, cx: &App) -> Vec<PaletteItem> {
        let m = self.model.read(cx);
        let mut take = |group: Group, of: &dyn Fn(&PaletteAction) -> bool| {
            let i = all.iter().position(|i| of(&i.action))?;
            let mut item = all.remove(i);
            item.group = group;
            if group == Group::Here {
                // The heading says whose it is.
                item.subtitle = None;
            }
            Some(item)
        };
        let targets = row_actions::targets(m, None);
        let mut here = Vec::new();
        if let Some(first) = targets.first() {
            let start = targets.iter().all(starts);
            let wanted = [
                Some(if start { RowAct::Resume } else { RowAct::Pause }),
                (targets.len() == 1 && playable(first)).then_some(RowAct::Play),
                Some(RowAct::OpenFolder),
                (targets.len() > 1).then_some(RowAct::Edit),
                (first.state == StateName::Error).then_some(RowAct::Check),
                Some(RowAct::Remove),
            ];
            for act in wanted.into_iter().flatten().take(HERE_MAX) {
                here.extend(take(Group::Here, &|a| matches!(a, PaletteAction::Row(r) if *r == act)));
            }
        }
        // Whether anything runs says which of the two «all» commands is of use.
        let runs = m.snap.as_deref().is_some_and(|s| {
            s.torrents.iter().any(|t| m.scope().is_none_or(|k| t.kind == k) && pauses(t))
        });
        let common: [&dyn Fn(&PaletteAction) -> bool; 7] = [
            &|a| matches!(a, PaletteAction::BringBack),
            &|a| matches!(a, PaletteAction::Fixes),
            &|a| matches!(a, PaletteAction::AddTorrent),
            &|a| matches!(a, PaletteAction::OpenSearch),
            &|a| match a {
                PaletteAction::PauseAll(_) => runs,
                PaletteAction::ResumeAll(_) => !runs,
                _ => false,
            },
            &|a| matches!(a, PaletteAction::ToggleQuiet),
            &|a| matches!(a, PaletteAction::OpenSettings(None)),
        ];
        let main: Vec<PaletteItem> = common.iter().filter_map(|of| take(Group::Main, of)).collect();
        // The recent ones come from what is left: those below are in sight anyway.
        let recent: Vec<PaletteItem> = (m.prefs.palette_recent.iter())
            .filter_map(|key| take(Group::Recent, &|a| a.key().as_ref() == Some(key)))
            .take(RECENT_MAX)
            .collect();
        recent.into_iter().chain(here).chain(main).collect()
    }

    /// What answers the words typed, the best group first.
    fn answers(&self, all: &[PaletteItem], p: &Palette, cx: &App) -> Vec<PaletteItem> {
        let m = self.model.read(cx);
        let recent = |a: &PaletteAction| {
            let key = a.key();
            let at = m.prefs.palette_recent.iter().position(|k| Some(k) == key.as_ref());
            at.unwrap_or(usize::MAX)
        };
        let all_torrents = m.snap.as_deref().map_or(&[][..], |s| &s.torrents);
        let mut commands: Vec<(u32, PaletteItem)> = Vec::new();
        let mut names: Vec<(u32, &Torrent)> = Vec::new();
        // The words as something answered them: «gjhn» is looked for on the web as «порт».
        let mut read_as = rank::readings(self.query.trim())
            .into_iter()
            .find(|t| self.found.iter().any(|f| t.score(&f.title, "").is_some()))
            .map(|t| t.text());
        let settings_say_it = self.found.iter().any(|f| !f.partly);
        for typed in rank::readings(self.query.trim()) {
            // A letter is forgiven only when nothing at all is called as typed.
            if typed.forgives() && settings_say_it {
                break;
            }
            commands = all
                .iter()
                .filter_map(|i| Some((typed.command(&i.title, &i.keywords)?, i.clone())))
                .collect();
            names = all_torrents
                .iter()
                .filter_map(|t| {
                    let of = typed.score(&t.name, "");
                    let by_tag = || t.tags.iter().filter_map(|tag| typed.score("", tag)).max();
                    Some((of.or_else(by_tag)?, t))
                })
                .collect();
            if names.is_empty() && !typed.forgives() {
                names = all_torrents.iter().filter(|t| typed.inside(&t.name)).map(|t| (30, t)).collect();
            }
            if !commands.is_empty() || !names.is_empty() {
                read_as = Some(typed.text());
                break;
            }
        }
        // Nothing holds every word: what holds the most of them, a command or a name.
        let whole = !commands.is_empty() || !names.is_empty();
        if !whole && !settings_say_it {
            for typed in rank::readings(self.query.trim()) {
                let some_c: Vec<_> =
                    all.iter().filter_map(|i| Some((typed.part(&i.title, &i.keywords)?, i))).collect();
                let some_n: Vec<_> =
                    all_torrents.iter().filter_map(|t| Some((typed.part(&t.name, "")?, t))).collect();
                let counts = some_c.iter().map(|(n, _)| n.0).chain(some_n.iter().map(|(n, _)| n.0));
                let Some(most) = counts.max() else { continue };
                commands = some_c
                    .into_iter()
                    .filter(|(n, _)| n.0 == most)
                    .map(|((_, score), i)| (score, i.clone()))
                    .collect();
                names = some_n.into_iter().filter(|(n, _)| n.0 == most).map(|((_, s), t)| (s, t)).collect();
                break;
            }
        }
        commands.sort_by_key(|(score, i)| (std::cmp::Reverse(*score), recent(&i.action)));
        commands.truncate(COMMANDS_MAX);
        let by = |(score, t): &(u32, &Torrent)| {
            let active = (t.up_bps + t.down_bps) > 0 || t.state == StateName::Downloading;
            (std::cmp::Reverse(*score), !active, t.kind != m.mode)
        };
        // Of thousands only the first few are put in their order.
        if names.len() > TORRENTS_MAX {
            names.select_nth_unstable_by_key(TORRENTS_MAX - 1, by);
            names.truncate(TORRENTS_MAX);
        }
        names.sort_by(|a, b| by(a).cmp(&by(b)).then_with(|| a.1.name.cmp(&b.1.name)));

        // Settings: its own search has put them in order; how well the best one answers says
        // where the group stands. A command called the same comes first: it does the thing.
        let place = |s: SettingsSection| Lf!("Settings → {page}", "Настройки → {page}", page = s.label());
        let score = |title: &str| {
            let best = rank::readings(self.query.trim()).iter().find_map(|t| t.score(title, ""));
            best.map_or(50, |s| s.min(100)).saturating_sub(12)
        };
        let mut settings: Vec<(u32, PaletteItem)> = Vec::new();
        // Rows that hold only a part of it give way to what holds all, and are few beside a
        // command or a name that holds as little.
        let rows = match (settings_say_it, commands.is_empty() && names.is_empty()) {
            (true, _) | (_, true) => ROWS_MAX,
            _ if whole => 0,
            _ => 2,
        };
        for f in self.found.iter().take(rows) {
            settings.push((
                score(&f.title),
                PaletteItem {
                    group: Group::Settings,
                    svg: Some(settings::section_svg(f.section)),
                    glyph: None,
                    accent: None,
                    title: f.title.to_string(),
                    subtitle: Some(place(f.section)),
                    shortcut: None,
                    action: PaletteAction::OpenSetting(f.section, f.id.clone()),
                    keywords: String::new(),
                },
            ));
        }
        for s in settings::find_pages(self.query.trim()) {
            // A page whose rows are listed is reached through them.
            let named = score(s.label()) > 60;
            if named || !self.found.iter().any(|f| f.section == s) {
                let item = PaletteItem {
                    group: Group::Settings,
                    svg: Some(settings::section_svg(s)),
                    glyph: None,
                    accent: None,
                    title: place(s),
                    subtitle: None,
                    shortcut: None,
                    action: PaletteAction::OpenSettings(Some(s)),
                    keywords: String::new(),
                };
                let at = if named { 0 } else { settings.len() };
                settings.insert(at, (score(s.label()), item));
            }
        }
        settings.truncate(ROWS_MAX + 2);

        let best = |scores: &mut dyn Iterator<Item = u32>| scores.max().unwrap_or(0);
        let mut groups: Vec<(u32, Vec<PaletteItem>)> = vec![
            (
                best(&mut commands.iter().map(|c| c.0)),
                commands.into_iter().map(|(_, i)| i).collect(),
            ),
            (
                best(&mut names.iter().map(|n| n.0)),
                names.into_iter().map(|(_, t)| torrent_line(t, p)).collect(),
            ),
            (
                best(&mut settings.iter().map(|s| s.0)),
                settings.into_iter().map(|(_, i)| i).collect(),
            ),
        ];
        groups.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let mut items: Vec<PaletteItem> = groups.into_iter().flat_map(|(_, i)| i).collect();
        let words = read_as.unwrap_or_else(|| self.query.trim().to_owned());
        if words.chars().count() > 1 {
            items.push(PaletteItem {
                group: Group::Web,
                svg: Some("telescope"),
                glyph: None,
                accent: None,
                title: Lf!("Look for “{words}” on the web", "Искать «{words}» в интернете"),
                subtitle: None,
                shortcut: None,
                action: PaletteAction::SearchFor(words),
                keywords: String::new(),
            });
        }
        items
    }
}
