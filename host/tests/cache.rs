//! Builds that reuse objects: what is compiled again, and that the result never
//! differs from a build without the cache.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

/// Passes everything on to `cc`, and adds a line to `$CC_LOG` for each unit it
/// compiles. A compiled program, because the cache doesn't trust scripts.
const COUNTING_COMPILER: &str = r#"
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
    int compiles = 0;
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "-c") == 0) compiles = 1;
    }
    for (int i = 1; i < argc; i++) {
        /* Only asks what compiling would do. */
        if (strcmp(argv[i], "-###") == 0) compiles = 0;
    }
    if (compiles) {
        int log = open(getenv("CC_LOG"), O_WRONLY | O_CREAT | O_APPEND, 0600);
        if (log < 0 || write(log, "\n", 1) != 1) return 99;
    }
    /* Like an option from a configuration file: the caller never sees it. */
    char *hidden = getenv("HIDDEN_OPTION");
    char **all = calloc(argc + 2, sizeof *all);
    memcpy(all, argv, argc * sizeof *all);
    all[0] = "cc";
    all[argc] = hidden;
    execvp("cc", all);
    return 98;
}
"#;

/// A program of two modules, its own cache, and a compiler that counts.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cache-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("package")).unwrap();
        fs::write(dir.join("cc.c"), COUNTING_COMPILER).unwrap();
        let project = Project(dir);
        let compiled = Command::new("cc")
            .arg(project.0.join("cc.c"))
            .arg("-o")
            .arg(project.compiler())
            .status()
            .unwrap();
        assert!(compiled.success());
        project.write("main.sg", "import lib\nfn main() { print(lib#number()) }");
        project.write("lib.sg", "export fn number() -> Int { return 1 }");
        project
    }

    fn compiler(&self) -> PathBuf {
        self.0.join("counting-cc")
    }

    fn write(&self, name: &str, source: &str) {
        fs::write(self.0.join("package").join(name), source).unwrap();
    }

    fn command(&self, output: &str) -> Command {
        self.command_for("package", output)
    }

    fn command_for(&self, package: &str, output: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        command
            .arg("build")
            .arg(self.0.join(package))
            .arg("-o")
            .arg(self.0.join(output))
            .env("CC", self.compiler())
            .env("CC_LOG", self.0.join("log"))
            .env("XDG_CACHE_HOME", self.0.join("caches"));
        command
    }

    /// Builds, and returns how many units were compiled and what the program prints.
    fn build(&self, change: impl FnOnce(&mut Command)) -> (usize, String) {
        let _ = fs::remove_file(self.0.join("log"));
        let mut command = self.command("program");
        change(&mut command);
        succeeded(&command.output().unwrap());
        let log = fs::read(self.0.join("log")).unwrap_or_default();
        (log.len(), self.run("program"))
    }

    fn run(&self, program: &str) -> String {
        let output = Command::new(self.0.join(program)).output().unwrap();
        succeeded(&output);
        String::from_utf8(output.stdout).unwrap()
    }

    fn entries(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.0.join("caches/sugu/objects-2")) else {
            return Vec::new();
        };
        entries.map(|entry| entry.unwrap().path()).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn succeeded(output: &Output) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
}

#[test]
fn cached_callers_switch_modes_with_the_first_and_last_computed_string() {
    let project = Project::new("text");
    project.write(
        "main.sg",
        "import lib\nfn main() { let a = [lib#label()]\nlet b = Array#copy(&a)\na = []\nprint(b[0]) }",
    );
    let literal = "export fn label() -> String { return \"old\" }";
    project.write("lib.sg", literal);
    assert_eq!(project.build(|_| ()), (2, "old\n".into()));
    project.write(
        "lib.sg",
        "export fn label() -> String { return \"ne\" + \"w\" }",
    );
    assert_eq!(project.build(|_| ()).1, "new\n");
    // A fully cached build must remember that lib creates text.
    assert_eq!(project.build(|_| ()), (0, "new\n".into()));
    project.write("lib.sg", literal);
    assert_eq!(project.build(|_| ()), (0, "old\n".into()));
}

