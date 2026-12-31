//! Programs that read files, as a script with `--read` and as a native program. The
//! expected results come from `docs/alpha.md`.

use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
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

/// Writes each named file with the text after it. `+` in front of a name overwrites.
const WRITE: &str = r#"
import std::files
fn main(args: Array<String>) {
    let at = 1
    while at < Array#len(&args) {
        let name = args[at - 1]
        let done: Result<Nothing, files::WriteError> = Ok()
        if String#len(name) > 0 and String#slice(name, 0, 1) == "+" {
            done = files#overwrite(String#slice(name, 1, String#len(name)), args[at])
        } else {
            done = files#create(name, args[at])
        }
        match done {
            Ok => print("Ok")
            Err(reason) => print(why(reason))
        }
        at = at + 2
    }
}
fn why(reason: files::WriteError) -> String {
    match reason {
        Disallowed => return "Disallowed"
        Missing => return "Missing"
        AlreadyExists => return "AlreadyExists"
        NotAFile => return "NotAFile"
        TooLarge => return "TooLarge"
        Failed => return "Failed"
    }
}
"#;

/// A program beside the folder `in`, which it may use.
struct Program {
    dir: PathBuf,
    option: &'static str,
}

impl Program {
    fn new(name: &str) -> Self {
        Self::with(name, SHOW, "--read")
    }

    fn with(name: &str, source: &str, option: &'static str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("files-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("in/sub")).unwrap();
        fs::write(dir.join("a.sg"), source).unwrap();
        fs::write(dir.join("secret"), "secret").unwrap();
        let program = Program { dir, option };
        let built = program.sugu(&["build", "a.sg", "-o", "a"]);
        assert!(built.status.success(), "{}", text(&built.stderr));
        program
    }

