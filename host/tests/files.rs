//! Programs that read files, as a script with `--read` and as a native program. The
//! expected results come from `docs/alpha.md`.

use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

/// Prints the text of each named file, or why there is none.
const SHOW: &str = r#"
import std::files
fn main(names: Array<String>) {
    for name in &names {
        match files#read(name) {
            Ok(text) => print(String#len(text), text)
            Err(reason) => print(why(reason))
        }
    }
}
fn why(reason: files::ReadError) -> String {
    match reason {
        Disallowed => return "Disallowed"
        Missing => return "Missing"
        NotAFile => return "NotAFile"
        TooLarge => return "TooLarge"
        NotText => return "NotText"
        Failed => return "Failed"
    }
}
"#;

/// A program beside the folder `in`, which it may read.
struct Program(PathBuf);

impl Program {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("files-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("in/sub")).unwrap();
        fs::write(dir.join("a.sg"), SHOW).unwrap();
        fs::write(dir.join("secret"), "secret").unwrap();
        let program = Program(dir);
        let built = program.sugu(&["build", "a.sg", "-o", "a"]);
        assert!(built.status.success(), "{}", text(&built.stderr));
        program
    }

    fn sugu(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&self.0)
            .env("XDG_CACHE_HOME", self.0.join(".caches"))
            .args(args)
            .output()
            .unwrap()
    }

    fn script(&self) -> Command {
        let mut script = Command::new(env!("CARGO_BIN_EXE_sugu"));
        script.current_dir(&self.0).args(["--read", "in", "./a.sg"]);
        script
    }

    fn native(&self) -> Command {
        let mut native = Command::new(self.0.join("a"));
        native.current_dir(self.0.join("in"));
        native
    }

    /// What both print for these names.
    fn read(&self, names: &[&str]) -> String {
        let [script, native] = [self.script(), self.native()].map(|mut command| {
            let output = command.args(names).output().unwrap();
            assert_eq!(text(&output.stderr), "");
            assert!(output.status.success());
            text(&output.stdout)
        });
        assert!(script == native, "script: {script}native: {native}");
        script
    }

    fn inside(&self, name: &str) -> PathBuf {
        self.0.join("in").join(name)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_file_gives_exactly_its_text() {
    let program = Program::new("text");
    fs::write(program.inside("empty"), "").unwrap();
    fs::write(program.inside("ends"), "a\r\n\0é\n").unwrap();
    fs::write(program.inside("sub/…"), "deep").unwrap();
    for (name, bytes) in [("cut", b"ab\xe2\x82"), ("latin", b"a\xe9bc")] {
        fs::write(program.inside(name), bytes).unwrap();
    }
    assert_eq!(
        program.read(&["empty", "ends", "sub/…", "cut", "latin"]),
        "0 \n7 a\r\n\0é\n\n4 deep\nNotText\nNotText\n"
    );
}

#[test]
fn a_name_never_leads_out_of_the_folder() {
    let program = Program::new("names");
    let secret = program.0.join("secret");
    fs::write(program.inside("file"), "file").unwrap();
    symlink(&secret, program.inside("out")).unwrap();
    symlink("file", program.inside("within")).unwrap();
    symlink("..", program.inside("up")).unwrap();
    symlink("sub", program.inside("folder")).unwrap();
    symlink("nowhere", program.inside("broken")).unwrap();
    let disallowed = [
        secret.to_str().unwrap(),
        "../secret",
        "sub/../file",
        "./file",
        "file/",
        "sub//file",
        "",
        "/",
        "..",
        "out",
        "within",
        "up/secret",
        "folder/file",
        "broken",
    ];
    assert_eq!(
        program.read(&disallowed),
        "Disallowed\n".repeat(disallowed.len())
    );
    let long = "x".repeat(300);
    let deep = format!("{long}/file");
    assert_eq!(program.read(&[&long, &deep]), "Disallowed\n".repeat(2));
    let longest = "x".repeat(255);
    let missing = [
        "none",
        "none/file",
        "file/below",
        "..file",
        "FILE ",
        &longest,
    ];
    assert_eq!(program.read(&missing), "Missing\n".repeat(missing.len()));
}

#[test]
fn only_regular_files_of_a_limited_size_are_read() {
    let program = Program::new("kinds");
    // Nobody writes to the pipe, so reading it would wait forever.
    let made = Command::new("mkfifo").arg(program.inside("pipe")).status();
    assert!(made.unwrap().success());
    let _socket = UnixListener::bind(program.inside("s")).unwrap();
    assert_eq!(program.read(&["sub", "pipe", "s"]), "NotAFile\n".repeat(3));

    // Without content on disk. The size comes before the check for UTF-8.
    let large = File::create(program.inside("large")).unwrap();
    large.set_len((64 << 20) + 1).unwrap();
    assert_eq!(program.read(&["large"]), "TooLarge\n");

    let closed = program.inside("closed");
    fs::write(&closed, "closed").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    // The administrator may read everything.
    if File::open(&closed).is_err() {
        assert_eq!(program.read(&["closed"]), "Failed\n");
    }
}

#[test]
fn swapping_a_folder_for_a_link_never_shows_what_is_outside() {
    let program = Program::new("swap");
    let outside = program.0.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("file"), "secret").unwrap();
    fs::write(program.inside("sub/file"), "public").unwrap();
    let (real, link) = (program.inside("real"), program.inside("link"));
    let place = program.inside("sub");
    symlink(&outside, &link).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // The name `sub` is a folder, nothing or a link, thousands of times a second.
            while !done.load(Ordering::Relaxed) {
                fs::rename(&place, &real).unwrap();
                fs::rename(&link, &place).unwrap();
                fs::rename(&place, &link).unwrap();
                fs::rename(&real, &place).unwrap();
            }
        });
        let names = vec!["sub/file"; 20_000];
        let outputs = [program.script(), program.native()]
            .map(|mut command| command.args(&names).output().unwrap());
        done.store(true, Ordering::Relaxed);
        for output in outputs {
            let printed = text(&output.stdout);
            assert_eq!(printed.lines().count(), names.len());
            for (line, wanted) in [
                ("6 public", true),
                ("Disallowed", true),
                ("6 secret", false),
            ] {
                let seen = printed.lines().any(|found| found == line);
                assert_eq!(seen, wanted, "{line}");
            }
        }
    });
}

