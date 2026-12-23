//! The menus of the window. Nothing lists them: whatever may open one is pressed, a text with the
//! right button, an arrow or three dots and the words of the bars with the left one, and what
//! comes up is looked at with the same rules.

use super::*;

/// The marks on a button that opens a list.
const OPENS_A_LIST: [&str; 4] = ["chevron-down", "chevrons-up-down", "ellipsis", "filter"];

/// Something to press, and what the failure calls it.
#[derive(Clone)]
struct Spot {
    name: String,
    at: Rect,
    button: MouseButton,
    /// The same press in another scene, and one like it: with how many of those are enough.
    same: String,
    like: (String, usize),
}

/// The scenes of a window, by their numbers, and what to press in each.
type Presses = Vec<(usize, Vec<Spot>)>;

fn spots(f: &Frame, words: &Words, scene: &Scene) -> Vec<Spot> {
    let mut out = Vec::new();
    let mut spot = |name: String, at: Rect, button| {
        let (like, enough) = alike(f, words, &name, &at);
        out.push(Spot {
            same: format!("{name} {at:?} {button:?}"),
            like: (format!("{} {like} {button:?}", scene.shape()), enough),
            name,
            at,
            button,
        });
    };
    // The lines of a menu that the scene opened are not picked, neither for themselves nor for what
    // lies under them: one of them may start something that never ends here.
    let menus: Vec<&scene::Panel> = match scene.presses().next() {
        Some(_) => f.panels.iter().filter(|p| p.fill > 0.9 && p.seen.h() > 60. && p.seen.w() < f.size.0 * 0.7).collect(),
        None => Vec::new(),
    };
    let covered = |at: &Rect| menus.iter().any(|p| p.seen.holds(at));
    for t in f.texts.iter().filter(|t| t.alpha > 0.05) {
        let (name, at) = (format!("«{}»", t.text), t.rows[0].at);
        spot(name.clone(), at, MouseButton::Right);
        // The title bar with its menus and chips, the status bar with its limits.
        if (at.b < 48. || at.t > f.size.1 - 40.) && !covered(&at) {
            spot(name, at, MouseButton::Left);
        }
    }
    for i in f.icons.iter().filter(|i| !menus.iter().any(|p| p.order > i.order && p.seen.holds(&i.at))) {
        let name = i.name.rsplit('/').next().unwrap_or_default().trim_end_matches(".svg");
        if OPENS_A_LIST.contains(&name) {
            spot(format!("the icon {name}"), i.at, MouseButton::Left);
        }
    }
    out
}

/// The box of the menu that `f` has and `before` had not.
fn came(before: &Frame, f: &Frame) -> Option<scene::Panel> {
    let menu = |p: &&scene::Panel| p.fill > 0.9 && p.seen.w() > 100. && p.seen.h() > 30.;
    let new = |p: &&scene::Panel| !before.panels.iter().any(|b| b.at == p.at);
    f.panels.iter().filter(menu).filter(new).max_by_key(|p| p.order).cloned()
}

/// Which presses are one: a list has one menu for all of its rows, so of the names and the numbers
/// that stand under each other two are pressed. A word of the window's own is a button or a group
/// of its own, wherever its row is.
fn alike(f: &Frame, words: &Words, name: &str, at: &Rect) -> (String, usize) {
    let left = at.l as i32;
    let Some(text) = f.texts.iter().find(|t| t.rows[0].at == *at) else {
        return (format!("{name} {at:?}"), 1);
    };
    let said = |t: &scene::Shown| words.own(&t.text) && t.text.chars().any(char::is_alphabetic);
    if said(text) {
        return (format!("{name} {left}"), 1);
    }
    let above = f.texts.iter().filter(|t| said(t) && t.rows[0].at.l as i32 == left && t.rows[0].at.t < at.t);
    let head = above.max_by_key(|t| t.rows[0].at.t as i32).map(|t| t.text.to_string());
    (format!("{left} {} {head:?}", text.size), 2)
}