    fn sugu(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&self.dir)
            .env("XDG_CACHE_HOME", self.dir.join(".caches"))
            .args(args)
            .output()
            .unwrap()
    }

    fn script(&self) -> Command {
        let mut script = Command::new(env!("CARGO_BIN_EXE_sugu"));
        script
            .current_dir(&self.dir)
            .args(["--interpret", self.option, "in", "./a.sg"]);
        script
    }

    fn native(&self) -> Command {
        let mut native = Command::new(self.dir.join("a"));
        native.current_dir(self.dir.join("in"));
        native
    }

    /// The interpreter, the native program and, if this build has it, the direct generator.
    fn lanes(&self) -> Vec<Command> {
        let mut lanes = vec![self.script(), self.native()];
        if cfg!(generator) {
            let mut direct = Command::new(env!("CARGO_BIN_EXE_sugu"));
            direct
                .current_dir(&self.dir)
                .args(["direct", self.option, "in", "./a.sg"]);
            lanes.push(direct);
        }
        lanes
    }

    /// What each prints for these names.
    fn read(&self, names: &[&str]) -> String {
        self.same(names, || ())
    }

    /// What each prints for these names and texts. `reset` puts the folder back before
    /// each.
    fn write(&self, pairs: &[(&str, &str)], reset: impl Fn()) -> Vec<String> {
        let args: Vec<&str> = pairs
            .iter()
            .flat_map(|(name, text)| [*name, *text])
            .collect();
        let printed = self.same(&args, reset);
        printed.lines().map(String::from).collect()
    }

    fn same(&self, args: &[&str], reset: impl Fn()) -> String {
        let mut printed = self.lanes().into_iter().map(|mut command| {
            reset();
            let output = command.args(args).output().unwrap();
            assert_eq!(text(&output.stderr), "", "{command:?}");
            assert!(output.status.success());
            text(&output.stdout)
        });
        let script = printed.next().unwrap();
        for (lane, other) in printed.enumerate() {
            assert!(
                script == other,
                "script: {script}lane {}: {other}",
                lane + 1
            );
        }
        script
    }

    /// Everything in the folder, also what is hidden.
    fn listed(&self) -> Vec<String> {
        let names = fs::read_dir(self.inside("")).unwrap();
        let mut names: Vec<String> = names
            .map(|n| n.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn inside(&self, name: &str) -> PathBuf {
        self.dir.join("in").join(name)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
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
    let secret = program.dir.join("secret");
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
    let outside = program.dir.join("outside");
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
        let mut lanes = program.lanes();
        let outputs = lanes.iter_mut();
        let outputs: Vec<_> = outputs
            .map(|command| command.args(&names).output().unwrap())
            .collect();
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
    let pipe = program.dir.join("pipe");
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
    symlink("in", program.dir.join("chosen")).unwrap();
    let output = program.sugu(&["--read", "chosen", "a.sg", "file"]);
    assert_eq!(text(&output.stdout), "4 file\n");
}

#[test]
fn create_never_changes_a_file_and_overwrite_replaces_it() {
    let program = Program::with("write", WRITE, "--write");
    let reset = || {
        for name in ["new", "fresh", "sub/deep"] {
            let _ = fs::remove_file(program.inside(name));
        }
        fs::write(program.inside("old"), "old").unwrap();
        fs::set_permissions(program.inside("old"), fs::Permissions::from_mode(0o640)).unwrap();
    };
    let long = "é\r\n".repeat(20_000);
    let done = program.write(
        &[
            ("new", &long),
            ("new", "again"),
            ("old", "again"),
            ("+old", "changed"),
            ("+fresh", ""),
            ("sub/deep", "deep"),
            ("none/deep", "deep"),
            ("+none/deep", "deep"),
            ("old/deep", "deep"),
            ("sub", ""),
            ("+sub", ""),
        ],
        reset,
    );
    let wanted = [
        "Ok",
        "AlreadyExists",
        "AlreadyExists",
        "Ok",
        "Ok",
        "Ok",
        "Missing",
        "Missing",
        "Missing",
        "AlreadyExists",
        "NotAFile",
    ];
    assert_eq!(done, wanted);
    let read = |name: &str| fs::read_to_string(program.inside(name)).unwrap();
    assert_eq!(read("new"), long);
    assert_eq!(
        [read("old"), read("fresh"), read("sub/deep")],
        ["changed", "", "deep"]
    );
    let mode = |name: &str| {
        fs::metadata(program.inside(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("old"), 0o640);
    assert_eq!(mode("new") & 0o600, 0o600);
    assert_eq!(program.listed(), ["fresh", "new", "old", "sub"]);
}

#[test]
fn a_write_never_leaves_the_folder_or_follows_a_link() {
    let program = Program::with("write-names", WRITE, "--write");
    let secret = program.dir.join("secret");
    symlink(&secret, program.inside("out")).unwrap();
    symlink("..", program.inside("up")).unwrap();
    symlink("nowhere", program.inside("broken")).unwrap();
    let before = program.listed();
    let absolute = secret.to_str().unwrap();
    let names = [
        "../secret",
        absolute,
        "sub/../file",
        "./file",
        "file/",
        "",
        "up/secret",
        "up/new",
    ];
    for name in names {
        let changed = format!("+{name}");
        let done = program.write(&[(name, "x"), (&changed, "x")], || ());
        assert_eq!(done, ["Disallowed", "Disallowed"], "{name}");
    }
    for name in ["out", "broken"] {
        let changed = format!("+{name}");
        let done = program.write(&[(name, "x"), (&changed, "x")], || ());
        assert_eq!(done, ["AlreadyExists", "Disallowed"], "{name}");
    }
    assert_eq!(fs::read_to_string(&secret).unwrap(), "secret");
    assert_eq!(program.listed(), before);
    assert!(!program.dir.join("new").exists() && !program.inside("nowhere").exists());
}

#[test]
fn swapping_a_folder_for_a_link_never_writes_outside() {
    let program = Program::with("write-swap", WRITE, "--write");
    let outside = program.dir.join("outside");
    fs::create_dir(&outside).unwrap();
    let (real, link) = (program.inside("real"), program.inside("link"));
    let place = program.inside("sub");
    symlink(&outside, &link).unwrap();
    let mut seen = Vec::new();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                fs::rename(&place, &real).unwrap();
                fs::rename(&link, &place).unwrap();
                fs::rename(&place, &link).unwrap();
                fs::rename(&real, &place).unwrap();
            }
        });
        let args = ["+sub/file", "text"].repeat(4_000);
        for lane in 0..program.lanes().len() {
            let mut counts = std::collections::BTreeMap::new();
            // A slow machine can miss one of the moments for a while.
            for _ in 0..25 {
                let mut command = program.lanes().swap_remove(lane);
                let printed = text(&command.args(&args).output().unwrap().stdout);
                for line in printed.lines() {
                    *counts.entry(line.to_owned()).or_insert(0) += 1;
                }
                if counts.contains_key("Ok") && counts.contains_key("Disallowed") {
                    break;
                }
            }
            seen.push(counts);
        }
        done.store(true, Ordering::Relaxed);
    });
    for counts in seen {
        for wanted in ["Ok", "Disallowed"] {
            assert!(counts.contains_key(wanted), "no {wanted}: {counts:?}");
        }
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn a_reader_sees_whole_texts_also_when_the_writer_is_killed() {
    let source = r#"
import std::files
fn main() {
    let texts = ["a", "b"]
    for i in 0..18 {
        texts[0] = texts[0] + texts[0]
        texts[1] = texts[1] + texts[1]
    }
    let at = 0
    while true {
        match files#overwrite("file", texts[at]) {
            Ok => at = 1 - at
            Err(reason) => return
        }
    }
}
"#;
    let program = Program::with("whole", source, "--write");
    let file = program.inside("file");
    for mut command in program.lanes() {
        fs::write(&file, "a".repeat(1 << 18)).unwrap();
        let mut writer = command.stdout(Stdio::null()).spawn().unwrap();
        let mut seen = [0; 2];
        while seen.iter().min() < Some(&300) {
            assert_eq!(
                writer.try_wait().unwrap(),
                None,
                "the writer stopped by itself"
            );
            let found = fs::read(&file).unwrap();
            assert_eq!(found.len(), 1 << 18);
            assert!(found.iter().all(|byte| *byte == found[0]));
            seen[usize::from(found[0] == b'b')] += 1;
        }
        // Stopped by force, somewhere in between.
        writer.kill().unwrap();
        writer.wait().unwrap();
        let found = fs::read(&file).unwrap();
        assert!(found.len() == 1 << 18 && found.iter().all(|byte| *byte == found[0]));
        for name in program.listed() {
            let hidden = name.starts_with(".sugu-");
            assert!(hidden || ["file", "sub"].contains(&name.as_str()), "{name}");
        }
    }
}