#[test]
fn only_the_changed_module_is_compiled_again() {
    let project = Project::new("edit");
    assert_eq!(project.build(|_| ()), (2, "1\n".into()));
    assert_eq!(project.build(|_| ()), (0, "1\n".into()));
    project.write("lib.sg", "export fn number() -> Int { return 2 }");
    assert_eq!(project.build(|_| ()), (1, "2\n".into()));
    // Going back finds the first version again.
    project.write("lib.sg", "export fn number() -> Int { return 1 }");
    assert_eq!(project.build(|_| ()), (0, "1\n".into()));
    // A new source key but identical C. The driver started for the edit
    // must finish before the cached object takes the place of its empty output.
    project.write("lib.sg", "export fn number() -> Int { return 1 }\n");
    assert_eq!(project.build(|_| ()).1, "1\n");
}

#[test]
fn a_cached_caller_must_match_the_new_borrow_mode() {
    let project = Project::new("borrow");
    let main = "import lib\nfn main() { let n = 7\nlib#show(&n) }";
    let lib = "export fn show(n: &Int) { print(n) }";
    project.write("main.sg", main);
    project.write("lib.sg", lib);
    assert_eq!(project.build(|_| ()), (2, "7\n".into()));
    project.write("main.sg", &main.replace("7", "8"));
    assert_eq!(project.build(|_| ()), (1, "8\n".into()));
    project.write("lib.sg", &lib.replace("&Int", "&mut Int"));
    let rejected = project.command("program").output().unwrap();
    assert_eq!(rejected.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("pass `n` with `&mut`"));
    project.write("main.sg", &main.replace("&n", "&mut n"));
    assert_eq!(project.build(|_| ()).1, "7\n");
}

#[test]
fn a_layout_change_reaches_a_caller_that_only_imports_the_plugin() {
    let project = Project::new("indirect");
    let main = "import lib\nfn main() { print(lib#make().r + 1) }";
    let lib = "import color as c\nexport fn make() -> c::Pixel { return c::Pixel(r: 7, g: 3) }";
    let color = "export struct Pixel { r: Int\n g: Int }";
    project.write("main.sg", main);
    project.write("lib.sg", lib);
    project.write("color.sg", color);
    assert_eq!(project.build(|_| ()), (3, "8\n".into()));
    project.write("main.sg", &main.replace("+ 1", "+ 2"));
    assert_eq!(project.build(|_| ()), (1, "9\n".into()));
    project.write(
        "color.sg",
        &color.replace("r: Int\n g: Int", "g: Int\n r: Int"),
    );
    // Only the plugin and its caller use the layout in generated code.
    assert_eq!(project.build(|_| ()), (2, "9\n".into()));
    project.write("color.sg", &color.replace("r: Int", "r: Bool"));
    project.write("lib.sg", &lib.replace("r: 7", "r: true"));
    let output = project.command("program").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("main.sg:2:"));
}

#[test]
fn a_native_caller_sees_the_new_order_of_fields_inside_an_imported_struct() {
    let project = Project::new("nested");
    project.write(
        "main.sg",
        "import lib\nfn main() { print(lib#make().pixel.r) }",
    );
    project.write("lib.sg", "import color as c\nexport struct Sample { pixel: c::Pixel }\nexport fn make() -> Sample { return Sample(pixel: c::Pixel(r: 7, g: 3)) }");
    project.write("color.sg", "export struct Pixel { r: Int\n g: Int }");
    assert_eq!(project.build(|_| ()), (3, "7\n".into()));
    assert_eq!(project.build(|_| ()), (0, "7\n".into()));
    project.write("color.sg", "export struct Pixel { g: Int\n r: Int }");
    assert_eq!(project.build(|_| ()), (2, "7\n".into()));
}

