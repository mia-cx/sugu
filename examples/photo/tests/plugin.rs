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

/// A plugin that arrives through a pipe tells when the app is running.
#[test]
#[cfg(unix)]
fn control_c_cancels_and_keeps_the_earlier_picture() {
    let dir = std::env::temp_dir().join(format!("photo-signal-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let photo = image::RgbaImage::from_pixel(64, 10_000, image::Rgba([96, 96, 96, 255]));
    photo
        .save_with_format(dir.join("in.png"), image::ImageFormat::Png)
        .unwrap();
    fs::write(dir.join("out.png"), "earlier").unwrap();
    let done = |program: &str, args: &[&str]| {
        let status = Command::new(program).current_dir(&dir).args(args).status();
        assert!(status.unwrap().success(), "{program}");
    };
    done("mkfifo", &["effect.sg"]);
    let app = Command::new(env!("CARGO_BIN_EXE_photo"))
        .current_dir(&dir)
        .args(["in.png", "out.png", "--plugin", "effect.sg", "700"])
        .args(["--interpret"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Opening the pipe waits until the app reads from it.
    let mut plugin = fs::File::options()
        .write(true)
        .open(dir.join("effect.sg"))
        .unwrap();
    done("kill", &["-INT", &app.id().to_string()]);
    std::io::Write::write_all(&mut plugin, include_bytes!("../bayer.sg")).unwrap();
    drop(plugin);
    let ended = app.wait_with_output().unwrap();
    assert_eq!(ended.status.code(), Some(130));
    assert_eq!(String::from_utf8_lossy(&ended.stderr), "cancelled\n");
    assert_eq!(fs::read(dir.join("out.png")).unwrap(), b"earlier");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    fs::remove_dir_all(dir).unwrap();
}

/// The picture follows each save. A mistake keeps the last good one.
#[test]
#[cfg(unix)]
fn watching_follows_each_save_until_control_c() {
    use std::io::{BufRead, BufReader};
    let dir = std::env::temp_dir().join(format!("photo-watch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    image::RgbaImage::from_pixel(1, 2, image::Rgba([96, 96, 96, 255]))
        .save(dir.join("in.png"))
        .unwrap();
    let save = |value: &str| {
        let source = format!(
            "fn apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int> {{ return {value} }}"
        );
        fs::write(dir.join("effect.sg"), source).unwrap();
    };
    save("[255, 255, 255, 255]");
    let mut app = Command::new(env!("CARGO_BIN_EXE_photo"))
        .current_dir(&dir)
        .args([
            "in.png",
            "out.png",
            "--plugin",
            "effect.sg",
            "700",
            "--watch",
        ])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(app.stderr.take().unwrap()).lines();
    let mut next = || lines.next().unwrap().unwrap();
    let pixels = || {
        image::open(dir.join("out.png"))
            .unwrap()
            .to_rgba8()
            .into_raw()
    };
    assert!(next().starts_with("watching"));
    assert_eq!(next(), "made out.png");
    assert_eq!(pixels(), [255; 8]);
    save("[0, 0, 0, 255]");
    assert_eq!(next(), "made out.png");
    assert_eq!(pixels(), [0, 0, 0, 255].repeat(2));
    save("[0, 0, 0");
    let error = next();
    assert!(error.starts_with("effect.sg:1:"), "{error}");
    assert_eq!(next(), "out.png stays as it was");
    assert_eq!(pixels(), [0, 0, 0, 255].repeat(2));
    fs::write(dir.join("effect.sg"), [0xff]).unwrap();
    let error = next();
    assert!(
        error.starts_with("effect.sg: ") && error.contains("UTF-8"),
        "{error}"
    );
    assert_eq!(next(), "out.png stays as it was");
    save("[255, 0, 0, 255]");
    assert_eq!(next(), "made out.png");
    assert_eq!(pixels(), [255, 0, 0, 255].repeat(2));
    let id = app.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-INT", &id])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(next(), "cancelled");
    assert_eq!(app.wait().unwrap().code(), Some(130));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    fs::remove_dir_all(dir).unwrap();
}
