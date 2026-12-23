//! Work handed to the runtime.

use futures::future::BoxFuture;
use tokio::{runtime::Handle, sync::oneshot, task::JoinError};

/// Runs `work` on the runtime `rt`; the answer comes with the future it returns, which may be dropped:
/// the work goes on. All such tasks are of one type: tokio's machinery of a task is compiled anew for
/// every type of future it is given (8 KB each time, for the two hundred and sixty commands of the
/// engine and the window).
pub fn run_on<R: Send + 'static>(
    rt: &Handle,
    work: BoxFuture<'static, R>,
) -> impl Future<Output = Result<R, JoinError>> + Send + 'static + use<R> {
    let (tx, rx) = oneshot::channel();
    let task: BoxFuture<'static, ()> = Box::pin(async move {
        let _ = tx.send(work.await);
    });
    let task = rt.spawn(task);
    async move {
        match rx.await {
            Ok(answer) => Ok(answer),
            // It ended without an answer: it panicked, or the runtime closes.
            Err(_) => Err(task.await.expect_err("the answer goes before the task ends")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };

    #[tokio::test]
    async fn the_answer_comes_and_a_panic_is_told() {
        let rt = Handle::current();
        assert_eq!(run_on(&rt, Box::pin(async { 7 })).await.unwrap(), 7);
        let e = run_on(&rt, Box::pin(async { panic!("on purpose") as u8 })).await.unwrap_err();
        assert!(e.is_panic());
    }

    /// A window that is closed drops the future of its command: the command goes on.
    #[tokio::test]
    async fn work_nobody_waits_for_goes_on() {
        let done = Arc::new(AtomicBool::new(false));
        let work = {
            let done = done.clone();
            async move {
                tokio::task::yield_now().await;
                done.store(true, Ordering::SeqCst);
            }
        };
        drop(run_on(&Handle::current(), Box::pin(work)));
        for _ in 0..200 {
            if done.load(Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the work stopped");
    }
}
