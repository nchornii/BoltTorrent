//! What a view does with an answer that takes a while: the engine's, the disk's, a clock's.

use std::time::Duration;

use gpui_kit::{AsyncApp, Context, Task, WeakEntity};

pub trait After<V: 'static> {
    /// Hands the answer of `work` to `then` once it is there. A view that is gone by then hears nothing.
    fn after<A: 'static, R>(
        &mut self,
        work: impl Future<Output = A> + 'static,
        then: impl FnOnce(&mut V, A, &mut Context<V>) -> R + 'static,
    );

    /// [`After::after`] for an answer that may be missing (`Option`) or may have failed (`Result`): then
    /// nothing is done.
    fn after_ok<A: IntoIterator + 'static, R>(
        &mut self,
        work: impl Future<Output = A> + 'static,
        then: impl FnOnce(&mut V, A::Item, &mut Context<V>) -> R + 'static,
    );

    /// Runs `then` when `wait` is over, unless the task is dropped before.
    #[must_use = "dropped, it does nothing: keep it or `detach` it"]
    fn after_time<R>(
        &mut self,
        wait: Duration,
        then: impl FnOnce(&mut V, &mut Context<V>) -> R + 'static,
    ) -> Task<()>;
}

impl<V: 'static> After<V> for Context<'_, V> {
    fn after<A: 'static, R>(
        &mut self,
        work: impl Future<Output = A> + 'static,
        then: impl FnOnce(&mut V, A, &mut Context<V>) -> R + 'static,
    ) {
        self.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
            let answer = work.await;
            let _ = this.update(cx, |v, cx| then(v, answer, cx));
        })
        .detach();
    }

    fn after_ok<A: IntoIterator + 'static, R>(
        &mut self,
        work: impl Future<Output = A> + 'static,
        then: impl FnOnce(&mut V, A::Item, &mut Context<V>) -> R + 'static,
    ) {
        self.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
            if let Some(answer) = work.await.into_iter().next() {
                let _ = this.update(cx, |v, cx| then(v, answer, cx));
            }
        })
        .detach();
    }

    fn after_time<R>(
        &mut self,
        wait: Duration,
        then: impl FnOnce(&mut V, &mut Context<V>) -> R + 'static,
    ) -> Task<()> {
        self.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |v, cx| then(v, cx));
        })
    }
}
