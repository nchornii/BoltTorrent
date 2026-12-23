use super::*;
use super::presets::{CLASSIC_DARK, CLASSIC_LIGHT, LIGHT};
use super::palette::{contrast, hsla, luminance, rgb_hsla};
use super::fonts::{find_font, intern};
use super::sizes::{rounded, scaled};

#[test]
fn a_mac_has_apples_sizes_and_windows_keeps_the_design() {
    assert_eq!(fit() == Fit::MAC, cfg!(target_os = "macos"));
    let m = Fit::MAC;
    // Table rows 24, sidebar rows 28, one bar of 52 on top, no title bar of Classic's own.
    assert_eq!(
        (m.row, m.head, m.side_pitch, m.tool, m.classic_title),
        (24., 24., 28., 52., 0.)
    );
    // The design's 12.5 px body is 13 pt, Apple's body size.
    assert_eq!((12.5 * m.text * 2.).round() / 2., 13.);
    // Windows: the sizes before round 24.
    let d = Fit::DESIGN;
    assert_eq!(
        (d.title, d.hero, d.row, d.tool, d.classic_title),
        (44., 158., 34., 48., 40.)
    );
    assert_eq!((d.control, d.space, d.text, d.leading), (1., 1., 1., None));
}

#[test]
fn the_system_font_is_shown_by_its_name() {
    assert_eq!(font_name(SYSTEM), "SF Pro");
    assert_eq!(font_name(INTER), INTER);
}

#[test]
fn the_tab_colour_follows_the_tab() {
    let air = Palette::new(true, Kind::Air, false, Look::Tablo);
    let intake = Palette::new(true, Kind::Intake, false, Look::Tablo);
    assert_eq!(air.k, air.green);
    assert_eq!(intake.k, air.k, "Tablo: one lime for both tabs");
    assert_eq!(air.accent(Kind::Intake), (intake.green, intake.green_ink));
    let light = Palette::new(false, Kind::Air, false, Look::Tablo);
    assert_ne!(light.bg, air.bg);
    assert_eq!(air.window_bg(), air.bg);
    assert!(
        Palette::new(true, Kind::Air, true, Look::Tablo)
            .window_bg()
            .a
            < 1.0
    );
}

#[test]
fn classic_paints_each_tab_like_its_torrents() {
    let air = Palette::new(true, Kind::Air, false, Look::Classic);
    let intake = Palette::new(true, Kind::Intake, false, Look::Classic);
    assert_eq!(air.k, air.green);
    assert_eq!(intake.k, intake.blue);
    assert_ne!(air.bg, Palette::new(true, Kind::Air, false, Look::Tablo).bg);
}

#[test]
fn the_default_appearance_is_the_old_look() {
    let a = Appearance::default();
    for (look, dark, t) in [
        (Look::Tablo, true, DARK),
        (Look::Tablo, false, LIGHT),
        (Look::Classic, true, CLASSIC_DARK),
        (Look::Classic, false, CLASSIC_LIGHT),
    ] {
        let p = Palette::themed(dark, Kind::Intake, false, look, &a);
        assert_eq!(p.bg, hsla(t.bg));
        assert_eq!(p.k, Palette::new(dark, Kind::Intake, false, look).k);
        assert_eq!(chosen(&a, look, dark).tokens.bg, t.bg);
    }
    // Classic's own tokens were these before they moved into the palette.
    let p = Palette::new(true, Kind::Air, false, Look::Classic);
    assert_eq!(p.card, Hsla::from(gpui_kit::rgb(0x1b1b1e)));
    assert_eq!(p.sel, Hsla::from(gpui_kit::rgb(0x1f2633)));
    let p = Palette::new(false, Kind::Air, false, Look::Classic);
    assert_eq!(p.card2, Hsla::from(gpui_kit::rgb(0xffffff)));
    assert_eq!(p.hov, Hsla::from(gpui_kit::rgb(0xf6f6f7)));
    assert_eq!(
        p.select, p.blue,
        "Classic marks a selected row in blue on both tabs"
    );
}

