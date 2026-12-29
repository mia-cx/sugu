use crate::files;
use crate::palette::{Color, Palette};

/// What `load` could and could not read.
pub struct Loaded {
    pub palette: Palette,
    /// Line numbers, from 1, that are not colours.
    pub bad_lines: Vec<usize>,
}

/// Reads a palette file with one `#rrggbb` colour per line. Blank lines and lines starting with `;` are skipped.
pub fn load(name: &str) -> Loaded {
    parse(&files::read(name), name)
}

/// Reads several palette files in order and tells `progress` how many are finished.
pub fn load_all(names: &[&str], mut progress: impl FnMut(usize)) -> Vec<Loaded> {
    let mut all = vec![];
    for name in names {
        all.push(load(name));
        progress(all.len());
    }
    all
}

/// Writes a palette in the format `load` reads. Replaces an existing file.
pub fn save(palette: &Palette, name: &str) {
    let line = |c: &Color| format!("#{:02x}{:02x}{:02x}\n", c.red, c.green, c.blue);
    files::write(name, &palette.colors.iter().map(line).collect::<String>());
}

/// The same as `load`, for text that is already in memory.
pub fn parse(content: &str, name: &str) -> Loaded {
    let mut palette = Palette { name: name.into(), colors: vec![] };
    let mut bad_lines = vec![];
    for (at, line) in content.lines().enumerate() {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        match color(line) {
            Some(color) => {
                palette.add(color);
            }
            None => bad_lines.push(at + 1),
        }
    }
    Loaded { palette, bad_lines }
}

fn color(line: &str) -> Option<Color> {
    let digits = line.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |at: usize| i32::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color { red: pair(0)?, green: pair(2)?, blue: pair(4)? })
}
