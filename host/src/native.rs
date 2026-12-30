//! Compiles generated C to a native executable with the system C compiler.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::cache::{self, Cache, Digest, sha256};
use crate::emit_c;

/// Functions start on a cache line of their own. Elsewhere, the same code can be a
/// tenth slower, depending on what stands before it.
///
/// Nothing ever unwinds the stack of a Sugu program, so it gets no tables for that.
/// They take time to generate and make programs larger.
///
/// Two operations stay two, so that decimal numbers are rounded the same everywhere.
///
/// On Linux, a large frame touches each page it takes, so it can't step over the
/// guard below the stack, whatever else goes wrong.
///
/// No warnings: they are about C that nobody wrote, and an agent that reads one tries to
/// fix its program. Our tests compile the same C with warnings on.
const FLAGS: &[&str] = if cfg!(target_os = "linux") {
    &[
        "-std=c11",
        "-w",
        "-O2",
        "-falign-functions=64",
        "-ffp-contract=off",
        "-fno-asynchronous-unwind-tables",
        "-fstack-clash-protection",
    ]
} else {
    &[
        "-std=c11",
        "-w",
        "-O2",
        "-falign-functions=64",
        "-ffp-contract=off",
        "-fno-asynchronous-unwind-tables",
    ]
};

/// Room for the objects of about six million lines.
const CACHE_LIMIT: u64 = 256 << 20;

/// Freshly generated C or the digest of a previously compiled module.
pub enum Unit {
    Source(String),
    Cached(Digest),
}

/// All units must agree on whether text can need a reference count.
pub struct Inputs {
    pub units: Vec<(PathBuf, Unit)>,
    pub counted: bool,
}

/// Compiles and links with `CC` (default `cc`), directly without a shell.
/// Returns false when an object is missing and the caller needs to retry
/// with the C source for every module.
pub fn build(inputs: &Inputs, output: &Path, reuse: bool) -> Result<bool, String> {
    let units = &inputs.units;
    let source = units
        .iter()
        .map(|(path, _)| path)
        .find(|path| same_file(path, output));
    if let Some(source) = source.cloned().or_else(|| existing_source(output)) {
        return Err(format!(
            "refusing to overwrite the source file `{}` with the executable",
            source.display()
        ));
    }
    let objects = cache::workspace().map(TempDir);
    let objects = objects.map_err(|error| format!("cannot store object files: {error}"))?;
    let paths: Vec<PathBuf> = (0..units.len())
        .map(|index| objects.0.join(format!("{index}.o")))
        .collect();
    let compiler = Compiler::from_env(inputs.counted, &objects.0);
    let program = reuse.then(|| compiler.cacheable_program()).flatten();
    let open = || ObjectCache::open(&compiler, program.as_deref()?);
    // Start the driver for a lone changed module while asking about the
    // toolchain. Wait for the cache lookup before sending it any source.
    let mut fresh = units
        .iter()
        .enumerate()
        .filter(|(_, (_, unit))| matches!(unit, Unit::Source(_)));
    let (cache, started) = if program.is_some()
        && units.len() > 1
        && let Some((index, _)) = fresh.next()
        && fresh.next().is_none()
    {
        thread::scope(|scope| {
            let query = scope.spawn(open);
            let started = compiler
                .start(&paths[index])
                .ok()
                .map(|child| (index, child));
            (query.join().unwrap(), started)
        })
    } else {
        (open(), None)
    };
    if cache.is_none()
        && units
            .iter()
            .any(|(_, unit)| matches!(unit, Unit::Cached(_)))
    {
        if let Some((_, child)) = started {
            compiler.discard(child)?;
        }
        return Ok(false);
    }
    let built = compiler
        .compile_all(units, &paths, cache.as_ref(), started)
        .and_then(|ready| {
            if ready {
                compiler.link(&paths, output)?;
            }
            Ok(ready)
        });
    if let Some(cache) = cache {
        cache.files.trim();
    }
    built
}

struct ObjectCache {
    files: Cache,
    /// Everything besides the C text that decides what an object contains.
    compiler: Digest,
}

impl ObjectCache {
    /// `None` leads to an ordinary build.
    fn open(compiler: &Compiler, program: &Path) -> Option<Self> {
        Some(ObjectCache {
            files: Cache::open("objects-2", CACHE_LIMIT)?,
            compiler: compiler.identity(program)?,
        })
    }

    /// Takes a digest, so that finding an object doesn't need the C text itself.
    fn key(&self, unit: &Digest) -> Digest {
        sha256(&[&self.compiler, unit])
    }
}

struct Compiler {
    program: OsString,
    /// Where it keeps its own unfinished files.
    folder: PathBuf,
    text_mode: &'static str,
}

