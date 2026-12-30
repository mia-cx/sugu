//! Modules that a host gives to its scripts, with types that only the host can look into.

use std::any::{Any, TypeId, type_name};
use std::marker::PhantomData;
use std::rc::Rc;

use super::{Callback, Host, RegisterError, Runtime};
use crate::interface::Interface;
use crate::interp::{self, Held};
use crate::ir::{HostSig, Mode, Ty};
use crate::{library, lower};

/// A Rust type that scripts know under a name.
///
/// ```
/// use sugu::{HostKind, HostType};
///
/// struct Photo { pixels: Vec<u8> }
/// impl HostType for Photo {
///     const KIND: HostKind<Self> = HostKind::owned("Image", |photo| photo.pixels.capacity());
/// }
///
/// #[derive(Clone, PartialEq)]
/// enum OpenError { Missing, NotAnImage }
/// impl HostType for OpenError {
///     const KIND: HostKind<Self> = HostKind::cases(
///         "OpenError",
///         &[("Missing", Self::Missing), ("NotAnImage", Self::NotAnImage)],
///     );
/// }
/// ```
pub trait HostType: Sized + 'static {
    const KIND: HostKind<Self>;
}

/// How a [`HostType`] looks to a script.
pub struct HostKind<T: 'static> {
    name: &'static str,
    form: Form<T>,
}

enum Form<T: 'static> {
    Owned(fn(&T) -> usize),
    Cases {
        cases: &'static [(&'static str, T)],
        same: fn(&T, &T) -> bool,
        copy: fn(&T) -> T,
    },
}

impl<T: 'static> HostKind<T> {
    /// A `move struct` without a body. `bytes` says how much memory a value stands for. It
    /// counts toward [`Runtime::set_heap_limit`] while a script has the value.
    pub const fn owned(name: &'static str, bytes: fn(&T) -> usize) -> Self {
        Self {
            name,
            form: Form::Owned(bytes),
        }
    }

    /// An enum whose cases carry nothing, in the order of the interface.
    pub const fn cases(name: &'static str, cases: &'static [(&'static str, T)]) -> Self
    where
        T: Clone + PartialEq,
    {
        Self {
            name,
            form: Form::Cases {
                cases,
                same: T::eq,
                copy: T::clone,
            },
        }
    }
}

/// An `Err` with this ends the script with [`CallError::Host`](super::CallError::Host). It is
/// for what a script can't do anything about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop(pub String);

/// What a Rust type is to a script.
#[derive(Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Shape {
    Plain(Ty),
    Host {
        id: TypeId,
        rust: &'static str,
        name: &'static str,
        /// `None` for a type that belongs to the host.
        cases: Option<Vec<&'static str>>,
    },
    Option(Box<Shape>),
    /// Without a first one, the success is `Nothing`.
    Result(Box<(Option<Shape>, Shape)>),
}

impl Shape {
    /// Whether it is this Sugu type. `module` gives the module of a host's type.
    fn is(&self, ty: &Ty, module: &impl Fn(TypeId) -> Option<Rc<str>>) -> bool {
        match (self, ty) {
            (Shape::Plain(shape), ty) => shape == ty,
            (
                Shape::Host {
                    id, name, cases, ..
                },
                Ty::Named(def),
            ) => {
                let known = def.members.cases().iter().map(|(case, _)| case.as_str());
                *name == def.name
                    && module(*id).as_ref() == Some(&def.module)
                    && match cases {
                        Some(cases) => !def.is_foreign() && known.eq(cases.iter().copied()),
                        None => def.is_foreign(),
                    }
            }
            (Shape::Option(value), Ty::Variant(types)) => {
                types.error.is_none() && types.value.as_ref().is_some_and(|ty| value.is(ty, module))
            }
            (Shape::Result(both), Ty::Variant(types)) => {
                let (value, error) = &**both;
                let success = match (value, &types.value) {
                    (Some(value), Some(ty)) => value.is(ty, module),
                    (None, None) => true,
                    _ => false,
                };
                success && types.error.as_ref().is_some_and(|ty| error.is(ty, module))
            }
            _ => false,
        }
    }

    /// The Rust types in it, with their Rust and Sugu names.
    fn host_types(&self, found: &mut Vec<(TypeId, &'static str, &'static str)>) {
        match self {
            Shape::Plain(_) => {}
            Shape::Host { id, rust, name, .. } => found.push((*id, rust, name)),
            Shape::Option(value) => value.host_types(found),
            Shape::Result(both) => {
                let shapes = both.0.iter().chain([&both.1]);
                shapes.for_each(|shape| shape.host_types(found));
            }
        }
    }
}

impl std::fmt::Display for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Shape::Plain(ty) => write!(f, "{ty}"),
            Shape::Host {
                name, cases: None, ..
            } => f.write_str(name),
            Shape::Host {
                name,
                cases: Some(cases),
                ..
            } => write!(f, "{name} {{ {} }}", cases.join(" ")),
            Shape::Option(value) => write!(f, "Option<{value}>"),
            Shape::Result(both) => {
                let value = both.0.as_ref().map_or("Nothing".into(), Shape::to_string);
                write!(f, "Result<{value}, {}>", both.1)
            }
        }
    }
}

