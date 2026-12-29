//! PROTOTYPE, throwaway. What a host app links to support Sugu plugins, for
//! <https://github.com/mia-cx/sugu/issues/29>. `../../host-api.md` is the
//! write-up. Lines marked FAKE stand in for something the language or
//! toolchain lacks today.
//!
//! `D` is the host's draft: whatever a plugin may change. [`Plugins::run`]
//! takes one and gives it back only when the plugin succeeds.

mod c;
mod helper;
mod interface;
mod wire;

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tinyjson::JsonValue;

pub use helper::helper;
pub use sugu::Value;

use interface::{Interface, Signature};
use wire::Message;

/// What one plugin call may use. Every field has a default.
pub struct Limits {
    /// Interpreter steps per call.
    pub steps: u64,
    /// How long the app waits for one call, services included.
    pub time: Duration,
    /// Memory for the helper, shared by all plugins.
    pub memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            steps: 10_000_000,
            time: Duration::from_secs(1),
            memory: 64 << 20,
        }
    }
}

/// A plugin that fails this often within [`STRIKE_WINDOW`] is turned off.
const STRIKES: usize = 3;
const STRIKE_WINDOW: Duration = Duration::from_secs(5 * 60);

type Service<D> = Box<dyn FnMut(&mut D, Vec<Value>) -> Result<Option<Value>, String>>;

/// The host's side of the interface, before any plugin is read.
pub struct Host<D> {
    interface: Result<Interface, String>,
    services: BTreeMap<String, (Signature, Service<D>)>,
    limits: Limits,
}

impl<D> Host<D> {
    /// Starts from the host's interface, as Sugu text.
    pub fn new(interface: &str) -> Self {
        Host {
            interface: Interface::parse(interface),
            services: BTreeMap::new(),
            limits: Limits::default(),
        }
    }

    /// Supplies one function the interface declares.
    pub fn bind<A: Args, R: Return>(
        mut self,
        name: &str,
        mut f: impl FnMut(&mut D, A) -> Result<R, String> + 'static,
    ) -> Self {
        let signature = Signature {
            params: A::types(),
            ret: R::type_name(),
        };
        let service =
            move |draft: &mut D, args| f(draft, A::from_values(args)).map(Return::into_value);
        self.services
            .insert(name.into(), (signature, Box::new(service)));
        self
    }

    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Lists the plugins in `folder`. Runs none of them and starts no helper.
    /// Fails only when the interface and the bound functions disagree.
    pub fn open(mut self, folder: impl Into<PathBuf>) -> Result<Plugins<D>, String> {
        let interface = self.interface?;
        let mut services = Vec::new();
        for declared in &interface.services {
            let Some((signature, service)) = self.services.remove(&declared.name) else {
                return Err(format!(
                    "the interface declares `{}`, but nothing is bound to it",
                    declared.name
                ));
            };
            // The C interface has no types to compare.
            if !signature.params.iter().any(String::is_empty) && signature != declared.signature {
                return Err(format!(
                    "`{}` is bound to a function of another type",
                    declared.name
                ));
            }
            services.push(service);
        }
        if let Some(name) = self.services.keys().next() {
            return Err(format!(
                "`{name}` is bound, but the interface does not declare it"
            ));
        }
        let mut plugins = Plugins {
            interface,
            services,
            limits: self.limits,
            folder: folder.into(),
            plugins: Vec::new(),
            helper: None,
        };
        plugins.reload();
        Ok(plugins)
    }
}

/// Why a plugin cannot be used right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing {
    NotInstalled,
    Off,
    /// It failed too often, or this app refused it.
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    On,
    Off,
    /// Turned off by the library, with the reason to show.
    Stopped(String),
}

/// One row of a plugin list.
pub struct Plugin {
    pub id: String,
    pub version: String,
    pub author: String,
    /// What it can touch, as sentences from the host's interface. Empty means
    /// it only sees what it is given.
    pub touches: Vec<String>,
    pub state: State,
    pub adds: Vec<Contribution>,
    needs: Vec<String>,
    source: String,
    loaded: bool,
    failures: Vec<Instant>,
}

