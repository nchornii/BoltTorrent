//! A film of the news, played once from its file: the frames are read off the window's thread a
//! few ahead of their time and let go as they pass, so a film of a hundred frames never lies in
//! the memory whole (a megapixel frame is 2.7 MB). It rests on its last frame.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{AsyncApp, Context, RenderImage, Task, WeakEntity};

use super::pictures;

/// So many frames wait for their time.
const AHEAD: usize = 3;
/// A frame without a time of its own.
const FRAME: Duration = Duration::from_millis(80);

pub struct Film {
    pub frame: Option<Arc<RenderImage>>,
    /// The last frame is shown.
    pub over: bool,
    _task: Task<()>,
}

/// Plays `path` in the film that `get` finds in the view.
pub fn play<V: 'static>(
    path: PathBuf,
    get: impl Fn(&mut V) -> Option<&mut Film> + 'static,
    cx: &mut Context<V>,
) -> Film {
    let (tx, rx) = async_channel::bounded(AHEAD);
    // A thread of its own: the frames of a file are read one out of another, and between them it
    // waits for the window to take them.
    std::thread::spawn(move || {
        let frames = match pictures::frames(&path) {
            Ok(frames) => frames,
            Err(e) => return tracing::warn!("A film of the news cannot be read: {e:#}"),
        };
        for frame in frames {
            let Ok(frame) = frame else { return };
            let lasts = Duration::from(frame.delay());
            let lasts = if lasts.is_zero() { FRAME } else { lasts };
            let image = Arc::new(pictures::render(frame.into_buffer()));
            // The film was put away.
            if tx.send_blocking((image, lasts)).is_err() {
                return;
            }
        }
    });
    let task = cx.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
        let mut due = Instant::now();
        while let Ok((image, lasts)) = rx.recv().await {
            let went = this.update(cx, |v, cx| {
                let Some(film) = get(v) else { return false };
                if let Some(old) = film.frame.replace(image) {
                    cx.drop_image(old, None);
                }
                cx.notify();
                true
            });
            if !matches!(went, Ok(true)) {
                return;
            }
            // From when it was due, not from now: a late frame does not make the film longer. After
            // a long halt it goes on from here.
            due = (due + lasts).max(Instant::now());
            cx.background_executor()
                .timer(due.saturating_duration_since(Instant::now()))
                .await;
        }
        let _ = this.update(cx, |v, cx| {
            if let Some(film) = get(v) {
                film.over = true;
            }
            cx.notify();
        });
    });
    Film { frame: None, over: false, _task: task }
}