mod sealed {
    pub trait Crosses {}
    pub trait Returns {}
    pub trait Receives: Sized {
        #[cfg(generator)]
        fn integers(_: Vec<i32>) -> Self {
            unreachable!("only Vec<i32> receives integer arrays")
        }
    }
    pub trait Binds<Args> {}
}

/// A value that crosses between Rust and a script: `i32`, `f64`, `bool`, `String`, a [`HostType`],
/// or an `Option` or `Result` of these. `Result<(), E>` is `Result<Nothing, E>`.
pub trait Crosses: sealed::Crosses + Sized {
    #[doc(hidden)]
    fn shape() -> Shape;
    #[doc(hidden)]
    fn into_value(self) -> interp::Value;
    #[doc(hidden)]
    fn from_value(value: interp::Value) -> Self;
}

const CHECKED: &str = "the types were compared";

macro_rules! plain {
    ($rust:ty, $sugu:ident, $value:pat => $out:expr, $given:ident => $made:expr) => {
        impl sealed::Crosses for $rust {}
        impl Crosses for $rust {
            fn shape() -> Shape {
                Shape::Plain(Ty::$sugu)
            }
            fn into_value(self) -> interp::Value {
                let $given = self;
                $made
            }
            fn from_value(value: interp::Value) -> Self {
                match value {
                    $value => $out,
                    _ => unreachable!("{CHECKED}"),
                }
            }
        }
    };
}
plain!(i32, Int, interp::Value::Int(n) => n, n => interp::Value::Int(n));
plain!(f64, Float, interp::Value::Float(n) => n.get(), n => interp::Value::Float(interp::Finite::unchecked(n)));
plain!(bool, Bool, interp::Value::Bool(b) => b, b => interp::Value::Bool(b));
plain!(String, String, interp::Value::Str(text) => text.to_string(), text => interp::Value::Str(text.into()));

impl<T: HostType> sealed::Crosses for T {}
impl<T: HostType> Crosses for T {
    fn shape() -> Shape {
        let cases = match T::KIND.form {
            Form::Owned(_) => None,
            Form::Cases { cases, .. } => Some(cases.iter().map(|(name, _)| *name).collect()),
        };
        Shape::Host {
            id: TypeId::of::<T>(),
            rust: type_name::<T>(),
            name: T::KIND.name,
            cases,
        }
    }

    fn into_value(self) -> interp::Value {
        let Form::Cases { cases, same, .. } = T::KIND.form else {
            return interp::Value::Held(Rc::new(Held::new(self, size_of_held::<T>)));
        };
        let tag = cases.iter().position(|(_, case)| same(case, &self));
        interp::Value::Variant {
            tag: tag.expect("`HostKind::cases` lists every case"),
            value: None,
        }
    }

    fn from_value(value: interp::Value) -> Self {
        match (value, T::KIND.form) {
            (interp::Value::Held(held), Form::Owned(_)) => held.take(),
            (interp::Value::Variant { tag, .. }, Form::Cases { cases, copy, .. }) => {
                copy(&cases[tag].1)
            }
            _ => unreachable!("{CHECKED}"),
        }
    }
}

fn size_of_held<T: HostType>(value: &dyn Any) -> usize {
    match T::KIND.form {
        Form::Owned(bytes) => bytes(value.downcast_ref().expect(CHECKED)),
        Form::Cases { .. } => 0,
    }
}

fn variant(tag: usize, value: Option<interp::Value>) -> interp::Value {
    interp::Value::Variant {
        tag,
        value: value.map(Box::new),
    }
}

fn alternative(value: interp::Value) -> (usize, Option<interp::Value>) {
    match value {
        interp::Value::Variant { tag, value } => (tag, value.map(|value| *value)),
        _ => unreachable!("{CHECKED}"),
    }
}

