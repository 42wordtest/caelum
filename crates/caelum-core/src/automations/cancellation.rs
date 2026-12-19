//! Each execution owns a dedicated thread, including its current-thread VM runtime.
//! Keep cancellation local to that worker so concurrent runs cannot interrupt each other.
use std::{
    cell::OnceCell,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[derive(Clone, Default)]
pub(super) struct Token(Arc<AtomicBool>);

thread_local! {
    static WORKER: OnceCell<Token> = const { OnceCell::new() };
}

impl Token {
    pub(super) fn install(self) {
        WORKER.with(|worker| assert!(worker.set(self).is_ok()));
    }

    pub(super) fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(super) fn requested(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

pub(crate) fn requested() -> bool {
    WORKER.with(|worker| worker.get().is_some_and(Token::requested))
}
