//! PROTOTYPE: Lua plugins for kibi through `mlua`, with the same features as
//! `plugins_sugu.rs`. One Lua state per plugin, so each has its own memory
//! limit and can be freed alone.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use mlua::{
    Function, HookTriggers, Lua, LuaOptions, StdLib, Table, VmState, chunk::ChunkMode, debug::Debug,
};

use crate::editor::Draft;

const FOLDER: &str = env!("PLUGIN_FOLDER");
const ENABLED: &str = "enabled.txt";
const MEMORY_LIMIT: usize = 64 << 20;
const STEP_LIMIT: u32 = 10_000_000;
const HOOK_EVERY: u32 = 10_000;
const TIME_LIMIT: Duration = Duration::from_secs(1);
const STRIKES: usize = 3;
const STRIKE_WINDOW: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub struct Plugin {
    /// The state and the table the file returned, while on.
    on: Option<(Lua, Table)>,
    why: Option<String>,
    strikes: Vec<Instant>,
}

pub type Plugins = BTreeMap<String, Plugin>;

pub fn open() -> Result<Plugins, String> {
    let mut plugins = Plugins::new();
    // No folder yet means no plugins.
    let Ok(entries) = std::fs::read_dir(FOLDER) else { return Ok(plugins) };
    for path in entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "lua"))
    {
        plugins.insert(
            path.file_stem().unwrap_or_default().to_string_lossy().into(),
            Plugin::default(),
        );
    }
    for line in std::fs::read_to_string(Path::new(FOLDER).join(ENABLED)).unwrap_or_default().lines()
    {
        let (id, granted) = line.split_once(' ').unwrap_or((line, ""));
        let Some(plugin) = plugins.get_mut(id) else { continue };
        match start(id) {
            Ok((_, table)) if needs_edit(&table) && granted != "FileEdit" => {
                plugin.why = Some("it now wants more access. Turn it on again to allow that".into())
            }
            Ok(on) => plugin.on = Some(on),
            Err(why) => plugin.why = Some(why),
        }
    }
    Ok(plugins)
}

fn save(plugins: &Plugins) {
    let on = plugins.iter().filter_map(|(id, plugin)| Some((id, &plugin.on.as_ref()?.1)));
    let lines: String = on
        .map(|(id, table)| format!("{id} {}\n", if needs_edit(table) { "FileEdit" } else { "" }))
        .collect();
    // A read-only folder still works for this run.
    drop(std::fs::write(Path::new(FOLDER).join(ENABLED), lines));
}

/// The first line of a Lua error, without the stack trace.
fn message(error: &mlua::Error) -> String {
    match error {
        mlua::Error::CallbackError { cause, .. } => message(cause),
        error => error
            .to_string()
            .lines()
            .next()
            .unwrap_or_default()
            .trim_start_matches("runtime error: ")
            .into(),
    }
}

/// Limits one run of plugin code.
fn limited<R>(lua: &Lua, run: impl FnOnce() -> mlua::Result<R>) -> Result<R, String> {
    let (steps, deadline) = (Cell::new(0), Instant::now() + TIME_LIMIT);
    let hook = move |_: &Lua, _: &Debug<'_>| {
        steps.set(steps.get() + HOOK_EVERY);
        if steps.get() > STEP_LIMIT || Instant::now() > deadline {
            return Err(mlua::Error::runtime("it ran for too long"));
        }
        Ok(VmState::Continue)
    };
    lua.set_hook(HookTriggers::new().every_nth_instruction(HOOK_EVERY), hook)
        .map_err(|e| message(&e))?;
    let result = run().map_err(|e| message(&e));
    lua.remove_hook();
    result
}

