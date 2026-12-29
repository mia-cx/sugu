//! PROTOTYPE: cases the editors do not reach, then the cost of one call.
//! Run from `docs/research/host-api` with `cargo run --release --bin checks`.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use sugu_host::{Host, Missing, Plugins, State};

type Draft = Vec<String>;

const INTERFACE: &str = include_str!("../editor.sg");

fn host(interface: &str) -> Host<Draft> {
    Host::new(interface)
        .bind("lineCount", |draft: &mut Draft, ()| Ok(draft.len() as i32))
        .bind("lineAt", |draft: &mut Draft, (row,): (i32,)| {
            draft
                .get(row as usize)
                .cloned()
                .ok_or("no such line".into())
        })
        .bind(
            "setLine",
            |draft: &mut Draft, (row, text): (i32, String)| {
                *draft.get_mut(row as usize).ok_or("no such line")? = text;
                Ok(())
            },
        )
}

fn check(what: &str, passed: bool) {
    println!("{} {what}", if passed { "ok   " } else { "FAIL " });
    if !passed {
        std::process::exit(1);
    }
}

fn upper(plugins: &mut Plugins<Draft>) -> Result<String, String> {
    plugins
        .run("command", "demo/case/upper", Vec::new(), &["a".into()])
        .map(|(_, out)| out)
        .map_err(|e| e.to_string())
}

fn main() {
    sugu_host::helper();
    let folder = std::env::temp_dir().join(format!("sugu-checks-{}", std::process::id()));
    copy(Path::new("plugins"), &folder);
    let open = || {
        host(INTERFACE)
            .open(&folder)
            .expect("the interface matches")
    };

    let refused = |interface: &str| host(interface).open(&folder).err().unwrap_or_default();
    check(
        "a permission without a sentence is refused",
        refused(&INTERFACE.replace("/// Read and change any line in the open file.", ""))
            .contains("say what this permission allows"),
    );
    check(
        "a function bound with another type is refused",
        refused(&INTERFACE.replace("lineAt(row: Int)", "lineAt(row: String)"))
            .contains("another type"),
    );
    check(
        "a declared function nobody bound is refused",
        refused(&format!("{INTERFACE}\nfn extra() needs {{FileEdit}}"))
            .contains("nothing is bound"),
    );

    let mut plugins = open();
    check(
        "missing: not installed",
        plugins.missing("demo/gone/fix") == Some(Missing::NotInstalled),
    );
    check(
        "missing: off",
        plugins.missing("demo/case/upper") == Some(Missing::Off),
    );
    let why = plugins.enable("demo/sneaky").unwrap_err();
    check(
        &format!("undeclared access is refused before running: {why}"),
        why.contains("sneak -> quietly -> setLine uses FileEdit"),
    );

    plugins.enable("demo/case").expect("it checks");
    check("it runs", upper(&mut plugins).as_deref() == Ok("A"));
    let me = std::process::id().to_string();
    let killed = Command::new("pkill")
        .args(["-KILL", "-P", &me, "checks"])
        .status()
        .expect("pkill runs");
    check("the helper was killed from outside", killed.success());
    println!("      first call after: {:?}", upper(&mut plugins));
    check(
        "the next call starts a new helper",
        upper(&mut plugins).as_deref() == Ok("A"),
    );

    let mut again = open();
    check(
        "enabled plugins stay on after a restart",
        upper(&mut again).as_deref() == Ok("A"),
    );
    let manifest = folder.join("case/plugin.json");
    let text = fs::read_to_string(&manifest).expect("it is there");
    fs::write(
        &manifest,
        text.replace("\"needs\": []", "\"needs\": [\"FileEdit\"]"),
    )
    .expect("it is writable");
    let mut updated = open();
    let case = |plugins: &Plugins<Draft>| {
        plugins
            .list()
            .iter()
            .find(|p| p.id == "demo/case")
            .expect("listed")
            .state
            .clone()
    };
    check(
        "an update that wants more is off until allowed",
        matches!(case(&updated), State::Stopped(_)),
    );
    updated.enable("demo/case").expect("the user allowed it");
    check("and on once allowed", case(&updated) == State::On);

    let started = Instant::now();
    let mut fresh = open();
    let listed = started.elapsed();
    let started = Instant::now();
    upper(&mut fresh).expect("it is on");
    println!(
        "reading the folder {listed:?}; first call, with starting the helper {:?}",
        started.elapsed()
    );
    const CALLS: u32 = 20_000;
    for _ in 0..5 {
        let started = Instant::now();
        for _ in 0..CALLS {
            upper(&mut fresh).expect("it is on");
        }
        println!(
            "sugu call {:.1} us",
            started.elapsed().as_secs_f64() * 1e6 / f64::from(CALLS)
        );
    }
    fresh.enable("demo/tidy").expect("it checks");
    for rows in [1_000, 10_000, 30_000] {
        let file = vec!["a line of ordinary text  ".to_string(); rows];
        let started = Instant::now();
        let result = fresh.run::<String>("command", "trim", file, &["".into()]);
        let result = result
            .map(|(file, _)| file[rows - 1].clone())
            .map_err(|e| e.to_string());
        println!(
            "trim {rows} lines, three calls into the app each: {:?} {result:?}",
            started.elapsed()
        );
    }
    fs::remove_dir_all(&folder).expect("this program made it");
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the temporary folder is writable");
    for entry in fs::read_dir(from)
        .expect("run this from docs/research/host-api")
        .flatten()
    {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else if entry.file_name() != "enabled.txt" {
            fs::copy(entry.path(), target).expect("the file copies");
        }
    }
}