impl<T: Crosses> sealed::Crosses for Option<T> {}
impl<T: Crosses> Crosses for Option<T> {
    fn shape() -> Shape {
        Shape::Option(Box::new(T::shape()))
    }
    fn into_value(self) -> interp::Value {
        match self {
            Some(value) => variant(0, Some(value.into_value())),
            None => variant(1, None),
        }
    }
    fn from_value(value: interp::Value) -> Self {
        alternative(value).1.map(T::from_value)
    }
}

impl<T: Crosses, E: Crosses> sealed::Crosses for Result<T, E> {}
impl<T: Crosses, E: Crosses> Crosses for Result<T, E> {
    fn shape() -> Shape {
        Shape::Result(Box::new((Some(T::shape()), E::shape())))
    }
    fn into_value(self) -> interp::Value {
        match self {
            Ok(value) => variant(0, Some(value.into_value())),
            Err(error) => variant(1, Some(error.into_value())),
        }
    }
    fn from_value(value: interp::Value) -> Self {
        let (tag, value) = alternative(value);
        let value = value.expect(CHECKED);
        if tag == 0 {
            Ok(T::from_value(value))
        } else {
            Err(E::from_value(value))
        }
    }
}

impl<E: Crosses> sealed::Crosses for Result<(), E> {}
impl<E: Crosses> Crosses for Result<(), E> {
    fn shape() -> Shape {
        Shape::Result(Box::new((None, E::shape())))
    }
    fn into_value(self) -> interp::Value {
        match self {
            Ok(()) => variant(0, None),
            Err(error) => variant(1, Some(error.into_value())),
        }
    }
    fn from_value(value: interp::Value) -> Self {
        match alternative(value) {
            (0, _) => Ok(()),
            (_, error) => Err(E::from_value(error.expect(CHECKED))),
        }
    }
}

/// What a function of a host module gives: a value that [`Crosses`], `()` for none, or
/// either of them in a `Result` with [`Stop`].
pub trait Returns: sealed::Returns {
    #[doc(hidden)]
    fn shape() -> Option<Shape>;
    #[doc(hidden)]
    fn finish(self) -> Result<Option<interp::Value>, String>;
}

impl<T: Crosses> sealed::Returns for T {}
impl<T: Crosses> Returns for T {
    fn shape() -> Option<Shape> {
        Some(T::shape())
    }
    fn finish(self) -> Result<Option<interp::Value>, String> {
        let value = self.into_value();
        match interp::longest_text(&value) > i32::MAX as usize {
            true => Err("returned string exceeds 2147483647 bytes".into()),
            false => Ok(Some(value)),
        }
    }
}

impl sealed::Returns for () {}
impl Returns for () {
    fn shape() -> Option<Shape> {
        None
    }
    fn finish(self) -> Result<Option<interp::Value>, String> {
        Ok(None)
    }
}

impl<T: Returns> sealed::Returns for Result<T, Stop> {}
impl<T: Returns> Returns for Result<T, Stop> {
    fn shape() -> Option<Shape> {
        T::shape()
    }
    fn finish(self) -> Result<Option<interp::Value>, String> {
        self.map_err(|Stop(message)| message)?.finish()
    }
}

/// What [`Runtime::call_as`] gives back: a value that [`Crosses`], `Vec<i32>` for
/// `Array<Int>`, or `()` for none.
pub trait Receives: sealed::Receives + Sized {
    #[doc(hidden)]
    fn shape() -> Option<Shape>;
    #[doc(hidden)]
    fn receive(value: Option<interp::Value>) -> Self;
}

impl<T: Crosses> sealed::Receives for T {}
impl<T: Crosses> Receives for T {
    fn shape() -> Option<Shape> {
        Some(T::shape())
    }
    fn receive(value: Option<interp::Value>) -> Self {
        T::from_value(value.expect(CHECKED))
    }
}

impl sealed::Receives for () {}
impl Receives for () {
    fn shape() -> Option<Shape> {
        None
    }
    fn receive(_: Option<interp::Value>) {}
}

impl sealed::Receives for Vec<i32> {
    #[cfg(generator)]
    fn integers(items: Vec<i32>) -> Self {
        items
    }
}
impl Receives for Vec<i32> {
    fn shape() -> Option<Shape> {
        Some(Self::argument_shape())
    }
    fn receive(value: Option<interp::Value>) -> Self {
        let Some(interp::Value::Array(array)) = value else {
            unreachable!("{CHECKED}")
        };
        array.integers()
    }
}

