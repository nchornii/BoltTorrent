//! Short words for what nearly every element says of itself, so that a view reads by its things and not by
//! its boxes.

use gpui_kit::{InteractiveElement, Stateful, Styled, px};

use super::*;

pub trait Words: Styled + Sized {
    /// Things in a line, `gap` px apart, each in the middle of its height.
    fn row(self, gap: f32) -> Self {
        self.flex().items_center().gap(px(gap))
    }

    /// Things one under another.
    fn col(self) -> Self {
        self.flex().flex_col()
    }

    /// What is in it stands in its middle.
    fn middle(self) -> Self {
        self.flex().items_center().justify_center()
    }

    /// It lies over all of what it is in.
    fn cover(self) -> Self {
        self.absolute().top_0().left_0().size_full()
    }

    /// It takes the room that is left, and no more: a long text in it is cut, it does not push.
    fn rest(self) -> Self {
        self.flex_1().min_w_0()
    }

    /// Letters of `size` px on lines of `line` px, as the user's text size makes them (`fs`).
    fn text(self, size: f32, line: f32) -> Self {
        self.text_size(fs(size)).line_height(fs(line))
    }

    /// Its id, by which the tests find it too.
    fn named(self, id: impl Into<SharedString>) -> Stateful<Self>
    where
        Self: InteractiveElement,
    {
        let id: SharedString = id.into();
        self.id(id.clone()).debug_selector(move || id.to_string())
    }
}

impl<T: Styled> Words for T {}
