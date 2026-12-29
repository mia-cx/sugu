//! Compiles generated C to a native executable with the system C compiler.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::thread;

/// Compiles each unit with `$CC` (default `cc`), several at a time, and links
/// them into `output`. Refuses to overwrite any of `sources`, or any other
/// `.sg` file, which the program may just not import yet. The compiler
/// runs directly, never through a shell, so neither `CC` nor the paths are
/// interpreted as shell syntax.
pub fn build(units: &[String], sources: &[PathBuf], output: &Path) -> Result<(), String> {
    let source = sources.iter().find(|source| same_file(source, output));
    if let Some(source) = source.cloned().or_else(|| existing_source(output)) {
        return Err(format!(
            "refusing to overwrite the source file `{}` with the executable",
            source.display()
        ));
    }
    let compiler = Compiler::from_env();
    // One unit needs no files in between.
    if let [unit] = units {
        return compiler.compile(unit, &[], output);
    }
    let objects = TempDir::new().map_err(|error| format!("cannot store object files: {error}"))?;
    let paths: Vec<PathBuf> = (0..units.len())
        .map(|index| objects.0.join(format!("{index}.o")))
        .collect();
    compiler.compile_all(units, &paths)?;
    compiler.link(&paths, output)
}

struct Compiler {
    program: OsString,
}

impl Compiler {
    fn from_env() -> Self {
        let program = env::var_os("CC")
            .filter(|cc| !cc.is_empty())
            .unwrap_or_else(|| OsString::from("cc"));
        Compiler { program }
    }

    /// Starts no new unit after one fails.
    fn compile_all(&self, units: &[String], objects: &[PathBuf]) -> Result<(), String> {
        let next = AtomicUsize::new(0);
        let failure = Mutex::new(None);
        let work = || {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(unit) = units.get(index) else {
                    return;
                };
                if let Err(error) = self.compile(unit, &["-c"], &objects[index]) {
                    next.store(units.len(), Ordering::Relaxed);
                    *failure.lock().expect("no worker panics") = Some(error);
                }
            }
        };
        let workers = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 0..workers.min(units.len()) {
                scope.spawn(work);
            }
        });
        failure
            .into_inner()
            .expect("no worker panics")
            .map_or(Ok(()), Err)
    }

    /// Compiles C from memory to `output`: an executable, or an object file
    /// when `flags` say so.
    fn compile(&self, source: &str, flags: &[&str], output: &Path) -> Result<(), String> {
        let mut command = Command::new(&self.program);
        command
            .args(["-std=c11", "-O2"])
            .args(flags)
            .args(["-x", "c", "-", "-o"])
            .arg(literal_path(output))
            .stdin(Stdio::piped());
        let mut child = self.spawn(&mut command)?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        // A write error means the compiler exited early; its status explains why.
        let written = stdin.write_all(source.as_bytes());
        drop(stdin);
        self.finish(child)?;
        written.map_err(|error| format!("cannot send C code to `{self}`: {error}"))
    }

    fn link(&self, objects: &[PathBuf], output: &Path) -> Result<(), String> {
        let mut command = Command::new(&self.program);
        command.args(objects).arg("-o").arg(literal_path(output));
        let child = self.spawn(&mut command)?;
        self.finish(child)
    }

    fn spawn(&self, command: &mut Command) -> Result<Child, String> {
        command
            .spawn()
            .map_err(|error| format!("cannot run the C compiler `{self}`: {error}"))
    }

    fn finish(&self, mut child: Child) -> Result<(), String> {
        let status = child
            .wait()
            .map_err(|error| format!("cannot wait for the C compiler `{self}`: {error}"))?;
        if !status.success() {
            return Err(format!("the C compiler `{self}` failed ({status})"));
        }
        Ok(())
    }
}

impl std::fmt::Display for Compiler {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.program.to_string_lossy())
    }
}

/// A new, private folder that is removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let name = format!(
                "sugu-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = env::temp_dir().join(name);
            let mut builder = fs::DirBuilder::new();
            // Other users could otherwise replace an object before it is linked.
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            match builder.create(&path) {
                Ok(()) => return Ok(TempDir(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Leftovers in the system's temporary folder do no harm.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The `.sg` file that writing to `output` would replace: `output` itself, which
/// may be a link, or the file it leads to.
fn existing_source(output: &Path) -> Option<PathBuf> {
    let itself = fs::symlink_metadata(output).map(|_| output.to_owned());
    [itself, fs::canonicalize(output)]
        .into_iter()
        .flatten()
        .find(|path| path.extension().is_some_and(|extension| extension == "sg"))
}

/// Whether both paths name one existing file, through symlinks or hard links.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a_meta), Ok(b_meta)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a_meta.dev() == b_meta.dev() && a_meta.ino() == b_meta.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (a_meta, b_meta);
        matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
    }
}

/// Prefixes `./` to a relative path starting with `-`, so the compiler cannot
/// read it as an option.
fn literal_path(path: &Path) -> PathBuf {
    if path.as_os_str().to_string_lossy().starts_with('-') {
        Path::new(".").join(path)
    } else {
        path.to_path_buf()
    }
}
