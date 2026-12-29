use crate::contact::contact_sheet;
use crate::pixels::{Pixels, Size};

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

fn exercise(sizes: &[(i32, i32)], names: &[&str], size: Size) {
    let tile = |(at, &(width, height)): (usize, &(i32, i32))| {
        Pixels::new(Size { width, height }, [at as i32 * 40 + 10, 0, 0, 255])
    };
    let images: Vec<Pixels> = sizes.iter().enumerate().map(tile).collect();
    let sheet = contact_sheet(&images, names, size);
    println!("{}\n{}\n{}", sheet.skipped, sheet.image.size().height, digest(&sheet.image));
    for label in &sheet.labels {
        println!("{label}");
    }
}

pub fn run() {
    exercise(&[(4, 3), (5, 2), (3, 4)], &["cat", "dog", "owl"], Size { width: 12, height: 20 });
    exercise(&[(4, 3), (30, 1), (6, 2), (2, 9), (9, 2)], &["a", "wide", "b", "tall", "c"], Size { width: 10, height: 9 });
    exercise(&[], &[], Size { width: 3, height: 3 });
}