#[test]
fn every_look_has_dark_and_light_presets_with_unique_keys() {
    for look in [Look::Tablo, Look::Classic] {
        for dark in [true, false] {
            assert!(presets(look, dark).count() >= 3, "{look:?} dark={dark}");
        }
    }
    for (i, p) in PRESETS.iter().enumerate() {
        assert!(PRESETS[i + 1..].iter().all(|q| q.key != p.key), "{}", p.key);
        assert!(!p.name.0.is_empty() && !p.name.1.is_empty());
    }
    let mut a = Appearance::default();
    a.set_preset(Look::Tablo, true, "paper");
    assert_eq!(
        chosen(&a, Look::Tablo, true).key,
        "night",
        "a light preset is not dark"
    );
    a.set_preset(Look::Classic, true, "nope");
    assert_eq!(chosen(&a, Look::Classic, true).key, "classic-dark");
}

/// Each preset is tuned by hand; these are the floors it keeps.
#[test]
fn presets_read_well() {
    for p in &PRESETS {
        let t = &p.tokens;
        let bg = hsla(t.bg);
        let on = |c: u32| contrast(hsla(c), bg);
        let k = p.key;
        assert_eq!(luminance(bg) < 0.2, p.dark, "{k}: dark or light");
        assert!(on(t.text) >= 7.0, "{k}: text {}", on(t.text));
        assert!(on(t.text_2) >= 4.5, "{k}: text_2 {}", on(t.text_2));
        assert!(on(t.text_3) >= 2.9, "{k}: text_3 {}", on(t.text_3));
        assert!(
            contrast(hsla(t.text), hsla(t.surface)) >= 7.0,
            "{k}: surface"
        );
        for (name, c) in [("red", t.red), ("amber", t.amber), ("green", t.green)] {
            assert!(on(c) >= 2.9, "{k}: {name} {}", on(c));
        }
        for (fill, ink) in [(t.green, t.green_ink), (t.blue, t.blue_ink)] {
            let c = contrast(hsla(fill), hsla(ink));
            assert!(c >= 3.0, "{k}: ink on {fill:08x}: {c}");
        }
        let hair = contrast(over(hsla(t.line_2), bg), bg);
        assert!(hair >= 1.15, "{k}: line_2 {hair}");
    }
}

/// Words read at 4.5:1 (WCAG 1.4.3) in every preset, on every ground they are written on:
/// the window, a tile or panel, a dialog, a menu or tooltip, a Classic card. The three greys
/// and the colours used as text (errors, warnings, states) are held to it; the faint grey
/// is for zeros and what is off, and stays below the third grey. Ink on a filled green (a
/// pill, a chip, Classic's Air button) is text too.
#[test]
fn text_reads_on_every_ground() {
    for p in &PRESETS {
        let t = &p.tokens;
        let k = p.key;
        let grounds = [
            ("bg", t.bg),
            ("bg_2", t.bg_2),
            ("surface", t.surface),
            ("menu", t.menu),
            ("card", t.card),
        ];
        for (name, c) in [
            ("text", t.text),
            ("text_2", t.text_2),
            ("text_3", t.text_3),
            ("red", t.red),
            ("amber", t.amber),
            ("green", t.green),
        ] {
            for (g, under) in grounds {
                let r = contrast(hsla(c), hsla(under));
                assert!(r >= 4.5, "{k}: {name} on {g}: {r:.2}");
            }
        }
        let bg = hsla(t.bg);
        let (t2, t3, faint) = (hsla(t.text_2), hsla(t.text_3), hsla(t.faint));
        assert!(
            contrast(t2, t3) >= 1.25,
            "{k}: text_2 and text_3 look the same"
        );
        assert!(
            contrast(faint, bg) < contrast(t3, bg),
            "{k}: faint is dimmer than text_3"
        );
        assert!(contrast(faint, bg) >= 2.5, "{k}: a faint zero still shows");
        let ink = contrast(hsla(t.green), hsla(t.green_ink));
        assert!(ink >= 4.5, "{k}: ink on green {ink:.2}");
        // Words in blue (a state, the log's «info») take the palette's blue for text.
        let pal = Palette::of(t, p.dark, Kind::Intake, false, p.look, None);
        for (g, under) in grounds {
            let r = contrast(pal.blue_text, hsla(under));
            assert!(r >= 4.5, "{k}: blue text on {g}: {r:.2}");
        }
        // Words in the tab's colour: on the grounds, on a picked row, and in a dark theme on
        // a tinted button in it.
        for (g, under) in grounds {
            let picked = picked_over(&pal, hsla(under));
            let mut on = vec![("", hsla(under)), (", picked", picked)];
            if p.dark && g != "menu" {
                on.push((", a tinted button", over(pal.k.opacity(TINT), picked)));
                on.push((", the pointer on it", over(pal.k.opacity(TINT_HOVER), picked)));
            }
            for (what, under) in on {
                let r = contrast(pal.k_text(), under);
                assert!(r >= 4.5, "{k}: the tab's colour as words on {g}{what}: {r:.2}");
            }
        }
    }
    // Where the colour reads as it is, it stays as it is.
    let tablo = Palette::new(true, Kind::Intake, false, Look::Tablo);
    assert_eq!(tablo.k_text(), tablo.k);
}