impl Compiler {
    fn from_env(counted: bool, folder: &Path) -> Self {
        let program = env::var_os("CC")
            .filter(|cc| !cc.is_empty())
            .unwrap_or_else(|| OsString::from("cc"));
        let text_mode = if counted {
            "-DSUGU_COUNTED=1"
        } else {
            "-DSUGU_COUNTED=0"
        };
        Compiler {
            program,
            folder: folder.into(),
            text_mode,
        }
    }

    /// A script may call anything. Never start one speculatively. And in folders that only
    /// the environment names, a file can change between asking and compiling.
    fn cacheable_program(&self) -> Option<PathBuf> {
        const SEARCHED: [&str; 6] = [
            "CPATH",
            "C_INCLUDE_PATH",
            "COMPILER_PATH",
            "GCC_EXEC_PREFIX",
            "CCC_OVERRIDE_OPTIONS",
            "SDKROOT",
        ];
        if SEARCHED.iter().any(|name| env::var_os(name).is_some()) {
            return None;
        }
        let program = resolve(&self.program)?;
        let mut start = [0; 2];
        fs::File::open(&program).ok()?.read_exact(&mut start).ok()?;
        (&start != b"#!").then_some(program)
    }

    /// Changes when the compiler, its target, its options or a system header
    /// does. `None` when that can't be known.
    fn identity(&self, program: &Path) -> Option<Digest> {
        // Asks everything at once, because starting a compiler takes a while.
        let ask = |args: &[&str]| {
            let mut command = Command::new(&self.program);
            command
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            command.spawn().ok()
        };
        // The text of every header with all macros, including those that tell
        // the compiler's version and target. Generated C uses them in both ways.
        let ask_for_headers = |mode: &str| {
            let mut child = ask(&[FLAGS, &["-E", "-dD", "-x", "c", "-"]].concat())?;
            let text = [mode, &emit_c::headers()].concat();
            // Short enough to fit in the pipe while nothing reads the output yet.
            let mut stdin = child.stdin.take().expect("stdin is piped");
            stdin.write_all(text.as_bytes()).ok()?;
            Some(child)
        };
        let headers = ["", emit_c::EXTENDED].map(ask_for_headers);
        // The exact commands behind a compilation, with the options that come from
        // configuration files and the environment. `-pipe` keeps GCC from naming
        // a temporary file, which would differ every time. The output has a name that
        // no program has, because `named_files` looks at every file mentioned.
        let output = "sugu-object-that-is-never-written.o";
        let compile = ["-pipe", "-###", "-c", "-x", "c", "-", "-o", output];
        let commands = ask(&[FLAGS, &compile].concat());
        // GCC does its work in separate programs, which can be replaced on
        // their own. Clang answers with a name when the program is built in.
        let parts = ["-print-prog-name=cc1", "-print-prog-name=as"].map(|part| ask(&[part]));

        let commands = commands?.wait_with_output().ok()?;
        let parts = parts.map(|child| {
            let name = String::from_utf8(child?.wait_with_output().ok()?.stdout).ok()?;
            file_facts(&resolve(OsStr::new(name.trim_end()))?)
        });
        let [strict, extended] = headers.map(|child| {
            let output = child?.wait_with_output().ok()?;
            output.status.success().then(|| sha256(&[&output.stdout]))
        });
        if !commands.status.success() {
            return None;
        }

        let named = named_files(&String::from_utf8_lossy(&commands.stderr));
        let files = format!("{:?} {parts:?} {named:?}", file_facts(program)?);
        // Hashed one by one, so nothing can move from one fact to the next.
        let [files, commands] = [files.as_bytes(), &commands.stderr].map(|fact| sha256(&[fact]));
        Some(sha256(&[
            &files,
            &commands,
            &strict?,
            &extended?,
            self.text_mode.as_bytes(),
        ]))
    }