#[test]
fn a_warm_build_follows_imports_and_rechecks_callers_after_layout_changes() {
    let project = Project::new("layout");
    let main = "import lib\nfn main() { print(lib#make(n: 7).r) }";
    let lib = "import main\nexport struct Pixel { r: Int\n g: Int }\nexport fn make(n: Int) -> Pixel { return Pixel(r: n, g: 3) }";
    project.write("main.sg", main);
    project.write("lib.sg", lib);
    let check = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("check")
        .arg(project.0.join("package"))
        .env("XDG_CACHE_HOME", project.0.join("caches"))
        .output()
        .unwrap();
    succeeded(&check);
    project.write("unreachable.sg", "fn invalid(");
    assert_eq!(project.build(|_| ()), (2, "7\n".into()));
    assert_eq!(project.build(|_| ()), (0, "7\n".into()));
    // Generate the caller's prototype from the cached interface alone.
    project.write("main.sg", &main.replace("n: 7", "n: 8"));
    assert_eq!(project.build(|_| ()), (1, "8\n".into()));
    project.write("lib.sg", &lib.replace("r: Int\n g: Int", "g: Int\n r: Int"));
    assert_eq!(project.build(|_| ()), (2, "8\n".into()));

    let same_error = || {
        let cached = project.command("program").output().unwrap();
        let fresh = project
            .command("program")
            .arg("--no-cache")
            .output()
            .unwrap();
        assert_eq!(fresh.status.code(), Some(1));
        assert_eq!(cached, fresh);
    };
    project.write(
        "lib.sg",
        &lib.replace("n: Int", "x: Int").replace("r: n", "r: x"),
    );
    same_error();
    fs::remove_file(project.0.join("package/lib.sg")).unwrap();
    same_error();
    project.write("main.sg", "fn main() { print(9) }");
    assert_eq!(project.build(|_| ()), (1, "9\n".into()));
}

#[test]
fn cached_objects_preserve_source_paths_for_panics_and_overwrite_checks() {
    let project = Project::new("paths");
    let source = "export fn number() -> Int { return 1 / 0 }";
    project.write("lib.sg", source);
    let panic = |package| {
        succeeded(&project.command_for(package, "program").output().unwrap());
        let output = Command::new(project.0.join("program")).output().unwrap();
        assert_eq!(output.status.code(), Some(101));
        String::from_utf8(output.stderr).unwrap()
    };
    let first = panic("package");
    assert!(first.contains("/package/lib.sg:"));
    assert_eq!(first, panic("package"));
    let file = project.0.join("package/lib.sg");
    fs::hard_link(&file, project.0.join("alias")).unwrap();
    let blocked = project.command("alias").output().unwrap();
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("refusing to overwrite"));
    assert_eq!(fs::read_to_string(&file).unwrap(), source);

    fs::rename(project.0.join("package"), project.0.join("moved")).unwrap();
    assert_eq!(panic("moved"), first.replace("/package/", "/moved/"));
}

#[test]
fn a_script_compiler_sees_each_module_only_once_after_an_edit() {
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new("script");
    let script = project.0.join("wrapper");
    fs::write(&script, "#!/bin/sh\nexec \"$DRIVER\" \"$@\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let wrapper = |command: &mut Command| {
        command.env("CC", &script).env("DRIVER", project.compiler());
    };
    assert_eq!(project.build(wrapper), (2, "1\n".into()));
    project.write("lib.sg", "export fn number() -> Int { return 7 }");
    assert_eq!(project.build(wrapper), (2, "7\n".into()));
}

#[test]
fn an_older_linker_still_links_and_errors_are_shown() {
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new("linker");
    let script = project.0.join("wrapper");
    let text = "#!/bin/sh\ncase \"$*\" in *rosegment*) echo unknown option >&2; exit 1;; esac\n[ -z \"$BROKEN\" ] || case \"$*\" in *\" -c \"*) ;; *) echo no linker >&2; exit 1;; esac\nexec \"$DRIVER\" \"$@\"\n";
    fs::write(&script, text).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = project.command("program");
    command.env("CC", &script).env("DRIVER", project.compiler());
    let built = command.output().unwrap();
    succeeded(&built);
    assert!(built.stderr.is_empty(), "{built:?}");
    assert_eq!(project.run("program"), "1\n");
    let failed = command.env("BROKEN", "1").output().unwrap();
    assert!(!failed.status.success());
    let stderr = String::from_utf8(failed.stderr).unwrap();
    assert!(stderr.starts_with("no linker\n"), "{stderr}");
}

