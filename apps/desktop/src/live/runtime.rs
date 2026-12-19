use super::Live;
use crate::Workspace;
use caelum_core::application::{Runtime, Store};
use rune::Waker;

pub fn setup(s: &mut Workspace, wake: Waker) {
    if let Some(live) = &mut s.live {
        live.diagrams = crate::diagrams::State::new(wake.clone());
        if !live.evaluation && !live.fixture {
            let path = Store::default_path();
            live.start(Store(path.clone()), wake.clone());
            if live.store_lock.is_some() {
                match caelum_api::Server::start(path.with_extension("api.json"), move || wake()) {
                    Ok(server) => live.api = Some(server),
                    Err(error) => eprintln!("Caelum API: {error}"),
                }
            }
        }
    }
}

impl Live {
    pub(crate) fn schedule(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    pub(crate) fn waker(&self) -> Option<Waker> {
        self.wake.clone()
    }

    pub(crate) fn start(&mut self, store: Store, wake: Waker) {
        match store.lock() {
            Ok(lock) => self.store_lock = Some(lock),
            Err(error) => {
                self.app.store_unavailable(error);
                return;
            }
        }
        self.wake = Some(wake.clone());
        self.media = crate::media::State::new(wake.clone());
        self.automations.attach(wake.clone());
        self.runtime = Some(Runtime::new(move || wake()));
        crate::composer::voice::refresh(self);
        self.app.enable_store(store.0);
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        drop(self.api.take());
        self.app.home.draft.text.clone_from(&self.home.editor.text);
        self.panels.remember(&mut self.app);
        for (i, editor) in self.drafts.iter().enumerate() {
            self.app.sessions[i].draft.clone_from(&editor.text);
        }
        drop(self.runtime.take());
        if let Err(error) = self.app.flush() {
            self.updates.abort_restart();
            eprintln!("{error}");
        }
    }
}