#[test]
fn a_write_that_fails_changes_nothing_and_leaves_nothing() {
    let program = Program::with("fails", WRITE, "--write");
    let old = program.inside("old");
    fs::write(&old, "old").unwrap();
    // Nobody reads from the pipe, and nobody listens on the socket's name.
    let made = Command::new("mkfifo").arg(program.inside("pipe")).status();
    assert!(made.unwrap().success());
    let _socket = UnixListener::bind(program.inside("s")).unwrap();
    let done = program.write(&[("+pipe", "x"), ("+s", "x"), ("pipe", "x")], || ());
    assert_eq!(done, ["NotAFile", "NotAFile", "AlreadyExists"]);

    // A limit for files acts like a full disk once its signal is ignored.
    let long = "x".repeat(100_000);
    for command in program.lanes() {
        let mut limited = Command::new("sh");
        limited
            .args(["-c", "trap '' XFSZ; ulimit -f 8; exec \"$@\"", "sh"])
            .arg(command.get_program())
            .args(command.get_args())
            .current_dir(command.get_current_dir().unwrap())
            .args(["+old", &long, "new", &long]);
        let output = limited.output().unwrap();
        assert_eq!(text(&output.stdout), "Failed\nFailed\n");
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    }
    let names = ["old", "pipe", "s", "sub"];
    assert_eq!(program.listed(), names);

    fs::set_permissions(&old, fs::Permissions::from_mode(0o1640)).unwrap();
    if fs::metadata(&old).unwrap().mode() & 0o1000 != 0 {
        assert_eq!(program.write(&[("+old", "x")], || ()), ["Failed"]);
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    }

    // The administrator may write everywhere.
    fs::set_permissions(&old, fs::Permissions::from_mode(0o444)).unwrap();
    if File::options().write(true).open(&old).is_err() {
        assert_eq!(program.write(&[("+old", "x")], || ()), ["Failed"]);
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
        let folder = program.inside("sub");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(
            program.write(&[("sub/a", "x"), ("+sub/a", "x")], || ()),
            ["Failed", "Failed"]
        );
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(program.listed(), names);
}

#[test]
fn reading_and_writing_are_allowed_apart() {
    let source = r#"
import std::files
fn main(args: Array<String>) {
    match files#read("from") {
        Ok(text) => match files#overwrite("to", text + "!") {
            Ok => print("copied")
            Err(reason) => print("not written")
        }
        Err(reason) => print("not read")
    }
}
"#;
    let program = Program::with("apart", source, "--write");
    fs::write(program.inside("from"), "text").unwrap();
    for (options, status, wanted) in [
        (&["--write", "in"][..], 2, "`--read FOLDER`"),
        (&["--read", "in"], 2, "`--write FOLDER`"),
        (&["--read", "in", "--write", "in/sub"], 0, "copied"),
        (&["run", "--write", "in/sub", "--read", "in"], 0, "copied"),
        (&["--read", "in", "--write", "in"], 0, "copied"),
        (
            &["--write", "in", "--write", "in"],
            2,
            "`--write` is given more than once",
        ),
        (
            &["--read", "in", "--write", "none"],
            2,
            "cannot write in `none`",
        ),
        (&["--read", "in", "--write"], 2, "`--write` needs a FOLDER"),
    ] {
        let mut args = options.to_vec();
        if options.last() != Some(&"--write") {
            args.push("a.sg");
        }
        let output = program.sugu(&args);
        let shown = text(&output.stdout) + &text(&output.stderr);
        assert_eq!(output.status.code(), Some(status), "{args:?}: {shown}");
        assert!(shown.contains(wanted), "{args:?}: {shown}");
    }
    assert_eq!(
        fs::read_to_string(program.inside("sub/to")).unwrap(),
        "text!"
    );
    assert_eq!(fs::read_to_string(program.inside("to")).unwrap(), "text!");
}

