//! Runs a job again each time its sources change. One job runs at a time, for the newest sources.
use std::panic::resume_unwind;
use std::thread;
use std::time::Duration;

use crate::stop::{Cancelled, Stop};

/// Short enough to feel immediate. Reading a few small files this often costs next to nothing.
const PAUSE: Duration = Duration::from_millis(50);

/// Until `stop` is cancelled. `read` gives nothing while a file is missing, as when an editor replaces
/// it. `told` hears how each job ended, except for those that were cancelled.
pub fn watch<S: PartialEq + Sync>(
    stop: &Stop,
    read: impl Fn() -> Option<S>,
    job: impl Fn(&S, &Stop) -> Result<(), String> + Sync,
    mut told: impl FnMut(Result<(), String>),
) -> Result<(), Cancelled> {
    let (mut seen, mut done) = (None, None);
    loop {
        stop.next()?;
        let now = read();
        // The same twice in a row. An editor that takes longer to write a file gets a run too early,
        // and another one when it's done.
        let settled = now == seen;
        seen = now;
        if !settled || seen.is_none() || seen == done {
            thread::sleep(PAUSE);
            continue;
        }
        let sources = seen.take().expect("checked above");
        let ended = thread::scope(|scope| {
            let worker = scope.spawn(|| job(&sources, stop));
            while !worker.is_finished() {
                if read().is_some_and(|new| new != sources) {
                    stop.replace();
                }
                thread::sleep(PAUSE / 5);
            }
            worker.join().unwrap_or_else(|panic| resume_unwind(panic))
        });
        // A cancelled job is as good as never started. Its sources may even come back.
        if stop.check().is_ok() {
            told(ended);
            done = Some(sources);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, channel};

    /// Follows `sources`, and gives what was committed and what was told to the test.
    fn follow(first: &str, test: impl FnOnce(&dyn Fn(&str), Receiver<String>)) {
        let sources = Mutex::new(Some(first.to_string()));
        let (quit, (send, events)) = (Stop::default(), channel());
        let tell = send.clone();
        thread::scope(|scope| {
            scope.spawn(|| {
                let job = |source: &String, stop: &Stop| {
                    send.send(format!("start {source}")).unwrap();
                    if source == "broken" {
                        return Err("broken".to_string());
                    }
                    if source == "quit" {
                        // As if Ctrl-C came between the last check and the commit.
                        stop.check().unwrap();
                        quit.cancel();
                    }
                    while source.starts_with("slow") {
                        stop.check().map_err(|error| error.to_string())?;
                        thread::yield_now();
                    }
                    stop.commit().map_err(|error| error.to_string())?;
                    send.send(format!("made {source}")).unwrap();
                    Ok(())
                };
                let read = || sources.lock().unwrap().clone();
                let told = |ended: Result<(), String>| tell.send(format!("{ended:?}")).unwrap();
                assert!(watch(&quit, read, job, told).is_err());
            });
            let save = |source: &str| {
                *sources.lock().unwrap() = (!source.is_empty()).then(|| source.to_string());
            };
            test(&save, events);
            quit.cancel();
        });
    }

    fn expect(events: &Receiver<String>, wanted: &[&str]) {
        for wanted in wanted {
            let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(event, *wanted);
        }
    }

    #[test]
    fn newer_sources_cancel_the_running_job() {
        follow("slow 1", |save, events| {
            expect(&events, &["start slow 1"]);
            save("slow 2");
            expect(&events, &["start slow 2"]);
            save("fast");
            expect(&events, &["start fast", "made fast", "Ok(())"]);
            // Nothing runs while nothing changes.
            thread::sleep(PAUSE * 5);
            assert!(events.try_recv().is_err());
        });
    }

    #[test]
    fn a_cancelled_job_runs_again_when_its_sources_come_back() {
        follow("slow", |save, events| {
            expect(&events, &["start slow"]);
            save("other");
            expect(&events, &["start other", "made other", "Ok(())"]);
            save("slow");
            expect(&events, &["start slow"]);
        });
    }

    #[test]
    fn a_failure_is_told_once_and_the_next_save_counts() {
        follow("broken", |save, events| {
            expect(&events, &["start broken", "Err(\"broken\")"]);
            // An editor that replaces the file takes it away for a moment.
            save("");
            thread::sleep(PAUSE * 3);
            save("broken");
            thread::sleep(PAUSE * 5);
            assert!(events.try_recv().is_err());
            save("fixed");
            expect(&events, &["start fixed", "made fixed", "Ok(())"]);
        });
    }

    #[test]
    fn quitting_cancels_the_running_job() {
        follow("slow", |_, events| expect(&events, &["start slow"]));
    }

    #[test]
    fn nothing_is_made_once_the_user_quits() {
        follow("quit", |_, events| {
            expect(&events, &["start quit"]);
            // The loop has ended, and nothing was made or told.
            thread::sleep(PAUSE * 5);
            assert!(events.try_recv().is_err());
        });
    }
}