    /// Workers write verified objects into the build's private directory.
    /// A missing object requires another pass with the source available.
    fn compile_all(
        &self,
        units: &[(PathBuf, Unit)],
        objects: &[PathBuf],
        cache: Option<&ObjectCache>,
        started: Option<(usize, Child)>,
    ) -> Result<bool, String> {
        let next = AtomicUsize::new(0);
        let result = Mutex::new(Ok(true));
        let skip = started.as_ref().map(|(index, _)| *index);
        let work = || {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, unit)) = units.get(index) else {
                    return;
                };
                if Some(index) == skip {
                    continue;
                }
                let done = self.object(unit, &objects[index], cache, None);
                if !matches!(done, Ok(true)) {
                    next.store(units.len(), Ordering::Relaxed);
                    let mut result = result.lock().unwrap();
                    if result.is_ok() {
                        *result = done;
                    }
                    return;
                }
            }
        };
        let workers = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 0..workers.min(units.len()) {
                scope.spawn(work);
            }
            if let Some((i, running)) = started {
                self.object(&units[i].1, &objects[i], cache, Some(running))?;
            }
            Ok::<_, String>(())
        })?;
        result.into_inner().unwrap()
    }

    fn object(
        &self,
        unit: &Unit,
        output: &Path,
        cache: Option<&ObjectCache>,
        started: Option<Child>,
    ) -> Result<bool, String> {
        let entry = cache.map(|cache| {
            let digest = match unit {
                Unit::Source(text) => sha256(&[text.as_bytes()]),
                Unit::Cached(digest) => *digest,
            };
            (&cache.files, cache.key(&digest))
        });
        if let Some(bytes) = entry.and_then(|(files, key)| files.load(&key)) {
            if let Some(child) = started {
                self.discard(child)?;
            }
            fs::write(output, bytes).map_err(|e| format!("cannot write object: {e}"))?;
            return Ok(true);
        }
        let Unit::Source(text) = unit else {
            return Ok(false);
        };
        let mut child = match started {
            Some(child) => child,
            None => self.start(output)?,
        };
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let written = stdin.write_all(text.as_bytes());
        drop(stdin);
        self.finish(child)?;
        written.map_err(|error| format!("cannot send C code to `{self}`: {error}"))?;
        if let Some((files, key)) = entry
            && let Ok(object) = fs::read(output)
        {
            files.store(&key, &object);
        }
        Ok(true)
    }

    /// wait closes stdin. The empty unit must finish writing before the
    /// cached object takes its place. Its exit status is immaterial.
    fn discard(&self, mut child: Child) -> Result<(), String> {
        child
            .wait()
            .map(|_| ())
            .map_err(|error| format!("cannot wait for `{self}`: {error}"))
    }

    fn start(&self, output: &Path) -> Result<Child, String> {
        let mut command = Command::new(&self.program);
        command
            .args(FLAGS)
            .arg(self.text_mode)
            .args(["-c", "-x", "c", "-", "-o"])
            .arg(literal_path(output))
            .stdin(Stdio::piped());
        self.spawn(&mut command)
    }

    fn link(&self, objects: &[PathBuf], output: &Path) -> Result<(), String> {
        let command = || {
            let mut command = Command::new(&self.program);
            command.args(objects).arg("-o").arg(literal_path(output));
            // For the remainder of decimal numbers. Other programs don't load it, which
            // costs memory and time at the start. Apple's C library has it inside.
            if cfg!(target_os = "linux") {
                command.args(["-Wl,--as-needed", "-lm"]);
            }
            command
        };
        if cfg!(target_os = "linux") {
            // Every segment of a program takes a page of its own, so this puts
            // all read-only data into one. Older linkers don't know the option.
            let mut compact = command();
            compact.arg("-Wl,--rosegment");
            compact.stdout(Stdio::null()).stderr(Stdio::null());
            let status = self.spawn(&mut compact)?.wait();
            if status.is_ok_and(|status| status.success()) {
                return Ok(());
            }
        }
        // Also shows what is wrong when it wasn't the option.
        self.finish(self.spawn(&mut command())?)
    }

    fn spawn(&self, command: &mut Command) -> Result<Child, String> {
        command
            .env("TMPDIR", &self.folder)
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

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 == 0 {
        return false;
    }
    metadata.is_file()
}

/// The facts of every file that commands mention, on its own or as in
/// `-fprofile-list=FILE`. An option can take its meaning from such a file.
fn named_files(commands: &str) -> Vec<String> {
    // Clang quotes every argument, GCC only some of them.
    let arguments = commands.split('"').chain(commands.split_whitespace());
    arguments
        .flat_map(|argument| {
            [
                Some(argument),
                argument.split_once('=').map(|(_, value)| value),
            ]
        })
        .flatten()
        .map(Path::new)
        .filter(|path| path.is_file())
        .filter_map(file_facts)
        .collect()
}

/// Text that changes when the file is replaced or edited.
pub(crate) fn file_facts(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    let mut facts = format!(
        "{path:?} {} {:?}",
        metadata.len(),
        metadata.modified().ok()?
    );
    // Copying a file can keep its modification time, but not these.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let changed = (metadata.ctime(), metadata.ctime_nsec());
        facts += &format!(" {} {} {changed:?}", metadata.dev(), metadata.ino());
    }
    Some(facts)
}

/// The file that running `program` starts, through `PATH` and symlinks.
fn resolve(program: &OsStr) -> Option<PathBuf> {
    let named = Path::new(program);
    if named.components().count() > 1 {
        return fs::canonicalize(named).ok();
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(named))
        .find(|file| is_executable(file))
        .and_then(|file| fs::canonicalize(file).ok())
}

/// The folder of one build, removed when dropped.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        // A later build removes what is left.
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