#[test]
fn overwrite_keeps_who_may_use_the_file() {
    let program = Program::with("access", WRITE, "--write");
    let file = program.inside("old");
    let groups = Command::new("id").arg("-G").output().unwrap().stdout;
    let own = fs::metadata(program.inside("")).unwrap().gid();
    let mut groups = text(&groups)
        .split_whitespace()
        .map(|id| id.parse().unwrap())
        .collect::<Vec<u32>>();
    groups.retain(|group| *group != own);
    // Some machines give a user only one group, and some disks have no access lists.
    let group = groups.last().copied().unwrap_or(own);
    let reset = || {
        fs::write(&file, "old").unwrap();
        std::os::unix::fs::chown(&file, None, Some(group)).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    };
    for listed in [false, true] {
        reset();
        if listed && !allow_one_more(&file) {
            continue;
        }
        let access = |file| {
            let about = fs::metadata(file).unwrap();
            (about.uid(), about.gid(), about.mode(), list(file))
        };
        let before = access(&file);
        assert_eq!(!before.3.is_empty(), listed);
        for mut command in program.lanes() {
            let output = command.args(["+old", "new"]).output().unwrap();
            assert_eq!(text(&output.stdout), "Ok\n");
            assert_eq!(access(&file), before);
            assert_eq!(fs::read_to_string(&file).unwrap(), "new");
            fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&file)
                .unwrap();
        }
    }
}