#[doc(hidden)]
pub struct Whole<T>(PhantomData<T>);
#[doc(hidden)]
pub struct Shared<T>(PhantomData<T>);
#[doc(hidden)]
pub struct Changed<T>(PhantomData<T>);

#[doc(hidden)]
pub trait Parameter {
    fn shape() -> (Shape, Mode);
}
impl<T: Crosses> Parameter for Whole<T> {
    fn shape() -> (Shape, Mode) {
        (T::shape(), Mode::Value)
    }
}
impl<T: HostType> Parameter for Shared<T> {
    fn shape() -> (Shape, Mode) {
        (<T as Crosses>::shape(), Mode::Read)
    }
}
impl<T: HostType> Parameter for Changed<T> {
    fn shape() -> (Shape, Mode) {
        (<T as Crosses>::shape(), Mode::Mut)
    }
}

/// A Rust function or closure that [`Module::bind`] accepts: up to four parameters, each a
/// value that [`Crosses`], or `&T` or `&mut T` of a [`HostKind::owned`] type, and a result
/// that [`Returns`]. Rust works out `Args`.
pub trait Binds<Args>: sealed::Binds<Args> + 'static {
    #[doc(hidden)]
    fn signature() -> (Vec<(Shape, Mode)>, Option<Shape>);
    #[doc(hidden)]
    fn call(&mut self, args: Vec<interp::Value>) -> Result<Option<interp::Value>, String>;
}

fn held(value: interp::Value) -> Rc<Held> {
    match value {
        interp::Value::Held(held) => held,
        _ => unreachable!("{CHECKED}"),
    }
}

