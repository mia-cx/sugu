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

fn exercise(limit: usize, edits: i32) {
    let mut steps = History::new(limit);
    let mut tiles = vec![tile(0), tile(9)];
    for edit in 1..=edits {
        paint(&mut steps, &mut tiles, edit * 10);
    }
    show(&steps, &tiles);
    for _ in 0..edits {
        steps.undo(&mut tiles);
        show(&steps, &tiles);
    }
    steps.redo(&mut tiles);
    show(&steps, &tiles);
    paint(&mut steps, &mut tiles, 77);
    show(&steps, &tiles);
}

pub fn run() {
    exercise(3, 4);
    exercise(3, 7);
    exercise(1, 2);
    exercise(5, 2);
}
