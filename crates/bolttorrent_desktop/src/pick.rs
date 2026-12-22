//! Choosing files and folders, and the clipboard. In a program both ends are one computer. In a
//! browser there are two: folders and most files are the server's, while a .torrent to add, a
//! list to import or a file to save are the user's own.

use std::path::{Path, PathBuf};

use futures::channel::oneshot;
use gpui_kit::{App, PathPromptOptions};

pub type Picked = oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>>;
pub type Placed = oneshot::Receiver<anyhow::Result<Option<PathBuf>>>;

/// Folders or files where the engine is.
pub fn paths(o: PathPromptOptions, cx: &App) -> Picked {
    #[cfg(target_family = "wasm")]
    return answer(cx, async move {
        let one = crate::page::on_server(o.directories, None).await?;
        Ok(one.map(|p| vec![p]))
    });
    #[cfg(not(target_family = "wasm"))]
    cx.prompt_for_paths(o)
}

/// Files of the user's own, which the engine then reads (`paths` says where they are).
pub fn own_files(o: PathPromptOptions, cx: &App) -> Picked {
    #[cfg(target_family = "wasm")]
    return answer(cx, crate::page::from_user(o.multiple));
    #[cfg(not(target_family = "wasm"))]
    cx.prompt_for_paths(o)
}

/// A folder of the user's own to put files in; a browser has its own for that.
pub fn own_folder(o: PathPromptOptions, cx: &App) -> Picked {
    #[cfg(target_family = "wasm")]
    {
        let _ = o;
        return answer(cx, async { Ok(Some(vec![PathBuf::from("Downloads")])) });
    }
    #[cfg(not(target_family = "wasm"))]
    cx.prompt_for_paths(o)
}

/// Where the engine puts a new file.
pub fn place(dir: &Path, name: &str, cx: &App) -> Placed {
    #[cfg(target_family = "wasm")]
    {
        let _ = dir;
        return answer(cx, crate::page::on_server(true, Some(name.to_owned())));
    }
    #[cfg(not(target_family = "wasm"))]
    cx.prompt_for_new_path(dir, Some(name))
}

/// Where the user wants a file of their own (`write`); a browser asks by itself, or not at all.
pub fn own_place(dir: &Path, name: &str, cx: &App) -> Placed {
    #[cfg(target_family = "wasm")]
    {
        let (_, name) = (dir, PathBuf::from(name));
        return answer(cx, async { Ok(Some(name)) });
    }
    #[cfg(not(target_family = "wasm"))]
    cx.prompt_for_new_path(dir, Some(name))
}

/// Writes a file to the place `own_place` gave.
pub fn write(path: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    #[cfg(target_family = "wasm")]
    {
        crate::page::hand_over(&path.display().to_string(), text.as_ref());
        Ok(())
    }
    #[cfg(not(target_family = "wasm"))]
    std::fs::write(path, text)
}

/// Reads a file `own_files` gave.
pub fn read(path: &Path) -> std::io::Result<String> {
    #[cfg(target_family = "wasm")]
    return crate::page::chosen_text(path);
    #[cfg(not(target_family = "wasm"))]
    std::fs::read_to_string(path)
}

/// Hands on the clipboard's text, for a menu or a button. What is pasted with the keys comes to a
/// page by itself (`web::take_pastes`).
pub fn clipboard(cx: &mut App, then: impl FnOnce(Option<String>, &mut App) + 'static) {
    #[cfg(target_family = "wasm")]
    cx.spawn(async move |cx: &mut gpui_kit::AsyncApp| {
        let text = crate::page::clipboard_text().await;
        cx.update(|cx| then(text, cx));
    })
    .detach();
    #[cfg(not(target_family = "wasm"))]
    {
        let text = cx.read_from_clipboard().and_then(|c| c.text());
        then(text, cx);
    }
}

#[cfg(target_family = "wasm")]
fn answer<T: 'static>(
    cx: &App,
    work: impl Future<Output = anyhow::Result<T>> + 'static,
) -> oneshot::Receiver<anyhow::Result<T>> {
    let (tx, rx) = oneshot::channel();
    cx.foreground_executor()
        .spawn(async move {
            let _ = tx.send(work.await);
        })
        .detach();
    rx
}
