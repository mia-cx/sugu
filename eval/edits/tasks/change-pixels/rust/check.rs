use crate::dither::{Diffusion, diffuse, ordered};
use crate::palette::{Color, Palette};
use crate::pixels::{Pixels, Point, Rgba, Size};

fn digest(image: &Pixels) -> i32 {
    let size = image.size();
    let mut sum = size.width;
    for y in 0..size.height {
        for x in 0..size.width {
            let c = image.read(Point { x, y });
            for value in [c.red, c.green, c.blue, c.alpha] {
                sum = (sum * 31 + value) % 1000003;
            }
        }
    }
    sum
}

fn ramp() -> Pixels {
    let mut image = Pixels::new(Size { width: 9, height: 7 }, [0, 0, 0, 255]);
    for y in 0..7 {
        for x in 0..9 {
            image.write(Point { x, y }, Rgba { red: x * 30, green: y * 25 + x, blue: 200 - x * y, alpha: 40 + x });
        }
    }
    image
}

fn colors() -> Palette {
    let mut colors = Palette::standard();
    colors.add(Color { red: 200, green: 40, blue: 60 });
    colors.add(Color { red: 30, green: 90, blue: 180 });
    colors
}

fn diffused(options: Diffusion) {
    let mut image = ramp();
    println!("{}", diffuse(&mut image, &colors(), options));
    println!("{}", digest(&image));
}

pub fn run() {
    diffused(Diffusion::default());
    diffused(Diffusion { strength: 60, ..Diffusion::default() });
    diffused(Diffusion { serpentine: false, ..Diffusion::default() });
    let mut image = ramp();
    ordered(&mut image, &colors(), 64);
    println!("{}", digest(&image));
    let empty = Palette { name: "Empty".into(), colors: vec![] };
    let mut untouched = ramp();
    println!("{}", diffuse(&mut untouched, &empty, Diffusion::default()));
    ordered(&mut untouched, &empty, 10);
    println!("{}", digest(&untouched));
}
