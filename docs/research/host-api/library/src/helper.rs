//! The helper process: checks and runs plugins away from the app. The app
//! starts it on first use by running its own executable again.
//!
//! FAKE: nothing restricts the helper's system calls yet. The interpreter
//! offers plugins no way to make one, but a bug in it would. The real helper
//! needs the per-platform sandbox in `plugin-format.md`.

use std::collections::HashMap;
use std::os::fd::FromRawFd;
use std::os::unix::net::UnixStream;

use sugu::interp::{self, Env, Trap};
use sugu::ir::{Callee, HostSig, Program, Rvalue, Stmt, Ty};
use sugu::{CompileError, Value};

use crate::wire::Message;

/// Set for the helper so [`helper`] knows which process it is in. Its value
/// is the memory limit in bytes.
pub const HELPER_ENV: &str = "SUGU_PLUGIN_HELPER";

// App to helper.
pub const LOAD: u8 = 1;
pub const UNLOAD: u8 = 2;
pub const CALL: u8 = 3;
pub const REPLY: u8 = 4;
pub const REPLY_ERROR: u8 = 5;
// Helper to app.
pub const LOADED: u8 = 10;
pub const REFUSED: u8 = 11;
pub const SERVICE: u8 = 12;
pub const DONE: u8 = 13;
pub const FAILED: u8 = 14;

/// Call this first in `main`. In the app it returns at once. In the helper,
/// which is this same program started again, it runs plugins and never returns.
pub fn helper() {
    let Ok(limit) = std::env::var(HELPER_ENV) else {
        return;
    };
    let limit = limit.parse().unwrap_or(64 << 20);
    // SAFETY: plain system calls. Descriptor 0 is the socket the app passed
    // as standard input, and nothing else in this process uses it.
    let app = unsafe {
        let limit = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        libc::setrlimit(libc::RLIMIT_DATA, &limit);
        UnixStream::from_raw_fd(0)
    };
    // An error means the app is gone.
    let _ = serve(&app);
    std::process::exit(0);
}

/// How many of a program's first host functions are the faked text functions.
/// The app's services follow, in interface order.
const TEXT_FUNCTIONS: usize = 5;

fn serve(app: &UnixStream) -> std::io::Result<()> {
    let mut plugins: HashMap<String, Program> = HashMap::new();
    loop {
        let mut message = Message::receive(app)?;
        match message.tag {
            LOAD => {
                let id = message.read_text()?;
                match load(&mut message)? {
                    Ok(program) => {
                        plugins.insert(id, program);
                        Message::new(LOADED).send(app)?;
                    }
                    Err(why) => Message::new(REFUSED).text(&why).send(app)?,
                }
            }
            UNLOAD => {
                plugins.remove(&message.read_text()?);
            }
            CALL => {
                let id = message.read_text()?;
                let entry = message.read_text()?;
                let fuel = message.read_int()?;
                let args = message.read_values()?;
                run(app, &plugins[&id], &entry, fuel, args)?.send(app)?;
            }
            _ => return Ok(()),
        }
    }
}

/// Compiles a plugin and checks what each entry reaches, before any of it runs.
fn load(message: &mut Message) -> std::io::Result<Result<Program, String>> {
    let source = message.read_text()?;
    let mut hosts = text_functions().to_vec();
    let mut permissions = Vec::new();
    for _ in 0..message.read_int()? {
        let name = message.read_text()?;
        permissions.push(message.read_text()?);
        let ret = ty(&message.read_text()?);
        let params = message
            .read_text()?
            .split_whitespace()
            .filter_map(ty)
            .collect();
        hosts.push(HostSig { name, params, ret });
    }
    let declared = message.read_text()?;
    let program = match sugu::compile(&source, &hosts, false) {
        Ok(program) => program,
        Err(CompileError::Source(errors)) => return Ok(Err(errors[0].to_string())),
        Err(error) => return Ok(Err(error.to_string())),
    };
    for _ in 0..message.read_int()? {
        let entry = message.read_text()?;
        let ret = ty(&message.read_text()?);
        let params: Vec<Ty> = message
            .read_text()?
            .split_whitespace()
            .filter_map(ty)
            .collect();
        let allowed = message.read_text()?;
        let Some(start) = program.functions.iter().position(|f| f.name == entry) else {
            return Ok(Err(format!("it has no function `{entry}`")));
        };
        let function = &program.functions[start];
        if !function.locals[..function.param_count]
            .iter()
            .map(|l| l.ty)
            .eq(params)
            || function.ret != ret
        {
            return Ok(Err(format!(
                "`{entry}` does not have the type this app expects"
            )));
        }
        for (service, path) in reaches(&program, start) {
            let Some(service) = service.checked_sub(TEXT_FUNCTIONS) else {
                continue;
            };
            let needed = &permissions[service];
            let has = |list: &str| list.split_whitespace().any(|name| name == needed);
            if !has(&declared) {
                return Ok(Err(format!(
                    "{path} uses {needed}, which the plugin does not declare"
                )));
            }
            if !has(&allowed) {
                return Ok(Err(format!(
                    "{path} uses {needed}, which this app does not allow there"
                )));
            }
        }
    }
    Ok(Ok(program))
}

fn ty(name: &str) -> Option<Ty> {
    match name {
        "Int" => Some(Ty::Int),
        "Bool" => Some(Ty::Bool),
        "String" => Some(Ty::String),
        _ => None,
    }
}

