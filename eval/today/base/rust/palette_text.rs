use crate::palette::{Color, Palette};

/// What `parse` could and could not read.
pub struct Parsed {
    pub palette: Palette,
    /// Line numbers, from 1, that are not colours.
    pub bad_lines: Vec<usize>,
}

/// Reads a palette with one `#rrggbb` colour per line. Blank lines and lines starting with `;` are skipped.
pub fn parse(content: &str, name: &str) -> Parsed {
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
    Parsed { palette, bad_lines }
}

/// Writes a palette in the format `parse` reads.
pub fn format(palette: &Palette) -> String {
    let line = |c: &Color| format!("#{:02x}{:02x}{:02x}\n", c.red, c.green, c.blue);
    palette.colors.iter().map(line).collect()
}

fn color(line: &str) -> Option<Color> {
    let digits = line.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |at: usize| i32::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color { red: pair(0)?, green: pair(2)?, blue: pair(4)? })
}
