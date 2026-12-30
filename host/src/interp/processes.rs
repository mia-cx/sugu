//! Starts the programs that whoever starts a script has allowed. The same rules as
//! `process.c`.
use std::collections::BTreeMap;
use std::ffi::{CString, OsStr, c_char, c_int, c_short};
use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::input;
use super::programs::{LARGEST_OUTPUT, MOST_ARGUMENTS, Ran, RunError};

/// Names that a script may use, each for one program that was found before it started.
#[derive(Default)]
pub struct Programs(BTreeMap<String, PathBuf>);

impl Programs {
    /// Allows a program by its full path.
    pub fn allow(&mut self, name: &str, path: PathBuf) {
        self.0.insert(name.into(), path);
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// The names and full paths.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Path)> {
        self.0.iter().map(|(name, path)| (&**name, &**path))
    }

    /// Runs a program to its end, in the current folder, with this environment and an
    /// empty input.
    pub fn run(&self, name: &str, args: &[&str]) -> Result<Ran, RunError> {
        if args.iter().any(|arg| arg.contains('\0')) {
            return Err(RunError::BadArgument);
        }
        let path = self.0.get(name).ok_or(RunError::NotAllowed)?;
        if args.iter().map(|arg| arg.len() + 1).sum::<usize>() > MOST_ARGUMENTS {
            return Err(RunError::Failed);
        }
        let mut child = Command::new(path)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| RunError::Failed)?;
        let out = child.stdout.take().expect("asked for a pipe");
        let err = child.stderr.take().expect("asked for a pipe");
        let read = read_both(out, err);
        if read.is_err() {
            // Both pipes are closed. Nothing waits for what the program itself started.
            let _ = child.kill();
        }
        let ended = child.wait().map_err(|_| RunError::Failed)?;
        let [stdout, stderr] = read?.map(input::text);
        let status = ended.code().unwrap_or_else(|| -ended.signal().unwrap_or(0));
        Ok(Ran {
            status,
            stdout,
            stderr,
        })
    }
}

/// Looks a name up as a shell would, but only in folders with a full path.
pub fn find(name: &str, path: &OsStr) -> Option<PathBuf> {
    let folders = path.as_bytes().split(|byte| *byte == b':');
    let folders = folders.filter(|folder| folder.starts_with(b"/"));
    folders
        .map(|folder| Path::new(OsStr::from_bytes(folder)).join(name))
        .find(|path| runs(path))
}

/// Whether this is a file that this user may execute.
pub fn runs(path: &Path) -> bool {
    const EXECUTE: c_int = 1; // X_OK
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the name ends with a zero byte and lives through the call.
    path.is_file() && unsafe { access(name.as_ptr(), EXECUTE) } == 0
}

/// Whether a file lies in this folder, however the way to it is written. Two names of one
/// folder have the same number.
pub fn lies_in(file: &Path, folder: &Path) -> bool {
    let number = |path: &Path| path.metadata().map(|about| (about.dev(), about.ino()));
    let (Ok(file), Ok(folder)) = (file.canonicalize(), number(folder)) else {
        return false;
    };
    let mut above = file.ancestors().skip(1);
    above.any(|path| number(path).is_ok_and(|number| number == folder))
}

/// Without this, the system forgets the status of a program if whoever started us ignored
/// the signal for it. Then one that ran would look as if it hadn't.
pub fn remember_endings() {
    const CHILD: c_int = if cfg!(target_os = "macos") { 20 } else { 17 }; // SIGCHLD
    // SAFETY: this only sets the default, which has no handler.
    unsafe { signal(CHILD, 0) };
}

#[repr(C)]
struct Waiting {
    file: RawFd,
    events: c_short,
    ready: c_short,
}

const READABLE: c_short = 1; // POLLIN, the same on Linux and macOS

// The number of entries is an `unsigned long` on Linux and an `unsigned int` on macOS.
#[cfg(target_os = "macos")]
type Count = std::ffi::c_uint;
#[cfg(not(target_os = "macos"))]
type Count = std::ffi::c_ulong;

unsafe extern "C" {
    fn poll(files: *mut Waiting, count: Count, milliseconds: c_int) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn signal(number: c_int, handler: usize) -> usize;
}

