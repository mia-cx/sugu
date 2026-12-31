use crate::palette_text::{format, parse};

pub fn run() {
    let parsed = parse("; short\n#f80\n#FF8800\n#0aB\r\n\n#12\n#1234\n#12345\n#1234567\n#xyz\nf80\n#é1\n#123\n#010203", "Mixed");
    for color in &parsed.palette.colors {
        println!("{} {} {}", color.red, color.green, color.blue);
    }
    for line in &parsed.bad_lines {
        println!("{line}");
    }
    println!("{}", format(&parsed.palette));
}
