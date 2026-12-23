//! "Show the add dialog" off (Settings → Downloads): a torrent opened, dropped or passed by a
//! second launch goes straight to Intake with the settings' defaults — the download folder,
//! "add stopped", the default ratio, the layout and the excluded names (the engine applies
//! those). Air always gets the dialog: it has to know where the owner's files are.

use gpui_kit::{AsyncApp, Context, WeakEntity};

use super::gate::here::{show_action, tell_it_is_here};
use crate::{
    api::{AddRequest, Kind, Source},
    i18n::{L, Lf},
    model::{AppModel, ToastTone, failed_text},
    model_toasts::added_words,
};

/// Whether `receive_as` should add to `kind` without the dialog.
pub fn skips_dialog(m: &AppModel, kind: Kind) -> bool {
    kind == Kind::Intake
        && m.snap
            .as_deref()
            .is_some_and(|s| !s.settings.adding.show_dialog)
}

/// What is said of a torrent that was in the list already and got the trackers of another one.
pub fn merged_text(name: &str) -> String {
    Lf!(
        "“{name}” is already in the list. Its trackers were added.",
        "«{name}» уже в списке. Трекеры добавлены.",
    )
}

/// What the list had of an added torrent.
enum Was {
    New,
    /// It was there: only its trackers joined.
    Merged,
    /// It was there, and stays as it is.
    Here,
}

/// Adds every source to Intake, one after another, and says how it went: in the window, or in a
/// notification while there is none (a link clicked with BoltTorrent in the tray).
pub fn add_now(m: &mut AppModel, sources: Vec<Source>, cx: &mut Context<AppModel>) {
    let b = m.backend();
    let folder = m
        .app
        .as_ref()
        .map(|a| a.download_dir.clone())
        .unwrap_or_default();
    let merge = super::links::merges(m);
    let (paused, ratio) = m
        .snap
        .as_deref()
        .map(|s| {
            (
                s.settings.adding.start_paused,
                s.settings.default_ratio_limit,
            )
        })
        .unwrap_or((false, Some(2.0)));
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        // Settings may have asked for a notification of each torrent that is added.
        let told = b.alerts().await.is_ok_and(|a| a.show && a.added);
        for source in sources {
            let from = source.clone();
            // The name, the info hash, and whether the list had it before.
            let result: anyhow::Result<(String, String, Was)> = async {
                // The file list first: the name for the note, and a torrent already here.
                let p = b.preview(source.clone(), None, Kind::Intake).await?;
                let here = p.already.is_some();
                if here && !super::links::merges_into(&p, merge) {
                    return Ok((p.name, p.info_hash, Was::Here));
                }
                let hash = b.add(AddRequest {
                    source,
                    kind: Kind::Intake,
                    folder: folder.clone(),
                    only_files: None,
                    start_paused: paused,
                    ratio_limit: ratio,
                    opts: Default::default(),
                })
                .await?;
                Ok((p.name, hash, if here { Was::Merged } else { Was::New }))
            }
            .await;
            let _ = this.update(cx, |m, cx| match result {
                Ok((name, hash, Was::Here)) => tell_it_is_here(m, &name, hash, cx),
                Ok((name, hash, Was::Merged)) => {
                    crate::views::have::added(m, &from, &hash);
                    let text = merged_text(&name);
                    m.tell_unseen(&text);
                    m.toast(text, ToastTone::Ok, None, Some(show_action(hash)), cx);
                }
                Ok((name, hash, Was::New)) => {
                    crate::views::have::added(m, &from, &hash);
                    let show = crate::views::have::show_action(m, &hash);
                    m.show_added(hash, cx);
                    if !told {
                        m.tell_unseen(&added_words(std::slice::from_ref(&name)));
                    }
                    m.toast_joined("added", name, ToastTone::Ok, None, show, added_words, cx);
                }
                Err(e) if super::links::gave_a_page(&e) => super::links::tell_not_added(m, from, &e, cx),
                Err(e) => {
                    let what = L("Couldn't add the torrent", "Не удалось добавить");
                    m.tell_unseen(&failed_text(what, &e));
                    m.failed(what, &e, cx);
                }
            });
        }
    })
    .detach();
}