impl Glass {
    /// The frame there is, without asking for a new one: a press that nothing answers draws none.
    /// None: it did nothing.
    fn press(&mut self, s: &Spot, base: &Frame) -> Option<Frame> {
        let at = s.at.middle();
        self.cx().simulate_mouse_down(at, s.button, Modifiers::none());
        self.cx().simulate_mouse_up(at, s.button, Modifiers::none());
        if self.frame().print() == base.print() {
            return None;
        }
        // A row under the pointer shows its buttons over its name. And what measures its room is
        // laid out anew in the frame after.
        self.cx().simulate_mouse_move(gpui_kit::point(px(1.), px(1.)), None, Modifiers::none());
        self.frames(1);
        Some(self.frame())
    }

    /// All that may open a menu in this scene.
    fn spots(&mut self, scene: &Scene) -> Vec<Spot> {
        self.show(scene);
        self.resize(Pane::of(scene).sizes()[1]);
        let words = self.words();
        let mut all = spots(&self.frame(), &words, scene);
        if self.own.is_some() {
            // The words in the title bar of a panel's window are a button that closes it.
            all.retain(|s| s.button == MouseButton::Right || s.name.starts_with("the icon"));
        }
        all
    }

    /// What is wrong with the menus that `all` of this scene open, and the names of their first
    /// lines.
    fn menus(&mut self, scene: &Scene, mut all: Vec<Spot>) -> (Vec<String>, Vec<String>) {
        let size = Pane::of(scene).sizes()[1];
        let (mut out, mut names) = (Vec::new(), Vec::new());
        self.show(scene);
        self.resize(size);
        let mut base = self.frame();
        // A press may choose another row or tab: what is not there any more waits for a new start.
        for _ in 0..3 {
            let mut later = Vec::new();
            for s in all {
                let there = base.texts.iter().any(|t| t.rows[0].at == s.at && s.name.contains(t.text.as_ref()))
                    || base.icons.iter().any(|i| i.at == s.at);
                if !there {
                    later.push(s);
                    continue;
                }
                let Some(f) = self.press(&s, &base) else { continue };
                self.menu(&s, &base, f, size, &mut out, &mut names);
                self.cx().simulate_keystrokes("escape");
                self.frames(1);
                base = self.frame();
            }
            all = later;
            if all.is_empty() {
                break;
            }
            self.show(scene);
            self.resize(size);
            base = self.frame();
        }
        (out, names)
    }

    /// Looks at the menu a press on `s` brought, if it is one, then at the ones its lines open.
    fn menu(&mut self, s: &Spot, base: &Frame, f: Frame, size: Size, out: &mut Vec<String>, names: &mut Vec<String>) {
        let lang = crate::i18n::lang().as_str();
        let (mut before, mut f, mut pressed) = (base.clone(), f, s.name.clone());
        let mut next: Vec<(String, Rect)> = Vec::new();
        while let Some(scene::Panel { seen: menu, order, .. }) = came(&before, &f) {
            let words = self.words();
            let mut faults = rules::faults(&f, &words, &self.letters);
            faults.retain(|x| !before.texts.iter().any(|t| t.text.as_ref() == x.text));
            // A press may bring another row's details too: they do not scroll under an open menu.
            faults.retain(|x| x.order >= order || x.cut != Some(Cut::Height));
            // A list that scrolls ends where it ends: a hair of the next line is no text cut off.
            faults.retain(|x| x.at.h() > 2. || x.cut != Some(Cut::Height));
            let (cut, mut faults): (Vec<_>, Vec<_>) = faults.into_iter().partition(|x| x.cut.is_some());
            faults.extend(self.not_scrolled_away(&f, cut));
            if scenes::ask().is_some() && !faults.is_empty() {
                println!("a press on {pressed}, {size}");
                f.tell();
            }
            out.extend(faults.iter().map(|x| format!("{lang}, {size}: a press on {pressed}: {x}")));
            let first = f.texts.iter().find(|t| menu.holds(&t.rows[0].at));
            names.extend(first.map(|t| t.text.to_string()));
            for i in f.icons.iter().filter(|i| i.name.contains("chevron-right") && menu.holds(&i.at)) {
                let beside = |t: &&scene::Shown| {
                    let at = &t.rows[0].at;
                    menu.holds(at) && at.t < i.at.b && at.b > i.at.t
                };
                let line = f.texts.iter().find(beside);
                next.extend(line.map(|t| (format!("{pressed}, «{}»", t.text), i.at)));
            }
            let Some((name, at)) = next.pop() else { return };
            (pressed, before) = (name, f);
            self.cx().simulate_mouse_move(at.middle(), None, Modifiers::none());
            f = self.frame();
        }
    }
}