/// Lets one more user read the file. Gives false on a disk without access lists.
#[cfg(target_os = "macos")]
fn allow_one_more(file: &Path) -> bool {
    let done = Command::new("/bin/chmod")
        .args(["+a", "nobody allow read"])
        .arg(file)
        .status();
    done.unwrap().success()
}

#[cfg(target_os = "macos")]
fn list(file: &Path) -> Vec<u8> {
    let shown = Command::new("/bin/ls")
        .arg("-le")
        .arg(file)
        .output()
        .unwrap()
        .stdout;
    let first = shown.iter().position(|byte| *byte == b'\n').unwrap();
    shown[first + 1..].to_vec()
}

#[cfg(not(target_os = "macos"))]
const LIST: &std::ffi::CStr = c"system.posix_acl_access";

#[cfg(not(target_os = "macos"))]
fn allow_one_more(file: &Path) -> bool {
    unsafe extern "C" {
        fn setxattr(
            path: *const i8,
            name: *const i8,
            from: *const u8,
            size: usize,
            flags: i32,
        ) -> i32;
    }
    let mut bytes = 2_u32.to_le_bytes().to_vec();
    // The owner, one user, the group, the most that both can get, and everyone else.
    for (kind, may, id) in [
        (1_u16, 6_u16, !0),
        (2, 4, 12_345),
        (4, 0, !0),
        (16, 4, !0),
        (32, 0, !0_u32),
    ] {
        bytes.extend(kind.to_le_bytes());
        bytes.extend(may.to_le_bytes());
        bytes.extend(id.to_le_bytes());
    }
    let path = std::ffi::CString::new(file.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: both names end with a zero byte, and the size is that of the bytes.
    unsafe {
        setxattr(
            path.as_ptr().cast(),
            LIST.as_ptr().cast(),
            bytes.as_ptr(),
            bytes.len(),
            0,
        ) == 0
    }
}

#[cfg(not(target_os = "macos"))]
fn list(file: &Path) -> Vec<u8> {
    unsafe extern "C" {
        fn getxattr(path: *const i8, name: *const i8, to: *mut u8, size: usize) -> isize;
    }
    let path = std::ffi::CString::new(file.as_os_str().as_encoded_bytes()).unwrap();
    let mut bytes = vec![0; 1000];
    // SAFETY: as above, and at most 1,000 bytes are written.
    let size = unsafe {
        getxattr(
            path.as_ptr().cast(),
            LIST.as_ptr().cast(),
            bytes.as_mut_ptr(),
            1000,
        )
    };
    bytes.truncate(size.max(0) as usize);
    bytes
}

#[test]
fn no_script_writes_into_the_cache_that_sugu_runs() {
    let program = Program::new("cache");
    let cache = program.dir.join("caches/sugu");
    let planted = |folder: &Path| -> Vec<_> {
        let files = fs::read_dir(folder).unwrap().flatten();
        let files = files.filter(|entry| entry.path().is_file());
        files.map(|entry| entry.file_name()).collect()
    };
    let run = |write: &str, name: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&program.dir)
            .env("XDG_CACHE_HOME", program.dir.join("caches"))
            .env("HOME", program.dir.join("home"))
            .args(["--write", write, "put.sg", name])
            .output()
            .unwrap();
        text(&output.stdout) + &text(&output.stderr)
    };
    fs::write(
        program.dir.join("put.sg"),
        r#"
import std::files
fn main(args: Array<String>) {
    match files#create(args[0], "planted") {
        Ok => print("written")
        Err(reason) => match reason {
            Disallowed => print("closed")
            else => print("another reason")
        }
    }
}
"#,
    )
    .unwrap();
    fs::create_dir_all(cache.join("objects-2/deeper")).unwrap();
    fs::create_dir_all(cache.join("builds/sugu-1")).unwrap();
    symlink(program.dir.join("caches"), program.dir.join("link")).unwrap();
    for (write, name) in [
        (".", "caches/sugu/x"),
        (".", "caches/sugu/objects-2/x"),
        (".", "caches/sugu/objects-2/deeper/x"),
        (".", "caches/sugu/builds/sugu-1/x"),
        ("caches", "sugu/objects-2/x"),
        ("caches/sugu", "x"),
        ("caches/sugu", "objects-2/x"),
        ("caches/sugu/objects-2", "x"),
        ("caches/sugu/objects-2/deeper", "x"),
        ("link", "sugu/x"),
        ("link/sugu/objects-2", "x"),
    ] {
        assert_eq!(run(write, name), "closed\n", "{write} {name}");
    }
    for folder in ["", "objects-2", "objects-2/deeper"] {
        assert!(planted(&cache.join(folder)).is_empty(), "{folder}");
    }
    // Such a folder belongs to a build that has no safe cache.
    let build = format!("sugu-{}", "0123456789abcdef".repeat(2));
    fs::create_dir(program.dir.join(&build)).unwrap();
    assert_eq!(run(".", &format!("{build}/x")), "closed\n");
    assert_eq!(run(&build, "x"), "closed\n");
    assert_eq!(run(".", &format!("{}/x", build.to_uppercase())), "closed\n");
    // The default place stays closed even if this start keeps its cache elsewhere.
    let default = match cfg!(target_os = "macos") {
        true => "home/Library/Caches",
        false => "home/.cache",
    };
    let below = format!("{default}/sugu/objects-2");
    fs::create_dir_all(program.dir.join(&below)).unwrap();
    assert_eq!(run(".", &format!("{below}/x")), "closed\n");
    assert_eq!(run(&below, "x"), "closed\n");
    assert_eq!(run(".", &format!("{default}/x")), "written\n");
    // Everything beside it stays open.
    assert_eq!(run(".", "caches/x"), "written\n");
    assert_eq!(run("caches", "y"), "written\n");
}

