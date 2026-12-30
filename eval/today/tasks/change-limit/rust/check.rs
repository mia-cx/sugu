use crate::history::{Change, History};
use crate::pixels::{Pixels, Size};

fn tile(red: i32) -> Pixels {
    Pixels::new(Size { width: 2, height: 1 }, [red, 0, 0, 255])
}

fn paint(steps: &mut History, tiles: &mut [Pixels], red: i32) {
    let before = std::mem::replace(&mut tiles[0], tile(red));
    steps.record(Change { tile: 0, before });
}

fn show(steps: &History, tiles: &[Pixels]) {
    println!("{}\n{}\n{}\n{}", tiles[0].read(1, 0, 0), steps.can_undo(), steps.can_redo(), steps.stored_pixels());
}

fn exercise(edits: i32, undone: i32, limit: usize) {
    let mut steps = History::new(4);
    let mut tiles = vec![tile(0)];
    for edit in 1..=edits {
        paint(&mut steps, &mut tiles, edit * 10);
    }
    for _ in 0..undone {
        steps.undo(&mut tiles);
    }
    steps.set_limit(limit);
    show(&steps, &tiles);
    for edit in 6..9 {
        paint(&mut steps, &mut tiles, edit * 10);
    }
    show(&steps, &tiles);
    for _ in 0..6 {
        steps.undo(&mut tiles);
        show(&steps, &tiles);
    }
}

pub fn run() {
    exercise(5, 0, 2);
    exercise(4, 1, 6);
    exercise(3, 2, 0);
    exercise(0, 0, 3);
}