/// The menus of every scene, at the smallest size with the biggest text.
#[test]
fn the_menus_fit() {
    let mut scenes = scenes::asked();
    // A toast lies over whatever is opened under it, and goes by itself. The details of each
    // torrent in each state have the menus of any other.
    let each = |s: &Scene| s.0.contains("scenario=") && s.0.contains("pick=");
    scenes.retain(|s| Pane::of(s) != Pane::Mini && !s.0.contains("toast=") && (scenes::ask().is_some() || !each(s)));
    let all = Mutex::new(BTreeMap::new());
    on_all_cores(&shared(&scenes, 12, &crate::i18n::checked()), |(lang, some), letters| {
        let mut g = Glass::new(&scenes[some[0]], *lang, letters.clone());
        for &n in some {
            let spots = g.spots(&scenes[n]);
            all.lock().unwrap().insert((lang.as_str(), n), spots);
        }
    });
    // The list behind forty dialogs is one list: the first scene presses it. Here, one scene after
    // another, so that every run of the test presses the same.
    let mut all = all.into_inner().unwrap();
    let mut tried = HashMap::new();
    let mut again = |key: String, enough: usize| {
        let n = tried.entry(key).or_insert(0);
        *n += 1;
        *n > enough
    };
    for ((lang, _), spots) in &mut all {
        spots.retain(|s| {
            !again(format!("{lang} {}", s.same), 1) && !again(format!("{lang} {}", s.like.0), s.like.1)
        });
    }
    let (found, menus) = (Mutex::new(BTreeMap::new()), Mutex::new(BTreeSet::new()));
    // Some forty presses for a window: one scene may have three hundred.
    let mut jobs: Vec<(Lang, Presses)> = Vec::new();
    for (lang, some) in shared(&scenes, usize::MAX, &crate::i18n::checked()) {
        let mut left = 0;
        for n in some {
            for spots in all[&(lang.as_str(), n)].chunks(40) {
                if left < spots.len() {
                    jobs.push((lang, Vec::new()));
                    left = 40;
                }
                left -= spots.len();
                jobs.last_mut().unwrap().1.push((n, spots.to_vec()));
            }
        }
    }
    on_all_cores(&jobs, |(lang, some), letters| {
        let mut g = Glass::new(&scenes[some[0].0], *lang, letters.clone());
        for (n, spots) in some {
            let (out, names) = g.menus(&scenes[*n], spots.clone());
            menus.lock().unwrap().extend(names.into_iter().map(|n| (lang.as_str(), n)));
            for x in out {
                let mut found = found.lock().unwrap();
                let first = found.entry(x).or_insert(*n);
                *first = (*first).min(*n);
            }
        }
    });
    let menus = menus.into_inner().unwrap();
    if scenes::ask().is_some() {
        println!("{} menus: {menus:?}", menus.len());
    } else {
        // Fewer would mean that the presses do not open them any more.
        assert!(menus.len() > 60, "only {} menus: {menus:?}", menus.len());
    }
    let found = found.into_inner().unwrap();
    fail(found.into_iter().map(|(x, n)| format!("{} | {x}", scenes[n].0)).collect());
}