#[test]
fn reading_works_below_a_folder_that_is_closed() {
    let program = Program::new("below");
    let inner = program.dir.join("closed/inner");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("file"), "text").unwrap();
    fs::write(
        inner.join("show.sg"),
        "import std::files\nfn main() {\nmatch files#read(\"file\") {\n\
         Ok(text) => print(text)\nErr(reason) => print(\"no\")\n}\n}\n",
    )
    .unwrap();
    let script = "chmod 000 .. && \"$0\" --read . show.sg; chmod 700 ..";
    let output = Command::new("sh")
        .args(["-c", script, env!("CARGO_BIN_EXE_sugu")])
        .current_dir(&inner)
        .output()
        .unwrap();
    assert_eq!(text(&output.stdout), "text\n", "{output:?}");
}

/// Lists each folder it is given, with one line for each.
const FOLDERS: &str = r#"
import std::files
fn main(args: Array<String>) {
    for name in &args {
        match files#list(name) {
            Ok(entries) => {
                let line = String#fromInt(Array#len(&entries))
                for entry in &entries {
                    line += " " + show(entry.kind) + entry.name
                }
                print(line)
            }
            Err(reason) => match reason {
                Disallowed => print("Disallowed")
                Missing => print("Missing")
                NotAFolder => print("NotAFolder")
                BadName => print("BadName")
                Failed => print("Failed")
            }
        }
    }
}
fn show(kind: files::Kind) -> String {
    match kind {
        File => return "file:"
        Folder => return "folder:"
        Link => return "link:"
        Other => return "other:"
    }
}
"#;