/// Every host function reachable from `start`, with the calls that lead there.
/// This is the permission report of `permissions.md`, on today's IR.
fn reaches(program: &Program, start: usize) -> Vec<(usize, String)> {
    fn calls(body: &[Stmt], found: &mut Vec<Callee>) {
        for stmt in body {
            match stmt {
                Stmt::Assign {
                    value: Rvalue::Call { callee, .. },
                    ..
                }
                | Stmt::Call { callee, .. } => found.push(*callee),
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    calls(then_body, found);
                    calls(else_body, found);
                }
                Stmt::Loop(body) => calls(body, found),
                _ => {}
            }
        }
    }
    let mut seen = vec![false; program.functions.len()];
    let mut queue = vec![(start, program.functions[start].name.clone())];
    let mut found: Vec<(usize, String)> = Vec::new();
    while let Some((function, path)) = queue.pop() {
        if std::mem::replace(&mut seen[function], true) {
            continue;
        }
        let mut callees = Vec::new();
        calls(&program.functions[function].body, &mut callees);
        for callee in callees {
            match callee {
                Callee::Fn(id) => {
                    queue.push((id, format!("{path} -> {}", program.functions[id].name)))
                }
                Callee::Host(id) if found.iter().all(|(seen, _)| *seen != id) => {
                    found.push((id, format!("{path} -> {}", program.hosts[id].name)));
                }
                Callee::Host(_) => {}
            }
        }
    }
    found
}

/// Runs one entry. Host services go to the app, which answers before the
/// plugin continues.
fn run(
    app: &UnixStream,
    program: &Program,
    entry: &str,
    fuel: u64,
    args: Vec<Value>,
) -> std::io::Result<Message> {
    let entry = program
        .functions
        .iter()
        .position(|f| f.name == entry)
        .expect("checked when loaded");
    let mut lost = None;
    let mut host = |id: usize, args: Vec<interp::Value>| -> Result<Option<interp::Value>, String> {
        let Some(service) = id.checked_sub(TEXT_FUNCTIONS) else {
            return text_function(id, &args);
        };
        let args: Vec<Value> = args.into_iter().map(from_interp).collect();
        let ask = || -> std::io::Result<Result<Option<Value>, String>> {
            Message::new(SERVICE)
                .int(service as u64)
                .values(&args)
                .send(app)?;
            let mut reply = Message::receive(app)?;
            Ok(if reply.tag == REPLY {
                Ok(reply.read_value()?)
            } else {
                Err(reply.read_text()?)
            })
        };
        match ask() {
            Ok(reply) => reply.map(|value| value.map(into_interp)),
            Err(error) => {
                lost = Some(error);
                Err("the app is gone".into())
            }
        }
    };
    // `print` has nowhere to go: a plugin's log is a permission the
    // interface would have to offer.
    let mut out = std::io::sink();
    let args = args.into_iter().map(into_interp).collect();
    let result = interp::call(
        program,
        entry,
        args,
        Env {
            out: &mut out,
            host: &mut host,
            fuel: Some(fuel),
        },
    );
    if let Some(error) = lost {
        return Err(error);
    }
    let failed = |message: String| Message::new(FAILED).text(&message);
    Ok(match result {
        Ok(value) => Message::new(DONE).value(value.map(from_interp).as_ref()),
        Err(Trap::Panic { message, span }) => failed(format!("{message} at line {}", span.line)),
        Err(Trap::OutOfFuel) => failed("it ran for too long".into()),
        Err(Trap::Host { message, span, .. }) => failed(format!("{message} at line {}", span.line)),
        Err(Trap::Output(error)) => return Err(error),
    })
}

fn into_interp(value: Value) -> interp::Value {
    match value {
        Value::Int(n) => interp::Value::Int(n),
        Value::Bool(b) => interp::Value::Bool(b),
        Value::String(s) => interp::Value::Str(s.into()),
    }
}

fn from_interp(value: interp::Value) -> Value {
    match value {
        interp::Value::Int(n) => Value::Int(n),
        interp::Value::Bool(b) => Value::Bool(b),
        interp::Value::Str(s) => Value::String(s.to_string()),
    }
}

/// FAKE: the alpha has no string operations, so plugins get these five. A
/// real plugin would use Sugu's own strings and this would not exist.
fn text_functions() -> [HostSig; TEXT_FUNCTIONS] {
    let f = |name: &str, params: &[Ty], ret| HostSig {
        name: name.into(),
        params: params.into(),
        ret: Some(ret),
    };
    [
        f("textLength", &[Ty::String], Ty::Int),
        f("charAt", &[Ty::String, Ty::Int], Ty::Int),
        f("append", &[Ty::String, Ty::Int], Ty::String),
        f("textBefore", &[Ty::String, Ty::Int], Ty::String),
        f("intText", &[Ty::Int], Ty::String),
    ]
}

fn text_function(id: usize, args: &[interp::Value]) -> Result<Option<interp::Value>, String> {
    use interp::Value::{Int, Str};
    let text = |s: String| Str(s.into());
    Ok(Some(match (id, args) {
        (0, [Str(s)]) => Int(s.chars().count() as i32),
        (1, [Str(s), Int(at)]) => match s.chars().nth(*at as usize) {
            Some(c) => Int(c as i32),
            None => return Err("there is no character at that position".into()),
        },
        (2, [Str(s), Int(code)]) => match char::from_u32(*code as u32) {
            Some(c) => text(format!("{s}{c}")),
            None => return Err("that number is not a character".into()),
        },
        (3, [Str(s), Int(count)]) => text(s.chars().take(*count as usize).collect()),
        (4, [Int(n)]) => text(n.to_string()),
        _ => unreachable!("the checker matched the argument types"),
    }))
}
