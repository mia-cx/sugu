use crate::pixels::{Pixels, Size};
use crate::selection::Selection;

fn digest(image: &Pixels) -> i32 {
    let size = image.size();
    let mut sum = size.width;
    for y in 0..size.height {
        for x in 0..size.width {
            for channel in 0..4 {
                sum = (sum * 31 + image.read(x, y, channel)) % 1000003;
            }
        }
    }
    sum
}

fn ramp() -> Pixels {
    let mut image = Pixels::new(Size { width: 6, height: 5 }, [0, 0, 0, 255]);
    for at in 0..120 {
        image.write(at / 4 % 6, at / 24, (at % 4) as usize, at * 2 + 1);
    }
    image
}

fn exercise(x: i32, y: i32, width: i32, height: i32, flip: bool, to_x: i32, to_y: i32) {
    let mut image = ramp();
    let mut held = Selection::lift(&mut image, x, y, width, height);
    println!("{}", digest(&image));
    println!("{}", held.area());
    if flip {
        held.mirror();
    }
    held.drop_on(&mut image, to_x, to_y);
    println!("{}", digest(&image));
}

pub fn run() {
    exercise(1, 1, 3, 2, false, 1, 1);
    exercise(1, 1, 3, 2, true, 2, 3);
    exercise(0, 0, 6, 5, true, -2, 1);
    exercise(5, 4, 1, 1, false, 0, 0);
    exercise(2, 0, 4, 3, true, 4, 3);
}
