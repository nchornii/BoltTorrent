//! Texts a view chooses by their width: with the letters of Inter they fit where they are put.

use super::*;
use crate::views::{classic::table::eta_in, tablo::figures_width};

/// Classic's «time left» is as wide as its cell or narrower at every time and at every width of the
/// column: a cell lets what does not fit out at its front, and «10 ч 18 мин» read as «0 ч 18 мин».
#[test]
fn a_time_left_fits_its_cell() {
    let letters = Arc::new(Letters::new());
    let _lang = crate::i18n::TEST_LOCK.lock();
    for lang in crate::i18n::checked() {
        let scene = Scene::new("look=classic&mode=intake&scenario=slow");
        let mut g = Glass::new(&scene, lang, letters.clone());
        g.cx().update(|window, _| {
            let size = theme::fs(12.5);
            let wide = |s: &str| figures_width(window, s, size, gpui_kit::FontWeight::NORMAL);
            let mut whole = 0;
            for w in [62., 70., 74., 78., 82., 90.] {
                for secs in (60..48 * 3600).step_by(60) {
                    let text = eta_in(secs, w, window);
                    assert!(wide(&text) <= w, "{lang:?}: «{text}» in {w} px takes {} px", wide(&text));
                    whole += usize::from(text == crate::format::eta(secs));
                }
            }
            assert!(whole > 0, "{lang:?}: both units where they fit");
        });
    }
}
