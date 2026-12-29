//! Throwaway model for #23. Can a worker leave a partial edit in the app?
//! One host, one worker at a time. Rendezvous make the interruption points repeatable.
use std::{mem, sync::mpsc::sync_channel, thread};

#[derive(Clone, Debug, Default, PartialEq)]
struct Document {
    records: [u8; 2],
    image: Box<[u8; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Point {
    Queued,
    Open,
    First,
    Second,
    Engine,
    Image,
    Closed,
    Publish,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Panic,
    Error,
    Cancelled,
    Budget,
    Stale,
    Lost,
}
use Point::*;
use Stop::*;
type Status = Result<(), Stop>;

// Each row gives the fuel to reach this stop, the exposed &mut prefix
// (two records, two pixels), and the number of external writes and closes.
const POINTS: [(Point, u8, [u8; 4], usize); 8] = [
    (Queued, 0, [0, 0, 0, 0], 0),
    (Open, 1, [0, 0, 0, 0], 1),
    (First, 2, [1, 0, 0, 0], 1),
    (Second, 3, [1, 2, 0, 0], 1),
    (Engine, 4, [1, 2, 3, 0], 1),
    (Image, 5, [1, 2, 3, 4], 1),
    (Closed, 6, [1, 2, 3, 4], 1),
    (Publish, 7, [1, 2, 3, 4], 1),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Fail(Point, Stop),
    ChangeDocument,
    ReloadPlugin,
    ReplaceOwner,
    NoUndoSpace,
    BadClose,
    PanicAndBadRelease,
    LoseWorker,
    Finish,
}
use Event::*;

// Races deliberately let a valid result arrive before the host's last check.
const EXTRA: [(Event, Stop, usize); 7] = [
    (ChangeDocument, Stale, 0),
    (ReloadPlugin, Cancelled, 0),
    (ReplaceOwner, Cancelled, 0),
    (NoUndoSpace, Budget, 0),
    (BadClose, Error, 0),
    (PanicAndBadRelease, Panic, 1),
    (LoseWorker, Lost, 0),
];

// Sugu would propagate a private stop status through generated cleanup paths.
// The engine reports a status at a poll. No Rust unwind crosses a boundary.
type Poll<'a> = dyn FnMut(Point, &Document) -> Status + 'a;

fn nested_edit(draft: &mut Document, poll: &mut Poll) -> Status {
    draft.records[1] = 2;
    poll(Second, draft)
}

fn engine(draft: &mut Document, poll: &mut Poll) -> Status {
    draft.image[0] = 3;
    poll(Engine, draft)?;
    draft.image[1] = 4;
    Ok(())
}

fn work(mut draft: Document, poll: &mut Poll) -> Result<Document, Stop> {
    poll(Queued, &draft)?;
    poll(Open, &draft)?;
    draft.records[0] = 1;
    poll(First, &draft)?;
    nested_edit(&mut draft, poll)?;
    engine(&mut draft, poll)?;
    poll(Image, &draft)?;
    poll(Closed, &draft)?;
    Ok(draft)
}

#[derive(Default)]
struct Host {
    doc: Document,
    history: Vec<(&'static str, Document)>,
    revision: u64,
    plugin: u64,
    owner: u64,
    serial: u64,
    active: Option<u64>,
    file: Option<u64>,
    bytes: Vec<u8>,
    closes: usize,
    warnings: usize,
    busy: bool,
    engine_id: u64,
}

impl Host {
    fn commit(&mut self, name: &'static str, draft: Document, byte_limit: usize) -> Status {
        let bytes = (self.history.len() + 1) * (size_of::<Document>() + draft.image.len());
        if bytes > byte_limit {
            return Err(Budget);
        }
        self.history.try_reserve(1).map_err(|_| Budget)?;
        self.history
            .push((name, mem::replace(&mut self.doc, draft)));
        self.revision += 1;
        Ok(())
    }

    fn undo(&mut self) {
        self.doc = self.history.pop().unwrap().1;
        self.revision += 1;
    }

    fn release(&mut self, event: Event) -> Status {
        assert!(!self.busy);
        assert_eq!(self.file.take(), Some(self.serial));
        self.closes += 1;
        if matches!(event, BadClose | PanicAndBadRelease) {
            return Err(Error);
        }
        Ok(())
    }

    fn callback(&mut self, ticket: u64) -> Status {
        if self.active != Some(ticket) {
            return Err(Cancelled);
        }
        self.bytes.push(42);
        Ok(())
    }

    fn call(&mut self, event: Event) -> Status {
        self.serial += 1;
        self.active = Some(self.serial);
        if self.serial > 1 {
            assert_eq!(self.callback(self.serial - 1), Err(Cancelled));
        }
        let result = self.edit(event);
        self.active = None;
        result
    }

    fn edit(&mut self, event: Event) -> Status {
        let ticket = self.serial;
        let (plugin, owner, revision) = (self.plugin, self.owner, self.revision);
        let input = self.doc.clone();
        let mut fuel = match event {
            Fail(point, Budget) => POINTS.iter().find(|row| row.0 == point).unwrap().1,
            _ => 8,
        };
        let mut check = |host: &mut Self, point: Point, draft: &Document| {
            if let Fail(at, cause) = event
                && at == point
            {
                let [a, b] = draft.records;
                let [x, y] = *draft.image;
                assert_eq!(
                    [a, b, x, y],
                    POINTS.iter().find(|row| row.0 == at).unwrap().2
                );
                match cause {
                    Cancelled => {
                        host.active = None;
                        assert_eq!(host.callback(ticket), Err(Cancelled));
                    }
                    Budget => assert_eq!(fuel, 0),
                    _ => return Err(cause),
                }
            }
            if host.active != Some(ticket) {
                return Err(Cancelled);
            }
            fuel = fuel.checked_sub(1).ok_or_else(|| {
                assert_eq!(event, Fail(point, Budget));
                Budget
            })?;
            Ok(())
        };

        let result = thread::scope(|scope| {
            let (send, requests) = sync_channel(0);
            let (reply, responses) = sync_channel(0);
            let worker = scope.spawn(move || {
                work(input, &mut |point, draft| {
                    send.send((point, draft.clone())).unwrap();
                    responses.recv().unwrap_or(Err(Lost))
                })
            });
            for (point, snapshot) in requests {
                match point {
                    Open => {
                        self.file = Some(ticket);
                        self.callback(ticket).unwrap();
                    }
                    Engine => {
                        self.busy = true;
                        if event == LoseWorker {
                            drop(reply); // sever the transport with both resources live
                            break;
                        }
                    }
                    Image => self.busy = false,
                    Closed => {
                        if let Err(stop) = self.release(event) {
                            reply.send(Err(stop)).unwrap();
                            break;
                        }
                    }
                    _ => {}
                }
                let status = if point == Engine && event == PanicAndBadRelease {
                    Err(Panic)
                } else {
                    check(self, point, &snapshot)
                };
                reply.send(status).unwrap();
            }
            worker.join().unwrap()
        });

        // Join acknowledges the last possible use even on channel loss.
        if self.busy {
            if matches!(result, Err(Panic | Lost)) {
                self.engine_id += 1;
            }
            self.busy = false;
        }
        if self.file.is_some() && self.release(event).is_err() {
            self.warnings += 1;
        }
        let draft = result?;
        match event {
            ChangeDocument => {
                let mut other = self.doc.clone();
                other.records[0] = 9;
                self.commit("Other", other, usize::MAX)?;
            }
            ReloadPlugin => self.plugin += 1,
            ReplaceOwner => self.owner += 1,
            _ => {}
        }
        check(self, Publish, &draft)?;
        if (self.plugin, self.owner) != (plugin, owner) {
            return Err(Cancelled);
        }
        if self.revision != revision {
            return Err(Stale);
        }
        let limit = if event == NoUndoSpace { 0 } else { usize::MAX };
        self.commit("Layer", draft, limit)
    }
}

fn run(event: Event, expected: Stop, writes: usize, warnings: usize, resets: u64) {
    let mut host = Host::default();
    let mut previous = Document::default();
    previous.image[1] = 8;
    host.doc = previous.clone();
    host.commit("Prior", Document::default(), usize::MAX)
        .unwrap();
    assert_eq!(host.call(event), Err(expected), "{event:?}");
    assert_eq!(host.bytes, vec![42; writes]);
    assert_eq!(
        (host.closes, host.warnings, host.engine_id),
        (writes, warnings, resets)
    );
    assert!(!host.busy && host.file.is_none() && host.active.is_none());
    if event == ChangeDocument {
        assert_eq!(host.doc.records, [9, 0]);
        assert_eq!(*host.doc.image, [0, 0]);
        assert_eq!(
            host.history,
            [("Prior", previous), ("Other", Document::default())]
        );
    } else {
        assert_eq!(host.doc, Document::default());
        assert_eq!(host.history, [("Prior", previous)]);
    }
    let before = host.doc.clone();
    let history = host.history.clone();
    assert_eq!(host.revision, history.len() as u64);
    assert_eq!(host.call(Finish), Ok(()));
    assert_eq!(host.doc.records, [1, 2]);
    assert_eq!(*host.doc.image, [3, 4]);
    assert_eq!(host.history.last(), Some(&("Layer", before.clone())));
    assert_eq!(host.bytes, vec![42; writes + 1]);
    assert_eq!(host.closes, writes + 1);
    assert!(!host.busy && host.file.is_none() && host.active.is_none());
    host.undo();
    assert_eq!((host.doc, host.history), (before, history));
    println!(
        "{event:?} -> {expected:?}, writes/closes {writes}, warnings {warnings}, engine resets {resets}, next edit + undo OK"
    );
}

fn main() {
    for (point, _, _, writes) in POINTS {
        for cause in [Panic, Error, Cancelled, Budget] {
            let resets = u64::from(point == Engine && cause == Panic);
            run(Fail(point, cause), cause, writes, 0, resets);
        }
    }
    for (event, expected, warnings) in EXTRA {
        let resets = u64::from(matches!(event, LoseWorker | PanicAndBadRelease));
        run(event, expected, 1, warnings, resets);
    }
}
