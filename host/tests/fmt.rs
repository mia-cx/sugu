//! `sugu fmt` on files and packages.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BEFORE: &str = include_str!("fmt/before.sg");
const AFTER: &str = include_str!("fmt/after.sg");

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fmt-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Folder(dir)
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fmt(args: &[&str], path: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
    command.arg("fmt").args(args).arg(path).output().unwrap()
}

#[test]
fn a_package_is_formatted_file_by_file_and_check_only_lists() {
    let dir = Folder::new("package");
    dir.write("main.sg", BEFORE);
    dir.write("neat.sg", AFTER);
    dir.write("broken.sg", "fn  f( {");
    dir.write(".#main.sg", "fn  f( {");

    let check = fmt(&["--check"], &dir.0);
    assert_eq!(check.status.code(), Some(1));
    let main = dir.0.join("main.sg");
    assert_eq!(
        String::from_utf8(check.stdout).unwrap(),
        format!("{}\n", main.display())
    );
    assert_eq!(dir.read("main.sg"), BEFORE);

    let write = fmt(&[], &dir.0);
    // One file has a syntax error. It stays as it is, and the others don't wait.
    assert_eq!(write.status.code(), Some(1));
    assert!(write.stdout.is_empty());
    let stderr = String::from_utf8(write.stderr).unwrap();
    assert!(stderr.contains("broken.sg:1:8: error"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1);
    assert_eq!(dir.read("broken.sg"), "fn  f( {");
    assert_eq!(dir.read("main.sg"), AFTER);

    assert!(fmt(&["--check"], &main).status.success());
    let files = fs::read_dir(&dir.0).unwrap().count();
    assert_eq!(files, 4, "no temporary file stays behind");
}

#[cfg(unix)]
#[test]
fn links_and_permissions_survive() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = Folder::new("link");
    dir.write("script", "#!/usr/bin/env sugu\nfn main() { }");
    let script = dir.0.join("script");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    let link = dir.0.join("link.sg");
    symlink("script", &link).unwrap();
    assert!(fmt(&[], &link).status.success());
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("script"));
    assert_eq!(dir.read("script"), "#!/usr/bin/env sugu\nfn main() {}\n");
    let mode = fs::metadata(&script).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
}

#[test]
fn arrays_distinguish_literals_indices_and_comparisons() {
    let dir = Folder::new("arrays");
    dir.write(
        "main.sg",
        "fn main(){let a:Array < Array<Int>>=[[1,\n2,],[]]\na [0][ 1 ]=3\nlet Array=0\nprint(a[0][1]>0,Array<1)}",
    );
    let path = dir.0.join("main.sg");
    let result = fmt(&[], &path);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        dir.read("main.sg"),
        "fn main() {\n    let a: Array<Array<Int>> = [[1, 2], []]\n    a[0][1] = 3\n    let Array = 0\n    print(a[0][1] > 0, Array < 1)\n}\n"
    );
    assert!(fmt(&["--check"], &path).status.success());
}

#[test]
fn results_keep_nested_type_arguments_together_and_patterns_parseable() {
    let dir = Folder::new("results");
    dir.write(
        "main.sg",
        "fn read(input:Result < Int,Result<Array<String>,String>>,fallback:Option<Result<Array<Int>,String>>)->Result<Int,String>{\nmatch input {\nOk( // the byte\nvalue)=>return Ok(value)\nErr(reason)=>return Ok(try next())\n}}",
    );
    let path = dir.0.join("main.sg");
    let result = fmt(&[], &path);
    assert!(result.status.success(), "{result:?}");
    let out = dir.read("main.sg");
    assert!(
        out.contains("    input: Result<Int, Result<Array<String>, String>>,\n"),
        "{out}"
    );
    assert!(
        out.contains("fallback: Option<Result<Array<Int>, String>>,"),
        "{out}"
    );
    assert!(
        out.contains("Err(reason) => return Ok(try next())"),
        "{out}"
    );
    assert!(fmt(&["--check"], &path).status.success());
}

#[test]
fn the_interface_of_a_host_module_can_be_formatted() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("image.sg");
    std::fs::write(
        &file,
        "/// Kept.\nmove   struct Image\nfn width( image:&Image )->Int",
    )
    .unwrap();
    let laid_out = "/// Kept.\nmove struct Image\n\nfn width(image: &Image) -> Int\n";
    assert!(fmt(&[], &file).status.success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), laid_out);
    // A mistake is still described as one in a program.
    std::fs::write(&file, "fn width(image: &Image) -> Int {").unwrap();
    assert!(!fmt(&[], &file).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_examples_are_formatted() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let check = fmt(&["--check"], &examples);
    assert!(check.status.success(), "{check:?}");
}

#[test]
fn a_field_of_each_element_keeps_its_space() {
    let dir = Folder::new("selector");
    dir.write(
        "a.sg",
        "fn f(xs: &mut Array<P>) {\nArray#sortBy(&mut xs,by:.a . b)\nArray#sortBy(&mut xs,.a)\n}\n",
    );
    assert!(fmt(&[], &dir.0.join("a.sg")).status.success());
    assert_eq!(
        dir.read("a.sg"),
        "fn f(xs: &mut Array<P>) {\n    Array#sortBy(&mut xs, by: .a.b)\n    Array#sortBy(&mut xs, .a)\n}\n"
    );
}
