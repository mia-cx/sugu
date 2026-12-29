use crate::palette::{Color, Palette};
use crate::pixels::Pixels;

/// How `diffuse` spreads rounding errors.
#[derive(Clone, Copy)]
pub struct Diffusion {
    /// Percent of each error passed on. Lower values give flatter areas and less noise.
    pub strength: i32,
    /// Alternates the direction of rows, which hides diagonal streaks.
    pub serpentine: bool,
}

impl Default for Diffusion {
    fn default() -> Self {
        Diffusion { strength: 100, serpentine: true }
    }
}

const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// Replaces every pixel by a palette colour with Floyd-Steinberg error diffusion.
/// Alpha stays. An empty palette changes nothing. Returns how many pixels changed.
pub fn diffuse(image: &mut Pixels, colors: &Palette, options: Diffusion) -> i32 {
    if colors.colors.is_empty() {
        return 0;
    }
    let size = image.size();
    let mut changed = 0;
    for y in 0..size.height {
        let backwards = options.serpentine && y % 2 == 1;
        for step in 0..size.width {
            let x = if backwards { size.width - 1 - step } else { step };
            let ahead = if backwards { -1 } else { 1 };
            if settle(image, colors, x, y, options.strength, ahead) {
                changed += 1;
            }
        }
    }
    changed
}

/// Replaces every pixel by a palette colour with a repeating 4 by 4 pattern.
/// Unlike `diffuse`, each pixel depends only on itself, so tiles match at their edges.
/// `spread` is how far the pattern may push a channel, from 0 to 255.
pub fn ordered(image: &mut Pixels, colors: &Palette, spread: i32) {
    let size = image.size();
    for y in 0..size.height {
        for x in 0..size.width {
            let push = (BAYER[(y % 4 * 4 + x % 4) as usize] * 2 - 15) * spread / 32;
            let mut wanted = color_at(image, x, y);
            wanted.red += push;
            wanted.green += push;
            wanted.blue += push;
            let Some(chosen) = colors.nearest(wanted) else {
                return;
            };
            put(image, x, y, colors.colors[chosen]);
        }
    }
}

fn settle(image: &mut Pixels, colors: &Palette, x: i32, y: i32, strength: i32, ahead: i32) -> bool {
    let wanted = color_at(image, x, y);
    let Some(chosen) = colors.nearest(wanted) else {
        return false;
    };
    let chosen = colors.colors[chosen];
    let errors = [wanted.red - chosen.red, wanted.green - chosen.green, wanted.blue - chosen.blue];
    put(image, x, y, chosen);
    let mut changed = false;
    for (channel, error) in errors.into_iter().enumerate() {
        let error = error * strength / 100;
        if error != 0 {
            changed = true;
            nudge(image, x + ahead, y, channel, error * 7 / 16);
            nudge(image, x - ahead, y + 1, channel, error * 3 / 16);
            nudge(image, x, y + 1, channel, error * 5 / 16);
            nudge(image, x + ahead, y + 1, channel, error / 16);
        }
    }
    changed
}

fn nudge(image: &mut Pixels, x: i32, y: i32, channel: usize, amount: i32) {
    let current = image.read(x, y, channel);
    image.write(x, y, channel, current + amount);
}

fn color_at(image: &Pixels, x: i32, y: i32) -> Color {
    Color {
        red: image.read(x, y, 0),
        green: image.read(x, y, 1),
        blue: image.read(x, y, 2),
    }
}

fn put(image: &mut Pixels, x: i32, y: i32, color: Color) {
    image.write(x, y, 0, color.red);
    image.write(x, y, 1, color.green);
    image.write(x, y, 2, color.blue);
}