#[test]
fn a_folder_shows_everything_in_it_and_nothing_below_a_link() {
    let program = Program::with("list", FOLDERS, "--read");
    for name in ["Z", "a.txt", ".hidden", "é", "a b", "new\nline"] {
        fs::write(program.inside(name), "").unwrap();
    }
    fs::create_dir(program.inside("sub/deep")).unwrap();
    fs::create_dir(program.inside("empty")).unwrap();
    symlink("sub", program.inside("inner")).unwrap();
    symlink("..", program.inside("out")).unwrap();
    symlink("nowhere", program.inside("broken")).unwrap();
    symlink("/etc", program.inside("sub/etc")).unwrap();
    let _socket = UnixListener::bind(program.inside("s")).unwrap();
    let names = [
        ".",
        "sub",
        "sub/deep",
        "empty", // folders
        "a.txt",
        "s",
        "nothing",
        "a.txt/x",
        "sub/none/x", // no folders
        "inner",
        "out",
        "broken",
        "inner/deep",
        "sub/etc", // links
        "",
        "/",
        "./sub",
        "sub/",
        "sub/.",
        "..",
        "sub/..",
        "sub//deep",
        "/etc",
        "./",
        "a\0b",
    ];
    let names: Vec<_> = names
        .into_iter()
        .filter(|name| !name.contains('\0'))
        .collect();
    assert_eq!(
        program.read(&names),
        "12 file:.hidden file:Z file:a b file:a.txt link:broken folder:empty link:inner \
         file:new\nline link:out other:s folder:sub file:é\n"
            .to_string()
            + "2 folder:deep link:etc\n0\n0\nNotAFolder\nNotAFolder\nMissing\nMissing\nMissing\n"
            + &"Disallowed\n".repeat(5 + 10)
    );
}

#[test]
fn a_walk_shows_the_whole_tree_and_never_leaves_it() {
    let source = r#"
import std::files
fn main(args: Array<String>) {
    for folder in &args {
        match files#walk(folder, skip: &["skipped", "file", "inner"]) {
            Ok(all) => {
                let line = ""
                for found in &all {
                    let ends = ", "
                    if found.kind == files::Kind#Folder { ends = "/, " }
                    if found.kind == files::Kind#Link { ends = "@, " }
                    line += found.name + ends
                }
                print(line)
            }
            Err(e) => {
                let why = "another reason"
                if e.reason == files::ListError#Failed { why = "closed" }
                if e.reason == files::ListError#Disallowed { why = "disallowed" }
                print(e.folder, why)
            }
        }
    }
}
"#;
    let program = Program::with("walk", source, "--read");
    for folder in ["sub/deep/er", "sub/skipped/more", "skipped", "empty"] {
        fs::create_dir_all(program.inside(folder)).unwrap();
    }
    for file in [
        "file",
        "sub/a",
        "sub/deep/er/z",
        "sub/deep/file",
        "sub/skipped/x",
        "skipped/y",
    ] {
        fs::write(program.inside(file), "").unwrap();
    }
    symlink("sub", program.inside("inner")).unwrap();
    symlink("..", program.inside("sub/out")).unwrap();
    let sub = "sub/a, sub/deep/, sub/deep/er/, sub/deep/er/z, sub/deep/file, sub/out@, ";
    assert_eq!(
        program.read(&[".", "sub", "skipped", "empty", "inner", "sub/out", ".."]),
        format!(
            "empty/, file, inner@, sub/, {sub}\n{sub}\nskipped/y, \n\n\
             inner disallowed\nsub/out disallowed\n.. disallowed\n"
        )
    );
    // One closed folder below ends it, and has a name.
    let closed = program.inside("sub/deep/er");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let allowed = fs::read_dir(&closed).is_ok();
    let printed = program.read(&["sub"]);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    if !allowed {
        assert_eq!(printed, "sub/deep/er closed\n");
    }
}

#[test]
fn a_folder_with_a_name_that_sugu_cannot_say_is_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let program = Program::with("badname", FOLDERS, "--read");
    let bad = std::ffi::OsStr::from_bytes(b"sub/caf\xe9");
    // Apple's file system refuses such a name itself.
    if fs::write(program.dir.join("in").join(bad), "").is_ok() {
        assert_eq!(program.read(&["sub", "."]), "BadName\n1 folder:sub\n");
    }
}

