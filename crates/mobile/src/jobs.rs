//! Work for banks and price services runs on its own threads. The app's module
//! answers one call at a time, so results wait here until the next one.
use crate::backdrop::Look;
use momoni_services::{
    Completion,
    binance::{CoinCompletion, HistoryCompletion},
    investments::PriceCompletion,
    transfer::Copy,
};
use std::sync::{
    Arc,
    atomic::AtomicBool,
    mpsc::{Receiver, Sender, channel},
};

pub enum Done {
    Bank(usize, Completion),
    Prices(PriceCompletion),
    Coins(CoinCompletion),
    History(HistoryCompletion),
    /// What came from the Mac, and what would have cancelled it.
    Copy(Arc<AtomicBool>, Result<Copy, &'static str>),
    /// Whether the picture could be drawn and saved.
    Picture(Look, bool),
}

pub struct Jobs {
    send: Sender<Done>,
    done: Receiver<Done>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (send, done) = channel();
        Self { send, done }
    }
}

impl Jobs {
    pub fn run(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let send = self.send.clone();
        // Nobody reads the result of an app that was closed.
        std::thread::spawn(move || {
            let _ = send.send(work());
        });
    }

    pub fn finished(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }
}