/// Reads until both are closed. Whichever has something is read, so a program that fills
/// one of them never waits for the other.
fn read_both(out: impl Read + AsRawFd, err: impl Read + AsRawFd) -> Result<[Vec<u8>; 2], RunError> {
    let mut texts = [Vec::new(), Vec::new()];
    let mut waiting = [out.as_raw_fd(), err.as_raw_fd()].map(|file| Waiting {
        file,
        events: READABLE,
        ready: 0,
    });
    let mut pipes: [Box<dyn Read + '_>; 2] = [Box::new(out), Box::new(err)];
    let mut part = vec![0; 1 << 16];
    // A negative number takes a pipe out.
    while waiting.iter().any(|pipe| pipe.file >= 0) {
        // SAFETY: both entries live through the call, and the open ones name open files.
        if unsafe { poll(waiting.as_mut_ptr(), 2, -1) } < 0 {
            match std::io::Error::last_os_error().kind() {
                std::io::ErrorKind::Interrupted => continue,
                _ => return Err(RunError::Failed),
            }
        }
        for i in 0..2 {
            if waiting[i].file < 0 || waiting[i].ready == 0 {
                continue;
            }
            let got = match pipes[i].read(&mut part) {
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(RunError::Failed),
                Ok(got) => got,
            };
            if got == 0 {
                waiting[i].file = -1;
            }
            if texts[0].len() + texts[1].len() + got > LARGEST_OUTPUT {
                return Err(RunError::TooLarge);
            }
            texts[i].extend_from_slice(&part[..got]);
        }
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn shell(script: &str) -> Result<Ran, RunError> {
        let mut programs = Programs::default();
        programs.allow("sh", "/bin/sh".into());
        programs.run("sh", &["-c", script, "sh", "a b", "", "*"])
    }

    fn ran(status: i32, stdout: &str, stderr: &str) -> Result<Ran, RunError> {
        Ok(Ran {
            status,
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    }

    #[test]
    fn a_program_gets_its_arguments_and_gives_both_outputs() {
        let each = r#"for a in "$@"; do echo "<$a>"; done; echo no >&2; exit 3"#;
        assert_eq!(shell(each), ran(3, "<a b>\n<>\n<*>\n", "no\n"));
        assert_eq!(shell("cat; echo end"), ran(0, "end\n", ""));
        assert_eq!(
            shell(r"printf 'a\377b\303'"),
            ran(0, "a\u{fffd}b\u{fffd}", "")
        );
        assert_eq!(shell("kill -9 $$"), ran(-9, "", ""));
    }

    #[test]
    fn full_pipes_never_wait_for_each_other() {
        let fill = "i=0; while [ $i -lt 40 ]; do head -c 100000 /dev/zero >&2; \
                    head -c 100000 /dev/zero; i=$((i+1)); done";
        let done = shell(fill).unwrap();
        assert_eq!(
            (done.stdout.len(), done.stderr.len()),
            (4_000_000, 4_000_000)
        );
    }

    #[test]
    fn too_much_output_ends_the_program_and_waits_for_nothing_else() {
        let half = LARGEST_OUTPUT / 2;
        let exact = format!("head -c {half} /dev/zero; head -c {half} /dev/zero >&2");
        assert_eq!(shell(&exact).unwrap().stdout.len(), half);
        assert_eq!(
            shell(&format!("{exact}; printf x")),
            Err(RunError::TooLarge)
        );
        let start = Instant::now();
        // The one in the background keeps both pipes open.
        let holds = "sleep 30 & while :; do head -c 1000000 /dev/zero; done";
        assert_eq!(shell(holds), Err(RunError::TooLarge));
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn only_allowed_programs_start_and_mistakes_have_names() {
        let mut programs = Programs::default();
        programs.allow("folder", "/".into());
        for (name, args, wanted) in [
            ("sh", &[][..], RunError::NotAllowed),
            ("/bin/sh", &[], RunError::NotAllowed),
            ("", &[], RunError::NotAllowed),
            ("folder", &["a\0b"], RunError::BadArgument),
            ("folder", &[], RunError::Failed),
        ] {
            assert_eq!(programs.run(name, args), Err(wanted), "{name}");
        }
    }

    #[test]
    fn a_name_is_only_found_below_full_paths() {
        let find = |path: &str| find("sh", OsStr::new(path));
        assert_eq!(find("/nowhere:/bin:/usr/bin"), Some("/bin/sh".into()));
        for path in ["", "bin", ".:bin::", "/nowhere"] {
            assert_eq!(find(path), None, "{path}");
        }
    }
}