#[test]
fn another_compiler_header_or_option_compiles_everything_again() {
    let project = Project::new("compiler");
    let all = (2, "1\n".into());
    assert_eq!(project.build(|_| ()), all);

    let headers = project.0.join("headers");
    fs::create_dir(&headers).unwrap();
    let with_headers = |command: &mut Command| {
        command.env("HIDDEN_OPTION", format!("-isystem{}", headers.display()));
    };
    // The last one only changes what C11 alone hides.
    for version in ["1", "2", "2\n#ifdef _GNU_SOURCE\n#define MORE 1\n#endif"] {
        let text = format!("#include_next <stdlib.h>\n#define VERSION {version}\n");
        fs::write(headers.join("stdlib.h"), text).unwrap();
        assert_eq!(project.build(with_headers), all, "header {version}");
        assert_eq!(project.build(with_headers).0, 0);
    }

    // Nothing is kept with folders that only the environment names.
    let folder = headers.display().to_string();
    for (name, value) in [
        ("CPATH", folder.clone()),
        ("C_INCLUDE_PATH", folder.clone()),
        ("CCC_OVERRIDE_OPTIONS", format!("+-I{folder}")),
    ] {
        let by_environment = |command: &mut Command| {
            command.env(name, &value);
        };
        assert_eq!(project.build(by_environment), all, "{name}");
        assert_eq!(project.build(by_environment), all, "{name}");
        assert_eq!(project.build(|_| ()).0, 0);
    }

    let with_option = |command: &mut Command| {
        command.env("HIDDEN_OPTION", "-fno-unroll-loops");
    };
    assert_eq!(project.build(with_option), all);
    assert_eq!(project.build(with_option).0, 0);

    // An option may name a file that means something to the compiler.
    let list = project.0.join("a list");
    let with_file = |command: &mut Command| {
        command.env("HIDDEN_OPTION", format!("-DLIST={}", list.display()));
    };
    for text in ["one", "another"] {
        fs::write(&list, text).unwrap();
        assert_eq!(project.build(with_file), all, "list of {text}");
        assert_eq!(project.build(with_file).0, 0);
    }

    let compiler = fs::File::options()
        .append(true)
        .open(project.compiler())
        .unwrap();
    let yesterday = SystemTime::now() - Duration::from_secs(24 * 3600);
    compiler.set_modified(yesterday).unwrap();
    drop(compiler);
    // Found by name, past a file that can't be run.
    let decoy = project.0.join("decoy");
    fs::create_dir(&decoy).unwrap();
    fs::write(decoy.join("counting-cc"), "not a program").unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path: Vec<_> = [decoy, project.0.clone()]
        .into_iter()
        .chain(std::env::split_paths(&path))
        .collect();
    let path = std::env::join_paths(path).unwrap();
    let by_name = |command: &mut Command| {
        command.env("CC", "counting-cc").env("PATH", &path);
    };
    assert_eq!(project.build(by_name), all);
    assert_eq!(project.build(|_| ()).0, 0);
}

#[test]
fn a_precompiled_header_is_never_used() {
    let project = Project::new("precompiled");
    let headers = project.0.join("headers");
    fs::create_dir(&headers).unwrap();
    let header = headers.join("inttypes.h");
    // A program that uses the precompiled copy doesn't compile.
    fs::write(
        &header,
        "#include_next <inttypes.h>\n#define sugu_panic 1 +\n",
    )
    .unwrap();
    let precompiled = Command::new("cc")
        .args(["-std=c11", "-O2", "-x", "c-header"])
        .arg(&header)
        .arg("-o")
        .arg(headers.join("inttypes.h.gch"))
        .status()
        .unwrap();
    assert!(precompiled.success());
    fs::write(&header, "#include_next <inttypes.h>\n").unwrap();
    let built = project.build(|command| {
        command.env("CPATH", &headers);
    });
    assert_eq!(built, (2, "1\n".into()));
}