/// Words on a filled blue read at 4.5:1 in every preset (round 13): a blue button (Classic's
/// Intake tab colour with its ink), and the figure of a download's bar where the fill runs
/// under it, in the better of white and Classic's near-black, as the bar picks it. Dark
/// Classic's and OLED's #4d8dff held white at 3.2:1; their blue is light Classic's now.
#[test]
fn words_read_on_a_blue_fill() {
    let near_black = rgb_hsla(0x111113);
    for p in &PRESETS {
        let t = &p.tokens;
        let k = p.key;
        let (blue, ink) = (hsla(t.blue), hsla(t.blue_ink));
        let r = contrast(blue, ink);
        assert!(r >= 4.5, "{k}: ink on blue {r:.2}");
        let pal = Palette::of(t, p.dark, Kind::Intake, false, p.look, None);
        if p.look == Look::Classic {
            assert_eq!(pal.k, pal.blue, "{k}: Intake's buttons are blue");
            assert!(contrast(pal.k, pal.k_ink) >= 4.5, "{k}: a blue button");
            let figure = contrast(gpui_kit::white(), blue).max(contrast(near_black, blue));
            assert!(figure >= 4.5, "{k}: a bar's figure on blue {figure:.2}");
        }
    }
    for key in ["classic-dark", "oled"] {
        let p = PRESETS.iter().find(|p| p.key == key).expect("a preset");
        let white = contrast(gpui_kit::white(), hsla(p.tokens.blue));
        assert!(white >= 5.1, "{key}: white on blue {white:.2}");
    }
}

#[test]
fn what_tab_reaches_is_scrolled_into_sight() {
    let view = (100., 500.);
    assert_eq!(
        scroll_to_show(view, (200., 232.), -50., 900.),
        None,
        "in sight"
    );
    assert_eq!(
        scroll_to_show(view, (600., 632.), 0., 900.),
        Some(-144.),
        "below"
    );
    assert_eq!(
        scroll_to_show(view, (60., 92.), -300., 900.),
        Some(-248.),
        "above"
    );
    assert_eq!(
        scroll_to_show(view, (600., 632.), -890., 900.),
        Some(-900.),
        "the end"
    );
    assert_eq!(
        scroll_to_show(view, (90., 120.), 0., 900.),
        None,
        "the very top"
    );
    assert_eq!(
        scroll_to_show(view, (520., 1200.), 0., 900.),
        Some(-408.),
        "a tall one"
    );
}

/// One tick box in both looks (round 13): a 16 px square with 4 px corners.
#[test]
fn the_tick_box_is_square_in_both_looks() {
    use gpui_kit::Styled as _;
    for look in [Look::Tablo, Look::Classic] {
        for on in [false, true] {
            let p = Palette::new(true, Kind::Intake, false, look);
            let mut b = check_box(on, false, &p);
            let s = b.style();
            let r = s.corner_radii.top_left.expect("rounded");
            assert_eq!(
                r,
                gpui_kit::AbsoluteLength::Pixels(px(CHECK_RADIUS)),
                "{look:?}: not a circle"
            );
            assert_eq!(
                s.size.width,
                Some(gpui_kit::Length::Definite(px(CHECK_BOX).into())),
                "{look:?}"
            );
        }
    }
}

