use crate::files;
use crate::palette_files::{Loaded, load, load_all, parse, save};

fn show(loaded: &Loaded) {
    println!("{}\n{}", loaded.missing, loaded.palette.name);
    for c in &loaded.palette.colors {
        println!("{}", c.red * 65536 + c.green * 256 + c.blue);
    }
    println!("{}", loaded.bad_lines.len());
    for line in &loaded.bad_lines {
        println!("{line}");
    }
}

pub fn run() {
    files::write("dusk", "; dusk\n#392e52\n\nnope\n#FFAA00\n#392E52\n#12345\n");
    files::write("empty", "");
    show(&load("dusk"));
    show(&load("empty"));
    show(&load("gone"));
    show(&parse("#010203\n#zzzzzz", "Untitled"));
    let all = load_all(&["dusk", "lost", "empty"], |finished| println!("{finished}"));
    println!("{}", all.len());
    show(&all[1]);
    save(&all[0].palette, "copy");
    show(&load("copy"));
}