#[test]
fn a_missing_or_damaged_cache_means_an_ordinary_build() {
    let project = Project::new("damage");
    let all = (2, "1\n".into());
    assert_eq!(project.build(|_| ()), all);
    let damage: [fn(&mut Vec<u8>); 3] = [
        |bytes| bytes.truncate(bytes.len() / 2),
        |bytes| *bytes.last_mut().unwrap() ^= 1,
        Vec::clear,
    ];
    for harm in damage {
        assert_eq!(project.entries().len(), 2);
        for entry in project.entries() {
            let mut bytes = fs::read(&entry).unwrap();
            harm(&mut bytes);
            fs::write(&entry, bytes).unwrap();
        }
        assert_eq!(project.build(|_| ()), all);
        // The build repaired the entries.
        assert_eq!(project.build(|_| ()).0, 0);
    }

    // An intact entry under another module's name must not be linked either.
    let [one, other] = project.entries().try_into().unwrap();
    fs::copy(one, other).unwrap();
    assert_eq!(project.build(|_| ()), (1, "1\n".into()));

    let not_a_folder = project.0.join("cc.c");
    let without_cache = project.build(|command| {
        command.env("XDG_CACHE_HOME", not_a_folder);
    });
    assert_eq!(without_cache, all);
}

#[test]
fn no_cache_neither_reads_nor_writes() {
    let project = Project::new("off");
    let without_cache = |command: &mut Command| {
        command.arg("--no-cache");
    };
    assert_eq!(project.build(without_cache).0, 2);
    assert!(project.entries().is_empty());
    assert!(!project.0.join("caches/sugu/check-2").exists());
    assert_eq!(project.build(|_| ()).0, 2);
    assert_eq!(project.build(without_cache).0, 2);
}

#[test]
fn builds_at_the_same_time_share_a_cache_safely() {
    let project = Project::new("together");
    let programs: Vec<_> = (0..6).map(|n| format!("program{n}")).collect();
    let builds: Vec<_> = programs
        .iter()
        .map(|program| project.command(program).spawn().unwrap())
        .collect();
    for build in builds {
        succeeded(&build.wait_with_output().unwrap());
    }
    for program in &programs {
        assert_eq!(project.run(program), "1\n");
    }
    assert_eq!(project.entries().len(), 2);
}

#[test]
fn a_cache_that_others_can_write_to_is_not_used() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let project = Project::new("open");
    let caches = project.0.join("caches/sugu");
    let mode = |folder: &Path, mode| {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    assert_eq!(project.build(|_| {}).0, 2);
    assert_eq!(project.build(|_| {}).0, 0);
    for folder in [caches.clone(), caches.join("objects-2")] {
        for open in [0o777, 0o770, 0o702] {
            mode(&folder, open);
            assert_eq!(project.build(|_| {}).0, 2, "{folder:?} {open:o}");
        }
        mode(&folder, 0o755);
        assert_eq!(project.build(|_| {}).0, 0, "{folder:?}");
    }
    // Whoever starts Sugu may keep the whole cache elsewhere, but not one part of it.
    let elsewhere = project.0.join("elsewhere");
    fs::rename(&caches, &elsewhere).unwrap();
    symlink(&elsewhere, &caches).unwrap();
    assert_eq!(project.build(|_| {}).0, 0);
    fs::rename(elsewhere.join("objects-2"), project.0.join("moved")).unwrap();
    symlink(project.0.join("moved"), elsewhere.join("objects-2")).unwrap();
    assert_eq!(project.build(|_| {}).0, 2);
}