#[test]
fn a_folder_that_this_user_cannot_look_into_fails() {
    let program = Program::with("closed", FOLDERS, "--read");
    let sub = program.inside("sub");
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
    // The administrator can look into everything.
    let allowed = fs::read_dir(&sub).is_ok();
    let printed = program.read(&["sub"]);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(printed, if allowed { "0\n" } else { "Failed\n" });
}

#[test]
fn large_folders_keep_their_order_and_no_descriptor_stays_open() {
    let source = r#"
import std::files
fn main() {
    let total = 0
    for i in 0..60 {
        match files#list("sub") {
            Ok(entries) => {
                total += Array#len(&entries)
                for at in 1..Array#len(&entries) {
                    if entries[at].name <= entries[at - 1].name { print("wrong", at) }
                }
            }
            Err(reason) => print("failed", i)
        }
        match files#list("nothing") {
            Ok(entries) => print("there")
            Err(reason) => {}
        }
    }
    print(total)
}
"#;
    let program = Program::with("many", source, "--read");
    for i in 0..1500 {
        fs::write(program.inside(&format!("sub/{}", i * 7919 % 1500)), "").unwrap();
    }
    for command in program.lanes() {
        let mut limited = Command::new("sh");
        limited
            .args(["-c", "ulimit -n 20; exec \"$@\"", "sh"])
            .arg(command.get_program())
            .args(command.get_args())
            .current_dir(command.get_current_dir().unwrap());
        let output = limited.output().unwrap();
        assert_eq!(text(&output.stdout), "90000\n", "{command:?} {output:?}");
    }
}

#[test]
fn a_preview_needs_no_folder_to_write_in() {
    let source = r#"
import std::files
fn main(args: Array<String>) -> Result<Nothing, String> {
    let text = try files#read("old") else Err("cannot read")
    print("would change", text)
    if Array#len(&args) > 0 {
        match files#create("new", text) {
            Ok => print("made")
            Err(reason) => print(why(reason))
        }
        try files#overwrite("old", "new") else reason => Err(why(reason))
        print("changed")
    }
    return Ok()
}
fn why(reason: files::WriteError) -> String {
    match reason {
        Disallowed => return "not allowed"
        else => return "other"
    }
}
"#;
    let program = Program::with("preview", source, "--write");
    let old = program.inside("old");
    fs::write(&old, "text").unwrap();
    let run = |lane: &str, options: &[&str], args: &[&str]| {
        let mut all = vec![lane];
        all.extend(options);
        all.push("a.sg");
        all.extend(args);
        let output = program.sugu(&all);
        (
            output.status.code(),
            text(&output.stdout),
            text(&output.stderr),
        )
    };
    let mut lanes = vec!["--interpret", "run"];
    if cfg!(generator) {
        lanes.push("direct");
    }
    for lane in lanes {
        let preview = ["--read", "in", "--no-write"];
        let (status, out, err) = run(lane, &preview, &[]);
        assert_eq!(
            (status, out.as_str(), err.as_str()),
            (Some(0), "would change text\n", "")
        );
        // It really cannot write, whatever the script tries.
        let (status, out, err) = run(lane, &preview, &["apply"]);
        assert_eq!(status, Some(1));
        assert_eq!(
            (out.as_str(), err.as_str()),
            ("would change text\nnot allowed\n", "not allowed\n")
        );
        assert_eq!(program.listed(), ["old", "sub"]);
        assert_eq!(fs::read_to_string(&old).unwrap(), "text");
        // Without any word about writing, it still doesn't start.
        let (status, out, err) = run(lane, &["--read", "in"], &[]);
        assert_eq!((status, out.as_str()), (Some(2), ""));
        assert!(err.contains("put `--no-write`"), "{err}");
        let (status, _, err) = run(lane, &["--read", "in", "--write", "in", "--no-write"], &[]);
        assert_eq!(status, Some(2));
        assert!(err.contains("don't go together"), "{err}");
    }
}
