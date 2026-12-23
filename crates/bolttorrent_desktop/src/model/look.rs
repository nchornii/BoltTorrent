//! Language, theme, look and layout: what is changed here is drawn at once and saved in window.json.

use super::*;
use crate::views::after::After as _;

impl AppModel {
    /// Tablo's tiles are folded to one line: by hand (Ctrl+H), or because the window is low and
    /// nobody unfolded them there.
    pub fn hero_compact(&self) -> bool {
        let l = &self.prefs.layout.tablo;
        l.compact || (self.low && !l.unfolded_when_low)
    }

    /// Ctrl+H: what is asked for by hand holds, in a low window too; one that folded by itself
    /// unfolds again when the window gets higher. Classic has no tiles: there it does nothing.
    pub fn toggle_hero_compact(&mut self, cx: &mut Context<Self>) {
        if self.look() != Look::Tablo {
            return;
        }
        let (folded, low) = (self.hero_compact(), self.low);
        self.edit_layout(
            |l| {
                l.tablo.compact = !folded && !low;
                if low {
                    l.tablo.unfolded_when_low = folded;
                }
            },
            cx,
        );
    }

    /// The language changes for every text; saved unless this is the demo.
    pub fn set_lang(&mut self, l: Lang, cx: &mut Context<Self>) {
        crate::i18n::set_lang(l);
        if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
            tray.sync_language();
        }
        crate::shell::sync_language(cx);
        #[cfg(all(target_os = "macos", not(test)))]
        if !self.is_demo() {
            crate::sys::speak(l);
        }
        self.prefs.lang = l;
        self.save_prefs(cx);
        cx.refresh_windows();
        cx.notify();
    }

    /// The window came to the front: a translation of the user's own that was saved meanwhile is read
    /// again, so the translator sees the new words by going back from the editor. A file with a
    /// mistake in it is told once, with its line; the words from before stay.
    pub fn look_at_own_languages(&mut self, cx: &mut Context<Self>) {
        let (changed, wrong) = crate::i18n::read_own_again();
        if changed {
            self.set_lang(lang(), cx);
        }
        for (path, why) in wrong {
            let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let text = Lf!("The translation {file} can't be read: {why}", "Перевод {file} не читается: {why}");
            self.say(text, ToastTone::Error, cx);
        }
    }

    /// The theme choice; the root view applies it. Saved unless this is the demo.
    pub fn set_theme(&mut self, t: ThemePref, cx: &mut Context<Self>) {
        self.prefs.theme = t;
        self.save_prefs(cx);
        cx.notify();
    }

    /// The window's look; Tablo until one is picked.
    pub fn look(&self) -> Look {
        self.prefs.look.unwrap_or_default()
    }

    /// The look picked on the first start or in Settings; the root view applies it. Saved
    /// unless this is the demo.
    pub fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.prefs.look = Some(look);
        self.save_prefs(cx);
        // An open drawer becomes the pane's torrent.
        if look == Look::Classic
            && let Some(h) = self.details.take()
        {
            let tab = self.details_tab.take();
            self.open_details(Some(h), tab, cx);
        }
        cx.notify();
    }

    /// Theme preset, accent, fonts and sizes; the root view applies them. Saved unless this is
    /// the demo.
    pub fn set_appearance(&mut self, a: Appearance, cx: &mut Context<Self>) {
        if self.prefs.appearance != a {
            self.prefs.appearance = a;
            self.save_prefs(cx);
            cx.notify();
        }
    }

    /// The arrangement of panels, columns and tiles. Saved unless this is the demo, once the
    /// changes rest for a moment: a drag sends one every frame.
    pub fn set_layout(&mut self, l: Layout, cx: &mut Context<Self>) {
        if self.prefs.layout == l {
            return;
        }
        // «Сбросить раскладку» brings the rows back too.
        if self.prefs.layout.tablo.view != l.tablo.view {
            self.view = l.tablo.view;
        }
        self.prefs.layout = l;
        if !self.is_demo() {
            self.layout_save = Some(cx.after_time(Duration::from_millis(400), move |m, cx| {
                m.layout_save = None;
                m.save_prefs(cx);
            }));
        }
        cx.notify();
    }

    /// A change of the layout still waiting for its save is saved now: window.json is about to be
    /// copied.
    pub fn save_layout_now(&mut self, cx: &mut Context<Self>) {
        if self.layout_save.take().is_some() {
            self.save_prefs(cx);
        }
    }

    /// `set_layout` with a change made to a copy of the current one.
    pub fn edit_layout(&mut self, edit: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let mut l = self.prefs.layout.clone();
        edit(&mut l);
        self.set_layout(l, cx);
    }

    /// Cycles `Dark -> Light -> System` theme and saves it in `window.json` + app settings.
    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match self.prefs.theme {
            ThemePref::Dark => ThemePref::Light,
            ThemePref::Light => ThemePref::System,
            ThemePref::System => ThemePref::Dark,
        };
        self.set_theme(next, cx);
        self.save_app_settings(
            L("Couldn't save the theme", "Не удалось сохранить тему"),
            move |a| a.theme = next,
            cx,
        );
        // Dark and light are seen; that the theme follows Windows is not.
        if next == ThemePref::System {
            let text = L("Theme: Match Windows", "Тема: как в Windows");
            self.toast_instead("theme", text, ToastTone::Info, None, None, cx);
        } else {
            self.dismiss_topic("theme", cx);
        }
    }
}