#[derive(Clone)]
pub struct Contribution {
    /// Full name, such as `demo/tidy/trim`. Save this in documents.
    pub id: String,
    pub point: String,
    pub title: String,
    entry: String,
}

/// A call that gave nothing back. The draft is gone and the host's own data
/// is as it was.
#[derive(Debug)]
pub struct Failure {
    pub plugin: String,
    pub message: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.plugin, self.message)
    }
}

struct Helper {
    process: Child,
    socket: UnixStream,
}

impl Drop for Helper {
    fn drop(&mut self) {
        // Already gone is fine. `wait` leaves no zombie behind.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The plugins of one app. Dropping it stops the helper.
pub struct Plugins<D> {
    interface: Interface,
    services: Vec<Service<D>>,
    limits: Limits,
    folder: PathBuf,
    plugins: Vec<Plugin>,
    helper: Option<Helper>,
}

impl<D> Plugins<D> {
    pub fn list(&self) -> &[Plugin] {
        &self.plugins
    }

    /// What enabled plugins add at `point`, in a stable order. Owned, so a loop
    /// over it can call [`Plugins::run`].
    pub fn at(&self, point: &str) -> Vec<Contribution> {
        let on = self.plugins.iter().filter(|p| p.state == State::On);
        let adds = on.flat_map(|p| &p.adds).filter(|c| c.point == point);
        adds.cloned().collect()
    }

    /// Why `id` cannot run, or `None` when it can. Ask for each plugin a
    /// document names.
    pub fn missing(&self, id: &str) -> Option<Missing> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.adds.iter().any(|c| c.id == id));
        match plugin.map(|p| &p.state) {
            None => Some(Missing::NotInstalled),
            Some(State::Off) => Some(Missing::Off),
            Some(State::Stopped(_)) => Some(Missing::Stopped),
            Some(State::On) => None,
        }
    }

    /// Runs one contribution on a draft. `id` may be its last part when only
    /// one enabled plugin has it. The draft comes back only on success; on
    /// failure it is dropped with every change the plugin made to it.
    pub fn run<R: Return>(
        &mut self,
        point: &str,
        id: &str,
        mut draft: D,
        args: &[Value],
    ) -> Result<(D, R), Failure> {
        let fail = |message: String| Failure {
            plugin: id.into(),
            message,
        };
        let short = |c: &Contribution| c.id == id || c.id.rsplit('/').next() == Some(id);
        let mut found = self.at(point).into_iter().filter(short);
        let Some(full) = found.next().map(|c| c.id) else {
            return Err(fail(match self.missing(id) {
                Some(Missing::Off) => "its plugin is off".into(),
                Some(Missing::Stopped) => "its plugin was stopped".into(),
                _ => "no enabled plugin has this".into(),
            }));
        };
        if found.next().is_some() {
            return Err(fail(
                "more than one plugin has this. Use the full name".into(),
            ));
        }
        let index = self
            .plugins
            .iter()
            .position(|p| p.adds.iter().any(|c| c.id == full))
            .expect("just found");
        let signature = &self
            .interface
            .point(point)
            .expect("checked when read")
            .signature;
        if !signature.accepts(args) {
            return Err(fail(format!(
                "this app called `{point}` with the wrong types"
            )));
        }
        self.load(index).map_err(fail)?;
        let result = self.call(index, &full, &mut draft, args);
        match result {
            Ok(value)
                if self
                    .interface
                    .point(point)
                    .expect("checked when read")
                    .signature
                    .returns(value.as_ref()) =>
            {
                Ok((
                    draft,
                    R::from_value(value)
                        .ok_or_else(|| fail("this app expected another type".into()))?,
                ))
            }
            Ok(_) => Err(fail("it returned the wrong type".into())),
            Err(message) => Err(fail(self.strike(index, message))),
        }
    }

    /// Turns a plugin on. Doing so is the user's consent to everything in
    /// [`Plugin::touches`], so show that first. Checks the code before saving.
    pub fn enable(&mut self, id: &str) -> Result<(), String> {
        let index = self
            .plugins
            .iter()
            .position(|p| p.id == id)
            .ok_or("no such plugin")?;
        if let State::Stopped(why) = &self.plugins[index].state
            && self.plugins[index].adds.is_empty()
        {
            return Err(why.clone());
        }
        self.plugins[index].failures.clear();
        let checked = self.load(index);
        self.plugins[index].state = match &checked {
            Ok(()) => State::On,
            Err(why) => State::Stopped(why.clone()),
        };
        self.retire();
        self.save();
        checked
    }