macro_rules! marker {
    (Whole $T:ident) => { Whole<$T> };
    (Shared $T:ident) => { Shared<$T> };
    (Changed $T:ident) => { Changed<$T> };
}
macro_rules! given {
    (Whole $T:ident) => {
        $T
    };
    (Shared $T:ident) => {
        &$T
    };
    (Changed $T:ident) => {
        &mut $T
    };
}
macro_rules! receive {
    (Whole $T:ident $value:expr) => {
        Some($T::from_value($value))
    };
    ($kind:ident $T:ident $value:expr) => {
        held($value)
    };
}
macro_rules! pass {
    (Whole $T:ident) => {
        $T.take().expect("taken once")
    };
    (Shared $T:ident) => {
        &*$T.get::<$T>()
    };
    (Changed $T:ident) => {
        &mut *$T.get_mut::<$T>()
    };
}
macro_rules! binds {
    ($($T:ident $kind:ident,)*) => {
        impl<F, R, $($T: 'static),*> sealed::Binds<($(marker!($kind $T),)*)> for F
        where
            F: FnMut($(given!($kind $T)),*) -> R + 'static,
            R: Returns,
            $(marker!($kind $T): Parameter,)*
            $($T: Crosses,)*
        {}

        impl<F, R, $($T: 'static),*> Binds<($(marker!($kind $T),)*)> for F
        where
            F: FnMut($(given!($kind $T)),*) -> R + 'static,
            R: Returns,
            $(marker!($kind $T): Parameter,)*
            $($T: Crosses,)*
        {
            fn signature() -> (Vec<(Shape, Mode)>, Option<Shape>) {
                (vec![$(<marker!($kind $T)>::shape()),*], R::shape())
            }

            #[allow(non_snake_case, unused_mut, unused_variables)]
            fn call(&mut self, args: Vec<interp::Value>) -> Result<Option<interp::Value>, String> {
                let mut args = args.into_iter();
                $(let mut $T = receive!($kind $T args.next().expect(CHECKED));)*
                self($(pass!($kind $T)),*).finish()
            }
        }
    };
}
/// Every way to take the parameters that are left.
macro_rules! every {
    ($($T:ident $kind:ident,)*;) => { binds!($($T $kind,)*); };
    ($($T:ident $kind:ident,)*; $next:ident $($rest:ident)*) => {
        every!($($T $kind,)* $next Whole,; $($rest)*);
        every!($($T $kind,)* $next Shared,; $($rest)*);
        every!($($T $kind,)* $next Changed,; $($rest)*);
    };
}
every!(;);
every!(; A);
every!(; A B);
every!(; A B C);
every!(; A B C D);

// The interpreter needs the call's budget before expanding a Rust vector into slots.
trait Sends {
    fn argument_shape() -> Shape;
    fn send(self) -> interp::Incoming;
}

impl<T: Crosses> Sends for T {
    fn argument_shape() -> Shape {
        T::shape()
    }
    fn send(self) -> interp::Incoming {
        interp::Incoming::Value(self.into_value())
    }
}

impl Sends for Vec<i32> {
    fn argument_shape() -> Shape {
        Shape::Plain(Ty::Array(Rc::new(Ty::Int)))
    }
    fn send(self) -> interp::Incoming {
        interp::Incoming::Integers(self)
    }
}

/// The arguments of [`Runtime::call_as`]: up to four values that implement [`Crosses`]
/// or are `Vec<i32>` for `Array<Int>`.
pub trait Arguments {
    #[doc(hidden)]
    fn shapes(&self) -> Vec<Shape>;
    #[doc(hidden)]
    fn into_values(self) -> Vec<interp::Incoming>;
}
macro_rules! arguments {
    ($($T:ident)*) => {
        impl<$($T: Sends),*> Arguments for ($($T,)*) {
            fn shapes(&self) -> Vec<Shape> {
                vec![$($T::argument_shape()),*]
            }
            #[allow(non_snake_case)]
            fn into_values(self) -> Vec<interp::Incoming> {
                let ($($T,)*) = self;
                vec![$($T.send()),*]
            }
        }
    };
}
arguments!();
arguments!(A);
arguments!(A B);
arguments!(A B C);
arguments!(A B C D);

/// A module that is being put together. [`Runtime::module`] starts one, and
/// [`Module::register`] adds it to the runtime.
#[must_use = "nothing happens before `register`"]
pub struct Module<'r> {
    runtime: &'r mut Runtime,
    path: String,
    interface: String,
    functions: Vec<Bound>,
}

struct Bound {
    name: String,
    params: Vec<(Shape, Mode)>,
    returns: Option<Shape>,
    callback: Callback,
}

impl Module<'_> {
    /// Runs `function` when a script calls `name`. Its Rust types have to match the
    /// interface.
    pub fn bind<Args, F: Binds<Args>>(mut self, name: &str, mut function: F) -> Self {
        let (params, returns) = F::signature();
        self.functions.push(Bound {
            name: name.into(),
            params,
            returns,
            callback: Box::new(move |args| function.call(args)),
        });
        self
    }

    /// Makes the module available to scripts compiled afterwards. Fails without any change
    /// if the interface has a mistake or what was bound doesn't match it.
    pub fn register(self) -> Result<(), RegisterError> {
        let name = self.path.strip_prefix(library::HOST);
        if !name.is_some_and(crate::lexer::is_identifier) {
            return Err(RegisterError::InvalidName(self.path));
        }
        if self.runtime.modules.contains_key(self.path.as_str()) {
            return Err(RegisterError::Taken(self.path));
        }
        let path: Rc<str> = self.path.as_str().into();
        let failed = |problems| {
            Err(RegisterError::Module {
                module: self.path.clone(),
                problems,
            })
        };
        let interface = match Interface::parse(&self.path, &self.interface) {
            Ok(interface) => interface,
            Err(found) => return failed(found.iter().map(|d| format!("interface:{d}")).collect()),
        };
        let mut problems = Vec::new();
        for export in &interface.types {
            let members = &export.def.members;
            if members.contents().next().is_some() {
                problems.push(format!(
                    "`{}` has contents, and only a type without a body or an enum without payloads can cross",
                    export.def.name
                ));
            }
        }

        // A Rust type stands for the same Sugu type everywhere.
        let mut types = Vec::new();
        for bound in &self.functions {
            for shape in bound
                .params
                .iter()
                .map(|(shape, _)| shape)
                .chain(&bound.returns)
            {
                shape.host_types(&mut types);
            }
        }
        let mut known = self.runtime.types.clone();
        let mut names = std::collections::BTreeMap::new();
        for (id, rust, name) in types {
            known.entry(id).or_insert_with(|| path.clone());
            let (first, other) = *names.entry(name).or_insert((id, rust));
            if first != id {
                let problem = format!("`{other}` and `{rust}` both call themselves `{name}`");
                if !problems.contains(&problem) {
                    problems.push(problem);
                }
            }
        }
        let module = |id| known.get(&id).cloned();

        let mut hosts = Vec::new();
        for bound in self.functions {
            let name = &bound.name;
            let full = lower::host_function(&path, name);
            let Some(export) = interface.export(name) else {
                problems.push(format!(
                    "`{name}` is bound, but the interface doesn't have it"
                ));
                continue;
            };
            if hosts.iter().any(|host: &Host| host.sig.name == full) {
                problems.push(format!("`{name}` is bound twice"));
                continue;
            }
            let signature = &export.signature;
            for (shape, mode) in &bound.params {
                if let Shape::Host {
                    name: ty,
                    cases: Some(_),
                    ..
                } = shape
                    && *mode != Mode::Value
                {
                    problems.push(format!(
                        "`{name}` borrows {ty}, but an enum can only be taken as a whole value"
                    ));
                }
            }
            if !signature.needs.is_empty() {
                problems.push(format!(
                    "`{name}` needs {}, which a host's function can't",
                    signature.needs
                ));
            }
            let params = signature.params.iter().zip(&signature.modes);
            let same = params.len() == bound.params.len()
                && params
                    .zip(&bound.params)
                    .all(|(((_, ty), mode), (shape, given))| {
                        mode == given && shape.is(ty, &module)
                    });
            let returns = match (&signature.ret, &bound.returns) {
                (None, None) => true,
                (Some(ty), Some(shape)) => shape.is(ty, &module),
                _ => false,
            };
            if !same || !returns {
                let rust = bound.params.iter().map(|(shape, mode)| match mode {
                    Mode::Value => shape.to_string(),
                    Mode::Read => format!("&{shape}"),
                    Mode::Mut => format!("&mut {shape}"),
                });
                let rust = rust.collect::<Vec<_>>().join(", ");
                let gives = bound
                    .returns
                    .map_or(String::new(), |shape| format!(" -> {shape}"));
                problems.push(format!(
                    "the interface has `{name}{signature}`, but the Rust function is `{name}({rust}){gives}`"
                ));
                continue;
            }
            hosts.push(Host {
                sig: HostSig {
                    name: full,
                    params: signature
                        .params
                        .iter()
                        .map(|(_, ty)| ty.clone())
                        .zip(signature.modes.iter().copied())
                        .collect(),
                    ret: signature.ret.clone(),
                },
                callback: bound.callback,
            });
        }
        for export in &interface.exports {
            let full = lower::host_function(&path, &export.name);
            let mentioned = |problem: &String| problem.contains(&format!("`{}", export.name));
            if !hosts.iter().any(|host| host.sig.name == full) && !problems.iter().any(mentioned) {
                problems.push(format!(
                    "the interface has `{}`, but nothing is bound to it",
                    export.name
                ));
            }
        }
        if !problems.is_empty() {
            return Err(RegisterError::Module {
                module: self.path,
                problems,
            });
        }
        self.runtime.hosts.extend(hosts);
        self.runtime.types = known;
        self.runtime.modules.insert(path, Some(interface));
        Ok(())
    }
}

