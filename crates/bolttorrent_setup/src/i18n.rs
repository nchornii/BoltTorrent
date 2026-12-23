//! The installer's languages are the app's (`bolttorrent_lang`): English and Russian in the code,
//! `L("English", "Русский")`, the others in the files of `languages/`. It speaks as Windows does
//! unless `--lang` says otherwise.

pub use bolttorrent_lang::{L, Lang, Lc, Lf, lang, plural, set_lang};

/// The language of Windows' menus, if BoltTorrent speaks it; else English.
pub fn system_lang() -> Lang {
    #[cfg(windows)]
    return Lang::of_system(bolttorrent_lang::windows_languages());
    #[cfg(not(windows))]
    Lang::En
}

/// "12.3 MB" / "12,3 МБ".
pub fn size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024. * 1024.);
    let (n, unit) = if mb >= 1024. { (mb / 1024., L("GB", "ГБ")) } else { (mb, L("MB", "МБ")) };
    format!("{} {unit}", bolttorrent_lang::numbers::decimal(format!("{n:.1}")))
}
