//! One job, which ends once: cancelled, or with its picture in place.
use std::error::Error;
use std::fmt;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTED: u8 = 2;

/// Shared by the work and by whoever may cancel it, such as the handler of Ctrl-C.
#[derive(Default)]
pub struct Stop {
    state: AtomicU8,
    /// How often the work asked, and when to cancel by itself. Lets a test stop at every place.
    #[cfg(test)]
    pub asked: AtomicUsize,
    #[cfg(test)]
    pub cancel_at: Option<usize>,
}

#[derive(Debug)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("cancelled")
    }
}

impl Error for Cancelled {}

impl Stop {
    /// Too late once the job is committed.
    pub fn cancel(&self) {
        let _ = self.end(CANCELLED);
    }

    /// Between two pieces of work.
    pub fn check(&self) -> Result<(), Cancelled> {
        self.count();
        match self.state.load(SeqCst) {
            CANCELLED => Err(Cancelled),
            _ => Ok(()),
        }
    }

    /// The last moment to cancel. After this, the job counts as done.
    pub fn commit(&self) -> Result<(), Cancelled> {
        self.count();
        self.end(COMMITTED)
    }

    fn end(&self, state: u8) -> Result<(), Cancelled> {
        let ended = self.state.compare_exchange(RUNNING, state, SeqCst, SeqCst);
        ended.map(drop).map_err(|_| Cancelled)
    }

    fn count(&self) {
        #[cfg(test)]
        if Some(self.asked.fetch_add(1, SeqCst)) == self.cancel_at {
            self.cancel();
        }
    }
}
