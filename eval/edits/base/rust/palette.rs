#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: i32,
    pub green: i32,
    pub blue: i32,
}

#[derive(Clone, Debug)]
pub struct Palette {
    pub name: String,
    pub colors: Vec<Color>,
}

impl Palette {
    /// The palette new documents start with: black and white.
    pub fn standard() -> Self {
        Palette {
            name: "Black and white".into(),
            colors: vec![
                Color { red: 0, green: 0, blue: 0 },
                Color { red: 255, green: 255, blue: 255 },
            ],
        }
    }

    /// Adds a colour unless the palette already has it. Returns whether it was added.
    pub fn add(&mut self, color: Color) -> bool {
        if self.colors.contains(&color) {
            return false;
        }
        self.colors.push(color);
        true
    }

    /// Removes a colour and keeps the others in order. Returns whether it was there.
    pub fn remove(&mut self, color: Color) -> bool {
        let found = self.colors.iter().position(|c| *c == color);
        if let Some(at) = found {
            self.colors.remove(at);
        }
        found.is_some()
    }

    /// The index of the closest colour as the eye sees it, or `None` for an empty palette. Ties go to the first.
    pub fn nearest(&self, color: Color) -> Option<usize> {
        (0..self.colors.len()).min_by_key(|&at| distance_between(self.colors[at], color))
    }

    /// Orders the colours from dark to light.
    pub fn sort_by_lightness(&mut self) {
        self.colors.sort_by_key(|c| 299 * c.red + 587 * c.green + 114 * c.blue);
    }
}

// Red and blue count for less than green, and shift with how red the pair is.
fn distance_between(a: Color, b: Color) -> i32 {
    let mean = (a.red + b.red) / 2;
    let red = a.red - b.red;
    let green = a.green - b.green;
    let blue = a.blue - b.blue;
    let weighted_red = (512 + mean) * red * red / 256;
    let weighted_blue = (767 - mean) * blue * blue / 256;
    weighted_red + 4 * green * green + weighted_blue
}