/// Runs the file, because its table says what it adds and needs.
fn start(id: &str) -> Result<(Lua, Table), String> {
    let source =
        std::fs::read(Path::new(FOLDER).join(format!("{id}.lua"))).map_err(|e| e.to_string())?;
    let setup = || {
        let lua = Lua::new_with(
            StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8,
            LuaOptions::default(),
        )?;
        lua.set_memory_limit(MEMORY_LIMIT)?;
        for name in ["dofile", "loadfile", "load", "print", "warn", "collectgarbage", "require"] {
            lua.globals().raw_remove(name)?;
        }
        Ok(lua)
    };
    let lua = setup().map_err(|e: mlua::Error| message(&e))?;
    // Text mode refuses bytecode, which can crash the interpreter.
    let table =
        limited(&lua, || lua.load(source).set_name(id).set_mode(ChunkMode::Text).eval::<Table>())?;
    Ok((lua, table))
}

fn needs_edit(table: &Table) -> bool {
    let needs = table.get::<Vec<String>>("needs").unwrap_or_default();
    needs.iter().any(|need| need == "FileEdit")
}

fn names(table: &Table, point: &str) -> Vec<String> {
    let Ok(functions) = table.get::<Table>(point) else { return Vec::new() };
    let mut names: Vec<String> =
        functions.pairs::<String, Function>().flatten().map(|(name, _)| name).collect();
    names.sort();
    names
}

/// Finds `tidy/trim`, or `trim` when only one enabled plugin has it.
fn find(plugins: &Plugins, point: &str, id: &str) -> Option<(String, Function)> {
    let (owner, name) = id.rsplit_once('/').map_or((None, id), |(owner, name)| (Some(owner), name));
    let on = plugins.iter().filter(|(id, _)| owner.is_none_or(|owner| owner == *id));
    let mut found = on.filter_map(|(id, plugin)| {
        let function = plugin.on.as_ref()?.1.get::<Table>(point).ok()?.get(name).ok()?;
        Some((id.clone(), function))
    });
    found.next().filter(|_| found.next().is_none())
}

fn run(
    plugins: &mut Plugins,
    owner: &str,
    function: &Function,
    draft: Draft,
    line: &str,
    edit: bool,
) -> Result<(Draft, String), String> {
    let plugin = plugins.get_mut(owner).ok_or("it is not installed")?;
    let (lua, table) = plugin.on.as_ref().ok_or("it is off")?;
    let draft = RefCell::new(draft);
    let allowed = edit && needs_edit(table);
    let check = move || {
        if allowed { Ok(()) } else { Err(mlua::Error::runtime("FileEdit was not granted here")) }
    };
    // Scoped functions stop working when the call ends, so a plugin cannot keep the draft.
    let result = limited(lua, || {
        lua.scope(|scope| {
            let globals = lua.globals();
            globals.set(
                "lineCount",
                scope.create_function(|_, ()| check().map(|()| draft.borrow().count()))?,
            )?;
            let line_at = |_: &Lua, row| {
                check().and_then(|()| draft.borrow().line(row).map_err(mlua::Error::runtime))
            };
            globals.set("lineAt", scope.create_function(line_at)?)?;
            let set_line = |_: &Lua, (row, text)| {
                check()
                    .and_then(|()| draft.borrow_mut().set(row, text).map_err(mlua::Error::runtime))
            };
            globals.set("setLine", scope.create_function(set_line)?)?;
            function.call::<String>(line)
        })
    });
    let mut why = match result {
        Ok(out) => return Ok((draft.into_inner(), out)),
        Err(why) => why,
    };
    plugin.strikes.retain(|at| at.elapsed() < STRIKE_WINDOW);
    plugin.strikes.push(Instant::now());
    if plugin.strikes.len() >= STRIKES {
        why += &format!(". Turned off after {STRIKES} failures");
        plugin.on = None;
        plugin.why = Some(why.clone());
        save(plugins);
    }
    Err(format!("{owner}: {why}"))
}

pub fn command(
    plugins: &mut Plugins,
    id: &str,
    draft: Draft,
    line: &str,
) -> Result<(Draft, String), String> {
    let (owner, function) = find(plugins, "command", id)
        .ok_or(format!("{id}: no enabled plugin has this, or several do"))?;
    run(plugins, &owner, &function, draft, line, true)
}

