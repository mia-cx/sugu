//! One job at a time, which ends once: cancelled, or with its picture in place.
use std::error::Error;
use std::fmt;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

/// The user wants to end. This stays.
const QUIT: u8 = 1;
/// Newer work takes the place of this job.
const REPLACED: u8 = 2;
const COMMITTED: u8 = 4;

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
    /// Ends the running job and any after it. Too late for a job that is committed.
    pub fn cancel(&self) {
        self.state.fetch_or(QUIT, SeqCst);
    }

    /// Ends only the running job. Too late once it is committed.
    pub fn replace(&self) {
        let _ = self.end(REPLACED);
    }

    /// Between two pieces of work.
    pub fn check(&self) -> Result<(), Cancelled> {
        self.count();
        match self.state.load(SeqCst) {
            state if state == 0 || state & COMMITTED != 0 => Ok(()),
            _ => Err(Cancelled),
        }
    }

    /// The last moment to cancel. After this, the job counts as done.
    pub fn commit(&self) -> Result<(), Cancelled> {
        self.count();
        self.end(COMMITTED)
    }

    /// After a job has ended, makes room for the next one, unless the user wants to end.
    pub fn next(&self) -> Result<(), Cancelled> {
        match self.state.fetch_and(QUIT, SeqCst) & QUIT {
            0 => Ok(()),
            _ => Err(Cancelled),
        }
    }

    /// Everything is in one value, so only one of them can be first.
    fn end(&self, state: u8) -> Result<(), Cancelled> {
        let ended = self.state.compare_exchange(0, state, SeqCst, SeqCst);
        ended.map(drop).map_err(|_| Cancelled)
    }

    fn count(&self) {
        #[cfg(test)]
        if Some(self.asked.fetch_add(1, SeqCst)) == self.cancel_at {
            self.cancel();
        }
    }
}