#[test]
fn an_entry_that_others_could_have_written_is_made_again() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    let project = Project::new("entry");
    assert_eq!(project.build(|_| {}).0, 2);
    let entry = project.entries().remove(0);
    assert_eq!(entry.metadata().unwrap().mode() & 0o777, 0o600);
    for open in [0o666, 0o620] {
        fs::set_permissions(&entry, fs::Permissions::from_mode(open)).unwrap();
        assert_eq!(project.build(|_| {}).0, 1, "{open:o}");
        assert_eq!(project.build(|_| {}).0, 0);
    }
    let elsewhere = project.0.join("elsewhere");
    fs::rename(&entry, &elsewhere).unwrap();
    symlink(&elsewhere, &entry).unwrap();
    assert_eq!(project.build(|_| {}).0, 1);
}

#[test]
fn a_cache_that_others_can_replace_is_not_used() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new("above");
    // Not below a folder that is closed to others, where the difference wouldn't show.
    let shared = Path::new("/tmp").join(format!("sugu-above-{}", std::process::id()));
    let caches = shared.join("caches");
    fs::create_dir_all(&caches).unwrap();
    let set = |folder: &Path, mode| {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    let build = || {
        let counted = project.build(|command| {
            command.env("XDG_CACHE_HOME", &caches);
        });
        counted.0
    };
    set(&shared, 0o755);
    set(&caches, 0o755);
    assert_eq!(build(), 2);
    assert_eq!(build(), 0);
    for (folder, others, compiled) in [
        (&caches, 0o777, 2),
        (&caches, 0o775, 2),
        // Like `/tmp`: only the owner of something may replace it.
        (&caches, 0o1777, 0),
        (&shared, 0o777, 2),
    ] {
        set(folder, others);
        assert_eq!(build(), compiled, "{folder:?} {others:o}");
        set(folder, 0o755);
        assert_eq!(build(), 0);
    }
    // Whoever can replace a link decides where it leads.
    let link = shared.join("link");
    std::os::unix::fs::symlink(&caches, &link).unwrap();
    let through = || {
        let counted = project.build(|command| {
            command.env("XDG_CACHE_HOME", &link);
        });
        counted.0
    };
    assert_eq!(through(), 0);
    set(&shared, 0o777);
    assert_eq!(through(), 2);
    // Nothing is made where it won't be used.
    let refused = shared.join("refused");
    fs::create_dir(&refused).unwrap();
    let counted = project.build(|command| {
        command.env("XDG_CACHE_HOME", &refused);
    });
    assert_eq!(counted.0, 2);
    assert_eq!(fs::read_dir(&refused).unwrap().count(), 0);
    // Nobody else gets below a folder that is closed to them.
    set(&shared, 0o700);
    set(&caches, 0o777);
    assert_eq!(build(), 0);
    fs::remove_dir_all(shared).unwrap();
}

#[test]
fn unfinished_parts_lie_in_the_cache_and_never_stay() {
    let project = Project::new("workspace");
    let builds = project.0.join("caches/sugu/builds");
    let [old, new] = ["old", "new"].map(|name| builds.join(name));
    for folder in [&old, &new] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("0.o"), "").unwrap();
    }
    let two_days = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    fs::File::open(&old)
        .unwrap()
        .set_modified(two_days)
        .unwrap();
    use std::os::unix::fs::PermissionsExt;
    for folder in [&builds, builds.parent().unwrap()] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    }
    // Neither Sugu nor the C compiler needs the folder that a script might reach.
    let counted = project.build(|command| {
        command.env("TMPDIR", project.0.join("missing"));
    });
    assert_eq!(counted.0, 2);
    let left: Vec<_> = fs::read_dir(&builds).unwrap().flatten().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].path(), new);
}

#[test]
fn a_cache_that_can_only_be_read_leaves_the_temporary_folder() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new("readonly");
    assert_eq!(project.build(|_| {}).0, 2);
    let [cache, builds] = ["caches/sugu", "caches/sugu/builds"].map(|name| project.0.join(name));
    let mode = |mode| {
        for folder in [&builds, &cache] {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    mode(0o500);
    let built = project.build(|_| {});
    mode(0o700);
    assert_eq!(built.1, "1\n");
}