    /// Turns a plugin off and frees it. The helper stops with the last one.
    pub fn disable(&mut self, id: &str) {
        if let Some(index) = self.plugins.iter().position(|p| p.id == id) {
            self.stop(index, State::Off);
            self.save();
        }
    }

    /// The ready-made screen for an app without an interface toolkit: takes
    /// what the user typed and returns text to show. Works for a prompt, a
    /// game console, or `myserver plugins ...`.
    pub fn manage(&mut self, line: &str) -> String {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            [] | ["list"] => {
                if self.plugins.is_empty() {
                    return format!("No plugins in {}\n", self.folder.display());
                }
                self.plugins.iter().map(|p| self.describe(p)).collect()
            }
            ["enable", id, ref rest @ ..] => {
                let Some(plugin) = self.plugins.iter().find(|p| p.id == id) else {
                    return format!("{id} is not installed\n");
                };
                if !plugin.touches.is_empty() && *rest != ["yes"] {
                    let touches: String =
                        plugin.touches.iter().map(|t| format!("  {t}\n")).collect();
                    return format!(
                        "{id} will be able to:\n{touches}To allow this: enable {id} yes\n"
                    );
                }
                match self.enable(id) {
                    Ok(()) => format!("{id} is on\n"),
                    Err(why) => format!("{id} stays off: {why}\n"),
                }
            }
            ["disable", id] => {
                self.disable(id);
                format!("{id} is off\n")
            }
            ["reload"] => {
                self.reload();
                self.manage("list")
            }
            _ => "Try: list, enable NAME, disable NAME, reload\n".into(),
        }
    }

    /// Reads the folder again, for a plugin added or edited while running.
    pub fn reload(&mut self) {
        self.helper = None;
        self.plugins = read_folder(&self.folder, &self.interface);
    }

    fn describe(&self, plugin: &Plugin) -> String {
        let state = match &plugin.state {
            State::On => "on".into(),
            State::Off => "off".into(),
            State::Stopped(why) => format!("stopped: {why}"),
        };
        let adds: Vec<String> = plugin
            .adds
            .iter()
            .map(|c| format!("{} {}", c.point, c.id.rsplit('/').next().unwrap_or(&c.id)))
            .collect();
        let touches = if plugin.touches.is_empty() {
            "Only what it is given".into()
        } else {
            plugin.touches.join("; ")
        };
        format!(
            "{} {} by {} ({state})\n  Adds: {}\n  Touches: {touches}\n",
            plugin.id,
            plugin.version,
            plugin.author,
            adds.join(", ")
        )
    }

    fn save(&self) {
        let on = self.plugins.iter().filter(|p| p.state == State::On);
        let lines: String = on
            .map(|p| format!("{} {}\n", p.id, p.needs.join(" ")))
            .collect();
        // A read-only folder still works for this run.
        let _ = std::fs::write(self.folder.join(ENABLED), lines);
    }

    fn stop(&mut self, index: usize, state: State) {
        let plugin = &mut self.plugins[index];
        plugin.state = state;
        if std::mem::take(&mut plugin.loaded)
            && let Some(helper) = &self.helper
        {
            // A dead helper is noticed by the next call.
            let _ = Message::new(helper::UNLOAD)
                .text(&plugin.id)
                .send(&helper.socket);
        }
        self.retire();
    }

    /// Stops the helper when no plugin is on.
    fn retire(&mut self) {
        if self.plugins.iter().all(|p| p.state != State::On) {
            self.lose_helper();
        }
    }

    fn lose_helper(&mut self) {
        self.helper = None;
        self.plugins.iter_mut().for_each(|p| p.loaded = false);
    }

    /// Records a failure and returns the message to show.
    fn strike(&mut self, index: usize, message: String) -> String {
        let plugin = &mut self.plugins[index];
        plugin.failures.retain(|at| at.elapsed() < STRIKE_WINDOW);
        plugin.failures.push(Instant::now());
        if plugin.failures.len() < STRIKES {
            return message;
        }
        let why = format!("{message}. Turned off after {STRIKES} failures");
        self.stop(index, State::Stopped(why.clone()));
        self.save();
        why
    }

    /// Starts the helper if needed and sends it the plugin to check.
    fn load(&mut self, index: usize) -> Result<(), String> {
        if self.helper.is_none() {
            self.helper = Some(
                start_helper(self.limits.memory)
                    .map_err(|e| format!("cannot start the plugin helper: {e}"))?,
            );
        }
        let plugin = &self.plugins[index];
        if plugin.loaded {
            return Ok(());
        }
        let mut message = Message::new(helper::LOAD)
            .text(&plugin.id)
            .text(&plugin.source)
            .int(self.interface.services.len() as u64);
        for service in &self.interface.services {
            let Signature { params, ret } = &service.signature;
            message = message
                .text(&service.name)
                .text(&service.permission)
                .text(ret.as_deref().unwrap_or(""))
                .text(&params.join(" "));
        }
        message = message
            .text(&plugin.needs.join(" "))
            .int(plugin.adds.len() as u64);
        for add in &plugin.adds {
            let point = self.interface.point(&add.point).expect("checked when read");
            let Signature { params, ret } = &point.signature;
            message = message
                .text(&add.entry)
                .text(ret.as_deref().unwrap_or(""))
                .text(&params.join(" "))
                .text(&point.allows.join(" "));
        }
        let mut reply = self.exchange(message, Instant::now() + self.limits.time)?;
        match reply.tag {
            helper::LOADED => {
                self.plugins[index].loaded = true;
                Ok(())
            }
            _ => Err(reply.read_text().unwrap_or_else(|e| e.to_string())),
        }
    }

    fn call(
        &mut self,
        index: usize,
        id: &str,
        draft: &mut D,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        let plugin = &self.plugins[index];
        let entry = &plugin
            .adds
            .iter()
            .find(|c| c.id == id)
            .expect("just found")
            .entry;
        let deadline = Instant::now() + self.limits.time;
        let mut message = Message::new(helper::CALL)
            .text(&plugin.id)
            .text(entry)
            .int(self.limits.steps)
            .values(args);
        loop {
            let mut reply = self.exchange(message, deadline)?;
            let bad = |e: io::Error| e.to_string();
            match reply.tag {
                helper::DONE => return reply.read_value().map_err(bad),
                helper::FAILED => return Err(reply.read_text().map_err(bad)?),
                helper::SERVICE => {
                    let service = reply.read_int().map_err(bad)? as usize;
                    let args = reply.read_values().map_err(bad)?;
                    message = match self.serve(index, service, draft, args) {
                        Ok(value) => Message::new(helper::REPLY).value(value.as_ref()),
                        Err(why) => Message::new(helper::REPLY_ERROR).text(&why),
                    };
                }
                _ => return Err("the plugin helper sent something unexpected".into()),
            }
        }
    }

    /// Answers one request. The helper is not trusted, so the grant and the
    /// types are checked again here.
    fn serve(
        &mut self,
        index: usize,
        service: usize,
        draft: &mut D,
        args: Vec<Value>,
    ) -> Result<Option<Value>, String> {
        let declared = self
            .interface
            .services
            .get(service)
            .ok_or("no such service")?;
        if !self.plugins[index].needs.contains(&declared.permission)
            || !declared.signature.accepts(&args)
        {
            return Err(format!("`{}` was not granted", declared.name));
        }
        let value = (self.services[service])(draft, args)?;
        if !declared.signature.returns(value.as_ref()) {
            return Err(format!(
                "this app returned the wrong type from `{}`",
                declared.name
            ));
        }
        Ok(value)
    }

    /// Sends one message and waits for the next. Losing the helper unloads
    /// every plugin; the next call starts a new one.
    fn exchange(&mut self, message: Message, deadline: Instant) -> Result<Message, String> {
        let socket = &self.helper.as_ref().expect("started by `load`").socket;
        // A zero timeout is an error, so wait at least a millisecond.
        let left = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        let reply = socket
            .set_read_timeout(Some(left))
            .and_then(|()| message.send(socket))
            .and_then(|()| Message::receive(socket));
        reply.map_err(|error| {
            self.lose_helper();
            match error.kind() {
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
                    "it took too long and was stopped".into()
                }
                _ => "it used too much memory or crashed".to_string(),
            }
        })
    }
}

