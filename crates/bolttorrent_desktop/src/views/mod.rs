//! The regions of the window, one module each. Every region is a GPUI view entity made the same way:
//!
//! ```ignore
//! pub struct HeroView { model: Entity<AppModel> }
//!
//! impl HeroView {
//!     pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
//!         // Draw again whenever the model changes.
//!         cx.observe(&model, |_, _, cx| cx.notify()).detach();
//!         Self { model }
//!     }
//! }
//!
//! impl Render for HeroView {
//!     fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
//!         let p = theme::colors(cx);          // the tokens of app.css
//!         let m = self.model.read(cx);         // the state of store.ts
//!         // read what you need from `m` into locals, then build elements; an action:
//!         // .on_click(cx.listener(|this, _, _, cx| this.model.update(cx, |m, cx| {
//!         //     let call = m.backend().set_paused(&hash, true);
//!         //     m.act(L("Couldn't pause", "Не удалось поставить на паузу"), call, cx).detach();
//!         // })))
//!     }
//! }
//! ```
//!
//! Until a region is ported it draws `stub`: its name over its box.

pub mod after;
pub mod achievements;
pub mod add_window;
pub mod classic;
pub mod details;
pub mod dialogs;
pub mod drag;
pub mod drop_halves;
pub mod explain;
pub mod fixes;
pub mod have;
pub mod health_mark;
pub mod heatmap;
pub mod hero;
pub mod hints;
pub mod jump;
pub mod keys_card;
pub mod list;
pub mod check_files;
pub mod mark_complete;
pub mod mini;
pub mod offers;
pub mod palette;
pub mod popout;
pub mod popup;
pub mod remote;
pub mod removals;
pub mod session_ctl;
pub mod rss;
pub mod search;
pub mod search_filter;
pub mod search_plugins;
pub mod settings;
pub mod side;
pub mod speed_halves;
pub mod speed_menu;
pub mod stats;
pub mod status_bar;
pub mod tablo;
pub mod tip;
pub mod title_bar;
pub mod toasts;
pub mod tree;
pub mod update;

use gpui_kit::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};

use crate::theme::Words as _;
use crate::{
    chrome::{self, Corners as _},
    theme::{self, Palette},
};

/// The layer under a dialog (`.smoke` of app.css): it dims the whole window and takes every
/// click outside the dialog, except on the window buttons, which keep working (they are
/// Windows' own caption buttons, and a dialog should not make the window impossible to close).
/// Put the dialog over it, in a full-size box that centres it.
pub fn smoke(id: &'static str, p: &Palette) -> Div {
    let (caps, left) = (chrome::captions(), chrome::captions_left());
    let top = theme::size::title_bar();
    div()
        .cover()
        .bg(p.smoke)
        .main_corners()
        .child(
            div()
                .id(SharedString::from(format!("{id}-smoke-bar")))
                .occlude()
                .absolute()
                .top_0()
                .left(px(left))
                .right(px(caps))
                .h(px(top)),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-smoke")))
                .occlude()
                .absolute()
                .top(px(top))
                .left_0()
                .right_0()
                .bottom_0(),
        )
}