#[test]
fn a_custom_accent_stays_readable() {
    for p in &PRESETS {
        for (_, _, rgb) in SWATCHES
            .iter()
            .chain(&[("", "", 0x000080), ("", "", 0xffffff)])
        {
            let mut a = Appearance::default();
            a.set_preset(p.look, p.dark, p.key);
            a.set_accent(p.look, Some(*rgb));
            let pal = Palette::themed(p.dark, Kind::Intake, false, p.look, &a);
            let (k, ink) = (pal.k, pal.k_ink);
            assert!(contrast(k, ink) >= 4.5, "{} {rgb:06x}: ink", p.key);
            assert!(contrast(k, pal.bg) >= 2.9, "{} {rgb:06x}: on bg", p.key);
            assert_eq!(pal.accent(Kind::Air), pal.accent(Kind::Intake));
        }
    }
    // Classic keeps its state colours; Tablo's lime is its accent.
    let mut a = Appearance::default();
    a.set_accent(Look::Classic, Some(0xec4899));
    a.set_accent(Look::Tablo, Some(0xec4899));
    let c = Palette::themed(true, Kind::Air, false, Look::Classic, &a);
    assert_eq!(c.green, hsla(CLASSIC_DARK.green));
    let t = Palette::themed(true, Kind::Air, false, Look::Tablo, &a);
    assert_eq!(t.green, t.k);
    // On paper a pale accent is the ink of a dark pill, as the lime is.
    a.set_accent(Look::Tablo, Some(0xe4f21a));
    let paper = Palette::themed(false, Kind::Air, false, Look::Tablo, &a);
    assert_eq!(paper.k, hsla(LIGHT.text));
}

#[test]
fn inks_are_tints_when_they_can_be() {
    let lime = rgb_hsla(0xe4f21a);
    assert!(luminance(ink_for(lime)) < 0.05);
    let blue = rgb_hsla(0x1d4ed8);
    assert!(luminance(ink_for(blue)) > 0.8);
}

#[test]
fn text_grows_and_big_figures_keep_their_room() {
    assert_eq!(scaled(13., 1.), 13.);
    assert_eq!(
        scaled(12.25, 1.),
        12.25,
        "the default size is the design's, exactly"
    );
    assert_eq!(rounded(10.25, 1.), 10.25);
    assert_eq!(rounded(10., Corners::Soft.factor()), 5.5);
    assert_eq!(rounded(10., Corners::Square.factor()), 2.);
    assert_eq!(rounded(16., Corners::Square.factor()), 3.);
    assert_eq!(rounded(3., Corners::Square.factor()), 3., "dots stay round");
    assert_eq!(scaled(12., 1.25), 15.);
    assert_eq!(scaled(14., 0.9), 12.5);
    assert_eq!(scaled(48., 1.25), 48.);
    assert!(scaled(24., 1.25) > 24. && scaled(24., 1.25) < 30.);
}

#[test]
fn fonts_are_found_however_they_are_spelt() {
    let names: Vec<String> = ["Consolas", "Inter", "Segoe UI Variable Text"]
        .map(String::from)
        .to_vec();
    assert_eq!(find_font(&names, " consolas "), Some("Consolas"));
    assert_eq!(find_font(&names, "Comic Sans MS"), None);
    assert_eq!(
        first_font(&names, &["Segoe UI Variable", "Segoe UI Variable Text"]),
        Some("Segoe UI Variable Text")
    );
    assert!(std::ptr::eq(intern("Inter X"), intern("Inter X")));
}

/// By its family alone: GPUI asks for no other name.
#[cfg(target_os = "linux")]
#[test]
fn inter_can_stand_in_for_a_font_of_the_system() {
    let families = |font: &[u8]| -> Vec<String> {
        let face = ttf_parser::Face::parse(font, 0).unwrap();
        let ids = [ttf_parser::name_id::FAMILY, ttf_parser::name_id::TYPOGRAPHIC_FAMILY];
        face.names().into_iter().filter(|n| ids.contains(&n.name_id)).filter_map(|n| n.to_string()).collect()
    };
    let font = super::fonts::inter_as_arial();
    let own = families(&font);
    assert!(!own.is_empty() && own.iter().all(|f| f == "Arial"), "{own:?}");
    assert_eq!(font.len(), FONTS[0].len());
    assert!(families(FONTS[0]).iter().all(|f| f == INTER));
}