fn start_helper(memory: u64) -> io::Result<Helper> {
    if std::env::var_os(helper::HELPER_ENV).is_some() {
        return Err(io::Error::other("call sugu_host::helper() first in main"));
    }
    let (socket, theirs) = UnixStream::pair()?;
    // FAKE: Linux and macOS only, and descriptors the app opened without
    // close-on-exec leak into the helper.
    let process = Command::new(std::env::current_exe()?)
        .env_clear()
        .env(helper::HELPER_ENV, memory.to_string())
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(Helper { process, socket })
}

/// Which plugins are on and what the user allowed, one per line.
const ENABLED: &str = "enabled.txt";

/// FAKE: a package is an unpacked folder. The real one is a `.sugupkg` archive
/// whose signature and digest are checked first (`plugin-format.md`).
fn read_folder(folder: &Path, interface: &Interface) -> Vec<Plugin> {
    // No folder yet means no plugins.
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let enabled = std::fs::read_to_string(folder.join(ENABLED)).unwrap_or_default();
    let packages = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let mut plugins: Vec<Plugin> = packages
        .map(|package| {
            let mut plugin = read_plugin(&package, interface).unwrap_or_else(|why| Plugin {
                id: package
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                version: "?".into(),
                author: "?".into(),
                touches: Vec::new(),
                state: State::Stopped(why),
                adds: Vec::new(),
                needs: Vec::new(),
                source: String::new(),
                loaded: false,
                failures: Vec::new(),
            });
            let granted = enabled
                .lines()
                .map(|line| line.split(' ').collect::<Vec<_>>())
                .find(|words| words[0] == plugin.id);
            if let Some(granted) = granted
                && plugin.state == State::Off
            {
                // An update that wants more has to be allowed again.
                let allowed = plugin
                    .needs
                    .iter()
                    .all(|need| granted.contains(&need.as_str()));
                plugin.state = if allowed {
                    State::On
                } else {
                    State::Stopped(
                        "it now wants more access. Turn it on again to allow that".into(),
                    )
                };
            }
            plugin
        })
        .collect();
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    plugins
}