#[test]
fn a_script_needs_permission_and_a_native_program_its_own_folder() {
    let program = Program::new("permission");
    fs::write(program.inside("file"), "file").unwrap();
    let refused = program.sugu(&["a.sg", "file"]);
    assert_eq!(refused.status.code(), Some(2));
    assert_eq!(text(&refused.stdout), "");
    let how = "put `--read FOLDER` before its path\n";
    assert!(text(&refused.stderr).ends_with(how));

    for (args, status, stdout) in [
        (&["run", "--read", "in", "a.sg", "file"][..], 0, "4 file\n"),
        // After the path, everything belongs to the program.
        (&["--read", "in", "a.sg", "--read"], 0, "Missing\n"),
        (&["--read", "none", "a.sg", "file"], 2, ""),
        (&["--read", "secret", "a.sg", "file"], 2, ""),
        (&["--read", "in", "--read", "in", "a.sg"], 2, ""),
        (&["--read"], 2, ""),
        (&["--read", "in"], 2, ""),
    ] {
        let output = program.sugu(args);
        let found = (output.status.code(), text(&output.stdout));
        assert_eq!(found, (Some(status), stdout.into()), "{args:?}");
    }
    // A pipe that nobody writes to is no folder, and nothing waits for it.
    let pipe = program.0.join("pipe");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let output = program.sugu(&["--read", "pipe", "a.sg", "file"]);
    assert_eq!(output.status.code(), Some(2));
    // The way to the folder may lead through a link, because the caller chose it.
    symlink("in", program.0.join("chosen")).unwrap();
    let output = program.sugu(&["--read", "chosen", "a.sg", "file"]);
    assert_eq!(text(&output.stdout), "4 file\n");
}
