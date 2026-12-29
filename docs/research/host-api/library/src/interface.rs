//! Reads the host's interface: Sugu text that says where plugins fit and what
//! they may touch. FAKE: the compiler should read this file. `point`,
//! `permission`, `interface` and `needs` are not in the alpha, so this is a
//! line-based reader for the few forms the prototype uses.

use sugu::Value;

/// The types a call takes and returns, by Sugu name.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub params: Vec<String>,
    pub ret: Option<String>,
}

pub struct Service {
    pub name: String,
    pub signature: Signature,
    pub permission: String,
}

pub struct Point {
    pub name: String,
    pub signature: Signature,
    /// The permissions a plugin may use here.
    pub allows: Vec<String>,
}

pub struct Permission {
    pub name: String,
    /// What the user reads before turning a plugin on.
    pub meaning: String,
}

#[derive(Default)]
pub struct Interface {
    pub name: String,
    pub points: Vec<Point>,
    pub services: Vec<Service>,
    pub permissions: Vec<Permission>,
}

impl Interface {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut interface = Interface::default();
        let mut docs: Vec<&str> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            let at = |message: &str| format!("host interface, line {}: {message}", number + 1);
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            match word {
                "" => {}
                "///" => {
                    docs.push(rest);
                    continue;
                }
                "interface" => interface.name = rest.into(),
                "permission" => {
                    if docs.is_empty() {
                        return Err(at(
                            "say what this permission allows in a `///` line above it",
                        ));
                    }
                    let meaning = docs.join(" ").trim_end_matches('.').into();
                    interface.permissions.push(Permission {
                        name: rest.into(),
                        meaning,
                    });
                }
                "point" => {
                    let (name, kind) = rest
                        .split_once(": fn")
                        .ok_or_else(|| at("expected `point name: fn(...)`"))?;
                    let (signature, allows) =
                        signature(kind).ok_or_else(|| at("cannot read this type"))?;
                    interface.points.push(Point {
                        name: name.into(),
                        signature,
                        allows,
                    });
                }
                "fn" => {
                    let open = rest.find('(').ok_or_else(|| at("expected `(`"))?;
                    let (signature, mut needs) =
                        signature(&rest[open..]).ok_or_else(|| at("cannot read this type"))?;
                    if needs.len() != 1 {
                        return Err(at("a host function needs exactly one permission"));
                    }
                    let permission = needs.remove(0);
                    interface.services.push(Service {
                        name: rest[..open].into(),
                        signature,
                        permission,
                    });
                }
                _ => return Err(at("expected `interface`, `permission`, `fn` or `point`")),
            }
            docs.clear();
        }
        let known = |name: &String| interface.permissions.iter().any(|p| p.name == *name);
        let mut used = interface
            .points
            .iter()
            .flat_map(|p| &p.allows)
            .chain(interface.services.iter().map(|s| &s.permission));
        match used.find(|name| !known(name)) {
            Some(name) => Err(format!(
                "host interface: `{name}` is not declared with `permission {name}`"
            )),
            None => Ok(interface),
        }
    }

    pub fn point(&self, name: &str) -> Option<&Point> {
        self.points.iter().find(|p| p.name == name)
    }

    /// The sentence a user reads for a permission.
    pub fn meaning<'a>(&'a self, permission: &'a str) -> &'a str {
        self.permissions
            .iter()
            .find(|p| p.name == permission)
            .map_or(permission, |p| &p.meaning)
    }
}

/// Reads `(a: Int, b: String) -> Bool needs {X, Y}`.
fn signature(text: &str) -> Option<(Signature, Vec<String>)> {
    let (params, rest) = text.strip_prefix('(')?.split_once(')')?;
    let params = params
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| type_name(p.split_once(':')?.1))
        .collect::<Option<_>>()?;
    let (ret, needs) = match rest.split_once("needs") {
        Some((ret, needs)) => (ret, needs.trim().strip_prefix('{')?.strip_suffix('}')?),
        None => (rest, ""),
    };
    let ret = match ret.trim() {
        "" => None,
        ret => Some(type_name(ret.strip_prefix("->")?)?),
    };
    let needs = needs
        .split(',')
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    Some((Signature { params, ret }, needs))
}

fn type_name(text: &str) -> Option<String> {
    let name = text.trim();
    matches!(name, "Int" | "Bool" | "String").then(|| name.into())
}

pub fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Int(_) => "Int",
        Value::Bool(_) => "Bool",
        Value::String(_) => "String",
    }
}

impl Signature {
    pub fn accepts(&self, args: &[Value]) -> bool {
        self.params
            .iter()
            .map(String::as_str)
            .eq(args.iter().map(type_of))
    }

    pub fn returns(&self, value: Option<&Value>) -> bool {
        self.ret.as_deref() == value.map(type_of)
    }
}
