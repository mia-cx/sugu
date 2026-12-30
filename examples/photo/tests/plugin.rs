//! One host binary loads the file afresh. A failed operation never publishes a partial PNG.
use std::{fs, process::Command};

#[test]
fn replacing_a_plugin_changes_the_output_only_on_success() {
    let dir = std::env::temp_dir().join(format!("photo-plugin-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("input.png");
    let output = dir.join("output.png");
    image::RgbaImage::from_pixel(1, 2, image::Rgba([96, 96, 96, 255]))
        .save(&input)
        .unwrap();
    let original = fs::read(&input).unwrap();
    let run = |source: &str| {
        fs::write(dir.join("effect.sg"), source).unwrap();
        Command::new(env!("CARGO_BIN_EXE_photo"))
            .current_dir(&dir)
            .args(["input.png", "output.png", "--plugin", "effect.sg", "1000"])
            .output()
            .unwrap()
    };
    let effect = |body: &str| {
        format!(
            "fn apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int> {{
            {body}
            return move row
        }}"
        )
    };

    let made = run(include_str!("../bayer.sg"));
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let bayer = image::open(&output).unwrap().to_rgba8();
    let white = run(&effect("row = [255, 255, 255, 255]"));
    assert!(
        white.status.success(),
        "{}",
        String::from_utf8_lossy(&white.stderr)
    );
    let changed = image::open(&output).unwrap().to_rgba8();
    assert_ne!(bayer, changed);
    assert_eq!(changed.as_raw(), &[255; 8]);

    let published = fs::read(&output).unwrap();
    for (source, reason) in [
        (effect("if y == 1 { while true {} }"), "out of fuel"),
        (effect("if y == 1 { return [] }"), "expected 4"),
        (effect("row[0] = 256"), "outside 0 to 255"),
        (
            format!("import std::input\n{}", effect("let line = input#line()")),
            "needs Input",
        ),
    ] {
        let failed = run(&source);
        let message = String::from_utf8_lossy(&failed.stderr);
        assert!(
            !failed.status.success() && message.contains(reason),
            "{source}: {message}"
        );
        assert_eq!(fs::read(&output).unwrap(), published);
        assert_eq!(fs::read(&input).unwrap(), original);
    }
    fs::remove_dir_all(dir).unwrap();
}
