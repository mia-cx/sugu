//! A tree-walking interpreter for checked modules. It has no access to the machine:
//! files live in memory, and output goes to stdout. A step limit stops endless loops.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::Modules;
use crate::ast::{Expr, Func, Kind, Module, Param, Stmt, Ty};

const STEPS: u64 = 200_000_000;
const DEPTH: usize = 2_000;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// No result, or a variable that moved away.
    Unit,
    Int(i32),
    Bool(bool),
    Str(Rc<str>),
    Array(Vec<Value>),
    Struct(Vec<(&'static str, Value)>),
    Fn(String, &'static str),
}

/// Storage: a variable, then the fields and elements that lead into it.
#[derive(Clone)]
struct Place {
    root: Rc<RefCell<Value>>,
    path: Vec<Step>,
}

#[derive(Clone)]
enum Step {
    Field(&'static str),
    Index(usize),
}

impl Place {
    fn new(value: Value) -> Self {
        Place {
            root: Rc::new(RefCell::new(value)),
            path: vec![],
        }
    }

    fn with<T>(&self, use_it: impl FnOnce(&mut Value) -> T) -> Result<T, String> {
        let mut root = self.root.borrow_mut();
        let mut at = &mut *root;
        for step in &self.path {
            at = match (step, at) {
                (Step::Field(name), Value::Struct(fields)) => {
                    &mut fields
                        .iter_mut()
                        .find(|f| f.0 == *name)
                        .expect("checked field")
                        .1
                }
                (Step::Index(i), Value::Array(items)) => {
                    let length = items.len();
                    items
                        .get_mut(*i)
                        .ok_or(format!("index {i} is outside an array of {length}"))?
                }
                _ => return Err("this value moved away".into()),
            };
        }
        Ok(use_it(at))
    }

    fn step(mut self, step: Step) -> Self {
        self.path.push(step);
        self
    }
}

enum Flow {
    Next,
    Return(Value),
}

struct Frame {
    module: Rc<str>,
    vars: Vec<(&'static str, Place)>,
}

struct Machine<'m> {
    modules: &'m Modules,
    files: BTreeMap<String, Rc<str>>,
    steps: u64,
    depth: usize,
}

type Args<'e> = [(Option<&'static str>, Expr<'static>)];

pub fn run(modules: &Modules, module: &str) -> Result<(), String> {
    let f = modules
        .get(module)
        .and_then(|ast| ast.fns.iter().find(|f| f.name == "run"))
        .ok_or(format!("`{module}` has no function `run`"))?;
    let start = move || {
        let mut m = Machine {
            modules,
            files: BTreeMap::new(),
            steps: 0,
            depth: 0,
        };
        m.enter(module, f, vec![]).map(|_| ())
    };
    // Deep recursion in the program is deep recursion here.
    let stack = std::thread::Builder::new().stack_size(1 << 30);
    std::thread::scope(|s| stack.spawn_scoped(s, start).unwrap().join().unwrap())
}

impl<'m> Machine<'m> {
    fn module(&self, path: &str) -> &'m Module<'static> {
        &self.modules[path]
    }

    fn resolve(&self, frame: &Frame, alias: Option<&str>) -> String {
        let Some(alias) = alias else {
            return frame.module.to_string();
        };
        let imports = &self.module(&frame.module).imports;
        imports
            .iter()
            .find(|i| i.alias == alias)
            .expect("checked import")
            .path
            .clone()
    }

    fn enter(
        &mut self,
        module: &str,
        f: &'m Func<'static>,
        args: Vec<Place>,
    ) -> Result<Value, String> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err("call depth limit exceeded".into());
        }
        let vars = f.params.iter().map(|p| p.name).zip(args).collect();
        let mut frame = Frame {
            module: module.into(),
            vars,
        };
        let flow = self.block(&mut frame, &f.body);
        self.depth -= 1;
        match flow? {
            Flow::Return(value) => Ok(value),
            Flow::Next if f.ret.is_some() => {
                Err(format!("`{}` ended without returning a value", f.name))
            }
            Flow::Next => Ok(Value::Unit),
        }
    }

    fn block(&mut self, frame: &mut Frame, body: &'m [Stmt<'static>]) -> Result<Flow, String> {
        let depth = frame.vars.len();
        for s in body {
            if let Flow::Return(value) = self.stmt(frame, s)? {
                return Ok(Flow::Return(value));
            }
        }
        frame.vars.truncate(depth);
        Ok(Flow::Next)
    }

    fn stmt(&mut self, frame: &mut Frame, s: &'m Stmt<'static>) -> Result<Flow, String> {
        self.steps += 1;
        if self.steps > STEPS {
            return Err("step limit exceeded; is there an endless loop?".into());
        }
        match s {
            Stmt::Let { name, value, .. } => {
                let value = self.value(frame, value)?;
                frame.vars.push((name, Place::new(value)));
            }
            Stmt::Assign { place, value } => {
                let value = self.value(frame, value)?;
                self.place(frame, place)?.with(|slot| *slot = value)?;
            }
            Stmt::If { cond, then, other } => {
                let body = if self.truth(frame, cond)? {
                    then
                } else {
                    other
                };
                return self.block(frame, body);
            }
            Stmt::While { cond, body } => {
                while self.truth(frame, cond)? {
                    self.steps += 1;
                    if let Flow::Return(value) = self.block(frame, body)? {
                        return Ok(Flow::Return(value));
                    }
                    if self.steps > STEPS {
                        return Err("step limit exceeded; is there an endless loop?".into());
                    }
                }
            }
            Stmt::Return { value, .. } => {
                let value = value
                    .as_ref()
                    .map_or(Ok(Value::Unit), |v| self.value(frame, v))?;
                return Ok(Flow::Return(value));
            }
            Stmt::Expr(e) => {
                self.value(frame, e)?;
            }
        }
        Ok(Flow::Next)
    }

    fn truth(&mut self, frame: &mut Frame, e: &'m Expr<'static>) -> Result<bool, String> {
        Ok(self.value(frame, e)? == Value::Bool(true))
    }

    fn int(&mut self, frame: &mut Frame, e: &'m Expr<'static>) -> Result<i32, String> {
        match self.value(frame, e)? {
            Value::Int(i) => Ok(i),
            other => Err(format!("expected an Int, found {other:?}")),
        }
    }

    fn value(&mut self, frame: &mut Frame, e: &'m Expr<'static>) -> Result<Value, String> {
        let origin = frame.module.clone();
        let at = |message: &str| format!("{message} at {origin}:{}", e.line);
        Ok(match &e.kind {
            Kind::Int(i) => Value::Int(i32::try_from(*i).map_err(|_| at("integer overflow"))?),
            Kind::Bool(b) => Value::Bool(*b),
            Kind::Str(text) => Value::Str(unescape(text).into()),
            Kind::Name { module, name, .. }
                if module.is_some() || variable(frame, name).is_none() =>
            {
                Value::Fn(self.resolve(frame, *module), name)
            }
            Kind::Name { .. } | Kind::Field(..) | Kind::Index(..) => self
                .place(frame, e)?
                .with(|v| v.clone())
                .map_err(|m| at(&m))?,
            Kind::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|i| self.value(frame, i))
                    .collect::<Result<_, _>>()?,
            ),
            Kind::Call { callee, args } => self.call(frame, callee, args)?,
            Kind::Borrow { place, .. } => self.value(frame, place)?,
            Kind::Move(inner) => self
                .place(frame, inner)?
                .with(|v| std::mem::replace(v, Value::Unit))?,
            Kind::Neg(x) => Value::Int(
                self.int(frame, x)?
                    .checked_neg()
                    .ok_or_else(|| at("integer overflow"))?,
            ),
            Kind::Not(x) => Value::Bool(!self.truth(frame, x)?),
            Kind::Binary("and", a, b) => {
                Value::Bool(self.truth(frame, a)? && self.truth(frame, b)?)
            }
            Kind::Binary("or", a, b) => Value::Bool(self.truth(frame, a)? || self.truth(frame, b)?),
            Kind::Binary("==", a, b) => Value::Bool(self.value(frame, a)? == self.value(frame, b)?),
            Kind::Binary("!=", a, b) => Value::Bool(self.value(frame, a)? != self.value(frame, b)?),
            Kind::Binary(op, a, b) => {
                let (a, b) = (self.int(frame, a)?, self.int(frame, b)?);
                let result = match *op {
                    "<" => return Ok(Value::Bool(a < b)),
                    "<=" => return Ok(Value::Bool(a <= b)),
                    ">" => return Ok(Value::Bool(a > b)),
                    ">=" => return Ok(Value::Bool(a >= b)),
                    "/" | "%" if b == 0 => return Err(at("division by zero")),
                    "+" => a.checked_add(b),
                    "-" => a.checked_sub(b),
                    "*" => a.checked_mul(b),
                    "/" => a.checked_div(b),
                    _ => Some(a.wrapping_rem(b)),
                };
                Value::Int(result.ok_or_else(|| at("integer overflow"))?)
            }
        })
    }

    fn place(&mut self, frame: &mut Frame, e: &'m Expr<'static>) -> Result<Place, String> {
        match &e.kind {
            Kind::Name {
                module: None, name, ..
            } if variable(frame, name).is_some() => Ok(variable(frame, name).unwrap()),
            Kind::Field(base, field) => Ok(self.place(frame, base)?.step(Step::Field(field))),
            Kind::Index(base, index) => {
                let i = self.int(frame, index)?;
                let outside = format!(
                    "index {i} is outside an array at {}:{}",
                    frame.module, e.line
                );
                let i = usize::try_from(i).map_err(|_| outside)?;
                Ok(self.place(frame, base)?.step(Step::Index(i)))
            }
            Kind::Borrow { place, .. } => self.place(frame, place),
            _ => Ok(Place::new(self.value(frame, e)?)),
        }
    }

    fn call(
        &mut self,
        frame: &mut Frame,
        callee: &Expr<'static>,
        args: &'m Args,
    ) -> Result<Value, String> {
        let Kind::Name {
            module,
            name,
            is_type,
        } = callee.kind
        else {
            return Err("only a name can be called".into());
        };
        if module.is_none() && name == "print" {
            match self.value(frame, &args[0].1)? {
                Value::Int(i) => println!("{i}"),
                Value::Bool(b) => println!("{b}"),
                Value::Str(s) => println!("{s}"),
                _ => return Err("`print` takes an Int, Bool or String".into()),
            }
            return Ok(Value::Unit);
        }
        if module == Some("Array") && !is_type {
            return self.array_call(frame, name, args);
        }
        let (path, name) = match variable(frame, name).filter(|_| module.is_none()) {
            Some(callback) => match callback.with(|v| v.clone())? {
                Value::Fn(path, name) => (path, name),
                _ => return Err(format!("`{name}` is not a function")),
            },
            None => (self.resolve(frame, module), name),
        };
        let ast = self.module(&path);
        if let Some(s) = ast.structs.iter().find(|s| s.name == name) {
            let values = self.arguments(frame, &path, &s.fields, args)?;
            let fields = s.fields.iter().zip(values);
            let fields = fields.map(|(f, v)| Ok((f.name, v.with(|v| v.clone())?)));
            return Ok(Value::Struct(fields.collect::<Result<_, String>>()?));
        }
        let f = ast
            .fns
            .iter()
            .find(|f| f.name == name)
            .expect("checked function");
        let values = self.arguments(frame, &path, &f.params, args)?;
        if let "std::text" | "host::files" = path.as_str() {
            let values: Result<Vec<_>, _> = values.iter().map(|v| v.with(|v| v.clone())).collect();
            return self.native(name, &values?);
        }
        self.enter(&path, f, values)
    }

    /// One place per parameter: the caller's own for a borrow, else a new one.
    fn arguments(
        &mut self,
        frame: &mut Frame,
        owner: &str,
        params: &'m [Param<'static>],
        args: &'m Args,
    ) -> Result<Vec<Place>, String> {
        let mut given: Vec<Option<Place>> = vec![None; params.len()];
        for (i, (label, arg)) in args.iter().enumerate() {
            let slot = label.map_or(i, |l| params.iter().position(|p| p.name == l).unwrap());
            given[slot] = Some(match params[slot].ty {
                Ty::Ref(_) | Ty::Mut(_) => self.place(frame, arg)?,
                _ => Place::new(self.value(frame, arg)?),
            });
        }
        let mut own = Frame {
            module: owner.into(),
            vars: vec![],
        };
        let fill = |(place, p): (Option<Place>, &'m Param<'static>)| match place {
            Some(place) => Ok(place),
            None => Ok(Place::new(
                self.value(&mut own, &p.default.as_ref().unwrap().value)?,
            )),
        };
        given.into_iter().zip(params).map(fill).collect()
    }

    fn array_call(
        &mut self,
        frame: &mut Frame,
        name: &str,
        args: &'m Args,
    ) -> Result<Value, String> {
        let array = self.place(frame, &args[0].1)?;
        let item = args.get(1).map(|a| self.value(frame, &a.1)).transpose()?;
        array.with(|v| {
            let Value::Array(items) = v else {
                return Err("this array moved away".to_string());
            };
            match name {
                "push" => items.push(item.unwrap()),
                "pop" => return items.pop().ok_or("`Array#pop` on an empty array".into()),
                _ => return Ok(Value::Int(items.len() as i32)),
            }
            Ok(Value::Unit)
        })?
    }

    fn native(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        let text = |s: &str| Value::Str(s.into());
        Ok(match (name, args) {
            ("length", [Value::Str(s)]) => Value::Int(s.len() as i32),
            ("byteAt", [Value::Str(s), Value::Int(i)]) => {
                let byte = usize::try_from(*i).ok().and_then(|i| s.as_bytes().get(i));
                Value::Int(
                    *byte.ok_or(format!("byte {i} is outside a text of {}", s.len()))? as i32,
                )
            }
            ("join", [Value::Str(a), Value::Str(b)]) => text(&format!("{a}{b}")),
            ("lines", [Value::Str(s)]) => Value::Array(s.lines().map(text).collect()),
            ("fromInt", [Value::Int(i)]) => text(&i.to_string()),
            ("get", [Value::Str(n)]) => {
                Value::Str(self.files.get(&**n).cloned().unwrap_or("".into()))
            }
            ("exists", [Value::Str(n)]) => Value::Bool(self.files.contains_key(&**n)),
            ("put", [Value::Str(n), Value::Str(s)]) => {
                self.files.insert(n.to_string(), s.clone());
                Value::Unit
            }
            _ => return Err(format!("no host function `{name}` for these arguments")),
        })
    }
}

fn variable(frame: &Frame, name: &str) -> Option<Place> {
    frame
        .vars
        .iter()
        .rfind(|v| v.0 == name)
        .map(|v| v.1.clone())
}

fn unescape(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal[1..literal.len() - 1].chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(other) => other,
                None => break,
            },
            c => c,
        });
    }
    out
}