pub fn status(plugins: &mut Plugins, line: &str) -> (String, Option<String>) {
    let on = plugins.iter().filter_map(|(id, plugin)| Some((id, &plugin.on.as_ref()?.1)));
    let all: Vec<String> = on
        .flat_map(|(id, table)| {
            names(table, "status").into_iter().map(move |name| format!("{id}/{name}"))
        })
        .collect();
    let (mut text, mut error) = (String::new(), None);
    for id in all {
        let Some((owner, function)) = find(plugins, "status", &id) else { continue };
        match run(plugins, &owner, &function, Draft::default(), line, false) {
            Ok((_, out)) => text += &format!(" {}: {out}", id.rsplit('/').next().unwrap_or(&id)),
            Err(why) => error = Some(why),
        }
    }
    (text, error)
}

pub fn missing(plugins: &Plugins, id: &str) -> Option<&'static str> {
    let Some(plugin) = id.rsplit_once('/').and_then(|(owner, _)| plugins.get(owner)) else {
        return Some("is not installed");
    };
    match (&plugin.on, &plugin.why) {
        (None, Some(_)) => Some("was stopped"),
        (None, None) => Some("is turned off"),
        (Some(_), _) => find(plugins, "command", id).is_none().then_some("is not installed"),
    }
}

fn describe(id: &str, plugin: &Plugin) -> String {
    // Nothing but running the file can say what it adds.
    let table = plugin.on.as_ref().map_or_else(|| start(id), |on| Ok(on.clone()));
    let state = match (&plugin.on, &plugin.why) {
        (Some(_), _) => "on".into(),
        (None, Some(why)) => format!("stopped: {why}"),
        (None, None) => "off".into(),
    };
    // Dropping the state while its table is in use panics, so keep both.
    let (_lua, table) = match table {
        Ok(table) => table,
        Err(why) => return format!("{id} ({state})\n  {why}\n"),
    };
    let text = |key: &str| table.get::<String>(key).unwrap_or("?".into());
    let adds = ["command", "status"]
        .map(|point| names(&table, point).into_iter().map(move |name| format!("{point} {name}")));
    let adds: Vec<String> = adds.into_iter().flatten().collect();
    let touches = if needs_edit(&table) { EDIT } else { "Only what it is given" };
    format!(
        "{id} {} by {} ({state})\n  Adds: {}\n  Touches: {touches}\n",
        text("version"),
        text("author"),
        adds.join(", ")
    )
}

const EDIT: &str = "Read and change any line in the open file";

pub fn manage(plugins: &mut Plugins, line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words[..] {
        [] | ["list"] if plugins.is_empty() => format!("No plugins in {FOLDER}\n"),
        [] | ["list"] => plugins.iter().map(|(id, plugin)| describe(id, plugin)).collect(),
        ["enable", id, ref rest @ ..] => {
            let Some(plugin) = plugins.get_mut(id) else {
                return format!("{id} is not installed\n");
            };
            plugin.strikes.clear();
            match start(id) {
                Err(why) => format!("{id} stays off: {why}\n"),
                Ok((_, table)) if needs_edit(&table) && *rest != ["yes"] => {
                    format!("{id} will be able to:\n  {EDIT}\nTo allow this: enable {id} yes\n")
                }
                Ok(on) => {
                    (plugin.on, plugin.why) = (Some(on), None);
                    save(plugins);
                    format!("{id} is on\n")
                }
            }
        }
        ["disable", id] => {
            let Some(plugin) = plugins.get_mut(id) else {
                return format!("{id} is not installed\n");
            };
            (plugin.on, plugin.why) = (None, None);
            save(plugins);
            format!("{id} is off\n")
        }
        _ => "Try: list, enable NAME, disable NAME\n".into(),
    }
}
