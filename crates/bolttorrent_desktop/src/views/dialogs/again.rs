//! "Download again" / «Скачать заново»: a download that was complete and whose files are not found
//! stands until its person says what to do (issues #43 and #44). This is the one way that
//! downloads, so it asks once more, with the folder and how much it can be.

use std::rc::Rc;

use gpui_kit::Context;

use crate::{
    format::bytes,
    i18n::{L, Lf},
    model::AppModel,
    views::session_ctl::Confirm,
};

/// The command, on its buttons and on the question's.
pub fn label() -> &'static str {
    L("Download again", "Скачать заново")
}

/// Asks, then downloads.
pub fn ask(m: &mut AppModel, hash: String, cx: &mut Context<AppModel>) {
    let Some(t) = m.torrent(&hash) else { return };
    let (name, folder, size) = (&t.name, &t.folder, bytes(t.selected_bytes));
    let instead = super::use_folder::label();
    let title = L("Download the files again?", "Скачать файлы заново?");
    let text = Lf!(
        "BoltTorrent checks what is in {folder} and downloads the missing files there, up to {size}.\nIf they lie in another folder, choose “{instead}”: then nothing has to be downloaded.",
        "BoltTorrent проверит, что есть в {folder}, и скачает туда недостающие файлы, до {size}.\nЕсли они лежат в другой папке, выберите «{instead}»: тогда качать ничего не придётся.",
    );
    m.win.confirm = Some(Confirm {
        title: title.to_owned(),
        about: Some(name.clone()),
        text,
        ok: label().to_owned(),
        danger: false,
        run: Rc::new(move |m, cx| {
            let call = m.backend().download_again(&hash);
            m.act(L("Couldn't download again", "Не удалось скачать заново"), call, cx).detach();
        }),
        other: None,
    });
    cx.notify();
}