fn read_plugin(package: &Path, interface: &Interface) -> Result<Plugin, String> {
    let read = |name: &str| {
        std::fs::read_to_string(package.join(name)).map_err(|e| format!("cannot read {name}: {e}"))
    };
    let json: JsonValue = read("plugin.json")?
        .parse()
        .map_err(|e| format!("plugin.json: {e}"))?;
    let object = json
        .get::<std::collections::HashMap<String, JsonValue>>()
        .ok_or("plugin.json is not an object")?;
    let text = |object: &std::collections::HashMap<String, JsonValue>, key: &str| {
        object
            .get(key)
            .and_then(|v| v.get::<String>())
            .cloned()
            .ok_or(format!("plugin.json has no `{key}`"))
    };
    let host = text(object, "host")?;
    if host != interface.name {
        return Err(format!("it is for {host}, and this is {}", interface.name));
    }
    let id = text(object, "id")?;
    let list = |key: &str| {
        object
            .get(key)
            .and_then(|v| v.get::<Vec<JsonValue>>())
            .ok_or(format!("plugin.json has no `{key}`"))
    };
    let needs: Vec<String> = list("needs")?
        .iter()
        .filter_map(|n| n.get::<String>().cloned())
        .collect();
    if let Some(unknown) = needs
        .iter()
        .find(|n| interface.permissions.iter().all(|p| p.name != **n))
    {
        return Err(format!("it needs {unknown}, which this app does not offer"));
    }
    // FAKE: the alpha has one file per program, so every entry is in `main.sg`.
    let source = read("main.sg")?;
    let mut adds = Vec::new();
    for add in list("contributions")? {
        let add = add.get().ok_or("a contribution is not an object")?;
        let point = text(add, "point")?;
        if interface.point(&point).is_none() {
            return Err(format!("it adds a `{point}`, which this app does not have"));
        }
        adds.push(Contribution {
            id: format!("{id}/{}", text(add, "id")?),
            point,
            title: text(add, "title")?,
            entry: text(add, "entry")?,
        });
    }
    let touches = needs
        .iter()
        .map(|n| interface.meaning(n).to_string())
        .collect();
    Ok(Plugin {
        version: text(object, "version")?,
        author: text(object, "author")?,
        id,
        touches,
        state: State::Off,
        adds,
        needs,
        source,
        loaded: false,
        failures: Vec::new(),
    })
}