#[test]
fn the_bundled_fonts_are_whole() {
    for f in FONTS {
        assert!(f.len() > 100_000 && f[..4] == [0, 1, 0, 0]);
    }
}

#[test]
fn mixing_is_linear_in_srgb() {
    let m = mix(gpui_kit::white(), gpui_kit::black(), 0.5).to_rgb();
    assert!((m.r - 0.5).abs() < 0.01 && (m.a - 1.0).abs() < 0.01);
}

#[test]
fn every_non_caption_glyph_draws_from_the_set() {
    for g in [
        glyph::ADD,
        glyph::CANCEL,
        glyph::MORE,
        glyph::SETTINGS,
        glyph::VIDEO,
        glyph::PEOPLE,
        glyph::LINK,
        glyph::SEARCH,
        glyph::REFRESH,
        glyph::CHECK,
        glyph::UP,
        glyph::DOWN,
        glyph::DELETE,
        glyph::PLAY,
        glyph::PAUSE,
        glyph::CHEVRON_DOWN,
        glyph::CHEVRON_UP,
        glyph::CHEVRON_RIGHT,
        glyph::GLOBE,
        glyph::WARNING,
        glyph::POWER,
        glyph::FOLDER,
        glyph::DOWNLOAD,
        glyph::DOCUMENT,
        glyph::COPY,
        glyph::CLOSE,
        glyph::CODE,
        glyph::INFO,
        glyph::ERROR,
        glyph::PHOTO,
        glyph::MUSIC,
        glyph::ZIP,
        glyph::SPEED_HIGH,
        glyph::SPEED_LOW,
        glyph::LIST,
        glyph::TABLE,
        glyph::FILTER,
        glyph::SORT,
        glyph::SAVE,
        glyph::LOGS,
        glyph::OPEN,
        glyph::CREATE,
        glyph::RENAME,
        glyph::AIR,
        glyph::INTAKE,
        glyph::HASH,
        glyph::MAGNET,
        glyph::COMMENT,
        glyph::PATH,
        glyph::FORCE,
        glyph::RECHECK,
        glyph::ANNOUNCE,
        glyph::EDIT,
        glyph::FOLDER_OPEN,
        glyph::NEW_FOLDER,
        glyph::PLAYER,
        glyph::MOVE,
        glyph::PLACE,
        glyph::ADD_PEER,
        glyph::BAN_PEER,
        glyph::ENCRYPTED,
        glyph::SUPER_SEED,
        glyph::ORDER,
        glyph::QUEUE_UP,
        glyph::QUEUE_DOWN,
        glyph::QUEUE_TOP,
        glyph::FIND,
        glyph::PUZZLE,
        glyph::RSS,
        glyph::HISTORY,
        glyph::UNPLUG,
        glyph::SHIELD,
        glyph::BED,
        glyph::DHT,
        glyph::UPTIME,
        glyph::READ_ALL,
        glyph::IMPORT,
        glyph::EXPORT,
        glyph::DISC,
        glyph::BOOK,
        glyph::SIDE,
        glyph::QUEUE,
        glyph::QUEUE_BOTTOM,
        glyph::BACK,
        glyph::REPLACE,
    ] {
        let key = glyph_key(g).unwrap_or_else(|| panic!("no icon for glyph {g:?}"));
        let path = icon_path(key, false);
        assert!(
            crate::icons::find(&path).is_some(),
            "glyph {g:?} draws {key}, which the set does not have"
        );
    }
    // the lock is a padlock (it was a shield with a tick)
    assert_eq!(glyph_key(glyph::SHIELD), Some("shield-check"));
    // only the window caption buttons stay Segoe Fluent
    for g in [glyph::MINIMIZE, glyph::MAXIMIZE, glyph::RESTORE] {
        assert_eq!(glyph_key(g), None, "{g:?}");
    }
}

#[test]
fn icon_paths_pick_the_solid_for_what_is_on() {
    assert_eq!(icon_path("folder", false).as_ref(), "icons/folder.svg");
    assert_eq!(icon_path("folder", true).as_ref(), "icons/fill/folder.svg");
    assert_eq!(icon_path("check", true).as_ref(), "icons/fill/check.svg");
    assert_eq!(icon_size(13.), 16.);
    assert_eq!(icon_size(10.), 12.);
}