impl Runtime {
    /// Starts a module that scripts import as `path`, which is `host::` and a name.
    /// `interface` is the text that `sugu interface` prints. A type that belongs to the
    /// host is a `move struct` without a body.
    ///
    /// ```
    /// # use sugu::{HostKind, HostType, Runtime};
    /// struct Counter(i32);
    /// impl HostType for Counter {
    ///     const KIND: HostKind<Self> = HostKind::owned("Counter", |_| 4);
    /// }
    ///
    /// let mut runtime = Runtime::new();
    /// runtime
    ///     .module("host::count", "move struct Counter\nfn add(counter: &mut Counter, n: Int)")
    ///     .bind("add", |counter: &mut Counter, n: i32| counter.0 += n)
    ///     .register()?;
    /// let script = runtime.compile(
    ///     "import host::count\nfn twice(c: count::Counter) -> count::Counter {\n\
    ///      count#add(&mut c, n: 2)\ncount#add(&mut c, n: 2)\nreturn move c\n}",
    /// )?;
    /// let counter: Counter = runtime.call_as(&script, "twice", (Counter(1),))?;
    /// assert_eq!(counter.0, 5);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn module(&mut self, path: &str, interface: &str) -> Module<'_> {
        Module {
            runtime: self,
            path: path.into(),
            interface: interface.into(),
            functions: Vec::new(),
        }
    }

    /// Whether a Rust type stands for this Sugu type.
    pub(super) fn stands_for(&self, shape: &Shape, ty: &Ty) -> bool {
        shape.is(ty, &|id| self.types.get(&id).cloned())
    }
}