/// A Rust type for a Sugu parameter.
pub trait Param: Sized {
    const TYPE: &'static str;
    fn from_value(value: Value) -> Option<Self>;
    fn into_value(self) -> Value;
}

macro_rules! param {
    ($rust:ty, $sugu:ident) => {
        impl Param for $rust {
            const TYPE: &'static str = stringify!($sugu);
            fn from_value(value: Value) -> Option<Self> {
                match value {
                    Value::$sugu(value) => Some(value),
                    _ => None,
                }
            }
            fn into_value(self) -> Value {
                Value::$sugu(self)
            }
        }
    };
}
param!(i32, Int);
param!(bool, Bool);
param!(String, String);

/// What a call gives back: a [`Param`], or `()` for nothing.
pub trait Return: Sized {
    fn type_name() -> Option<String>;
    fn from_value(value: Option<Value>) -> Option<Self>;
    fn into_value(self) -> Option<Value>;
}

impl<T: Param> Return for T {
    fn type_name() -> Option<String> {
        Some(T::TYPE.into())
    }
    fn from_value(value: Option<Value>) -> Option<Self> {
        value.and_then(T::from_value)
    }
    fn into_value(self) -> Option<Value> {
        Some(self.into_value())
    }
}

impl Return for () {
    fn type_name() -> Option<String> {
        None
    }
    fn from_value(value: Option<Value>) -> Option<Self> {
        value.is_none().then_some(())
    }
    fn into_value(self) -> Option<Value> {
        None
    }
}

/// The arguments of a bound function, as a tuple.
pub trait Args {
    fn types() -> Vec<String>;
    fn from_values(values: Vec<Value>) -> Self;
}

macro_rules! args {
    ($($arg:ident),*) => {
        impl<$($arg: Param),*> Args for ($($arg,)*) {
            fn types() -> Vec<String> {
                vec![$($arg::TYPE.into()),*]
            }
            #[allow(unused_mut, unused_variables, clippy::unused_unit)]
            fn from_values(values: Vec<Value>) -> Self {
                let mut values = values.into_iter();
                ($(values.next().and_then($arg::from_value).expect("checked against the interface"),)*)
            }
        }
    };
}
args!();
args!(A);
args!(A, B);
args!(A, B, C);
args!(A, B, C, E);

#[cfg(test)]
mod tests {
    use super::*;

    /// A helper taken over by a plugin can ask for anything.
    #[test]
    fn the_app_refuses_what_was_not_granted() {
        let host = Host::new(include_str!("../../editor.sg"))
            .bind("lineCount", |_: &mut bool, ()| Ok(1))
            .bind("lineAt", |_: &mut bool, (_,): (i32,)| Ok(String::new()))
            .bind("setLine", |changed: &mut bool, (_, _): (i32, String)| {
                *changed = true;
                Ok(())
            });
        let mut plugins = host.open("../plugins").unwrap();
        let index = |id: &str| plugins.plugins.iter().position(|p| p.id == id).unwrap();
        let (case, tidy) = (index("demo/case"), index("demo/tidy"));
        let set_line = plugins
            .interface
            .services
            .iter()
            .position(|s| s.name == "setLine")
            .unwrap();
        let args = || vec![Value::Int(0), "x".into()];
        let mut changed = false;
        assert!(plugins.serve(case, set_line, &mut changed, args()).is_err());
        assert!(
            plugins
                .serve(tidy, set_line, &mut changed, vec!["x".into()])
                .is_err()
        );
        assert!(!changed);
        plugins.serve(tidy, set_line, &mut changed, args()).unwrap();
        assert!(changed);
    }
}
