//! The C interface in `include/sugu.h`: the same library with the draft as a
//! `void *`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

use crate::interface::Signature;
use crate::{Host, Missing, Plugins, State, Value};

pub struct CPlugins {
    plugins: Plugins<*mut c_void>,
    /// Keeps the last returned text alive.
    text: CString,
    result: String,
    /// Names given out, kept until close so a loop can run plugins.
    ids: BTreeMap<String, CString>,
}

#[repr(C)]
pub struct CValue {
    text: *const c_char,
    len: usize,
    num: c_int,
}

type CFn = extern "C" fn(*mut c_void, *const CValue, *mut CValue) -> *const c_char;

#[repr(C)]
pub struct CService {
    name: *const c_char,
    function: Option<CFn>,
}

thread_local! {
    static ERROR: RefCell<CString> = RefCell::default();
}

fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).expect("no NUL is left")
}

fn set_error(text: &str) {
    ERROR.with(|error| *error.borrow_mut() = c_text(text));
}

/// # Safety
/// `text` is a valid C string.
unsafe fn str_from<'a>(text: *const c_char) -> &'a str {
    unsafe { CStr::from_ptr(text) }.to_str().unwrap_or("")
}

fn to_c(value: &Value) -> CValue {
    match value {
        Value::Int(n) => CValue {
            text: ptr::null(),
            len: 0,
            num: *n,
        },
        Value::Bool(b) => CValue {
            text: ptr::null(),
            len: 0,
            num: c_int::from(*b),
        },
        Value::String(s) => CValue {
            text: s.as_ptr().cast(),
            len: s.len(),
            num: 0,
        },
    }
}

/// # Safety
/// `value` holds what the type `name` says it does.
unsafe fn from_c(name: &str, value: &CValue) -> Result<Value, String> {
    match name {
        "Int" => Ok(Value::Int(value.num)),
        "Bool" => Ok(Value::Bool(value.num != 0)),
        _ if value.text.is_null() => Ok(Value::String(String::new())),
        _ => {
            let bytes = unsafe { std::slice::from_raw_parts(value.text.cast::<u8>(), value.len) };
            let text = std::str::from_utf8(bytes).map_err(|_| "this text is not UTF-8")?;
            Ok(Value::String(text.into()))
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn sugu_helper() {
    crate::helper();
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_open(
    interface: *const c_char,
    folder: *const c_char,
    services: *const CService,
) -> *mut CPlugins {
    let (interface, folder) = unsafe { (str_from(interface), str_from(folder)) };
    let mut host = Host::new(interface);
    let types: Vec<(String, Signature)> = match &host.interface {
        Ok(interface) => interface
            .services
            .iter()
            .map(|s| (s.name.clone(), s.signature.clone()))
            .collect(),
        Err(_) => Vec::new(),
    };
    let mut next = services;
    while !next.is_null() {
        let service = unsafe { &*next };
        let (false, Some(function)) = (service.name.is_null(), service.function) else {
            break;
        };
        let name = unsafe { str_from(service.name) };
        let ret = types
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, s)| s.ret.clone());
        // An empty type name marks a function C cannot describe.
        let unknown = Signature {
            params: vec![String::new()],
            ret: None,
        };
        let call = move |draft: &mut *mut c_void, args: Vec<Value>| {
            let args: Vec<CValue> = args.iter().map(to_c).collect();
            let mut result = CValue {
                text: ptr::null(),
                len: 0,
                num: 0,
            };
            let error = function(*draft, args.as_ptr(), &mut result);
            if !error.is_null() {
                return Err(unsafe { str_from(error) }.to_string());
            }
            ret.as_deref()
                .map(|ret| unsafe { from_c(ret, &result) })
                .transpose()
        };
        host.services.insert(name.into(), (unknown, Box::new(call)));
        next = unsafe { next.add(1) };
    }
    match host.open(folder) {
        Ok(plugins) => Box::into_raw(Box::new(CPlugins {
            plugins,
            text: CString::default(),
            result: String::new(),
            ids: BTreeMap::new(),
        })),
        Err(why) => {
            set_error(&why);
            ptr::null_mut()
        }
    }
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_close(plugins: *mut CPlugins) {
    if !plugins.is_null() {
        drop(unsafe { Box::from_raw(plugins) });
    }
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_run(
    plugins: *mut CPlugins,
    point: *const c_char,
    id: *const c_char,
    draft: *mut c_void,
    args: *const CValue,
    result: *mut CValue,
) -> c_int {
    let (this, point, id) = unsafe { (&mut *plugins, str_from(point), str_from(id)) };
    let signature = this
        .plugins
        .interface
        .point(point)
        .map(|p| p.signature.clone());
    let Some(signature) = signature else {
        set_error(&format!("this app has no `{point}`"));
        return 0;
    };
    let values = signature
        .params
        .iter()
        .enumerate()
        .map(|(i, name)| unsafe { from_c(name, &*args.add(i)) });
    let values = match values.collect::<Result<Vec<_>, _>>() {
        Ok(values) => values,
        Err(why) => {
            set_error(&why);
            return 0;
        }
    };
    let returned = match signature.ret.as_deref() {
        None => this
            .plugins
            .run::<()>(point, id, draft, &values)
            .map(|_| None),
        Some("Int") => this
            .plugins
            .run(point, id, draft, &values)
            .map(|(_, n)| Some(Value::Int(n))),
        Some("Bool") => this
            .plugins
            .run(point, id, draft, &values)
            .map(|(_, b)| Some(Value::Bool(b))),
        Some(_) => this
            .plugins
            .run(point, id, draft, &values)
            .map(|(_, s)| Some(Value::String(s))),
    };
    match returned {
        Ok(None) => 1,
        Ok(Some(mut value)) => {
            if let Value::String(text) = &mut value {
                // A trailing NUL outside `len` lets C print it directly.
                text.push('\0');
                this.result = std::mem::take(text);
                unsafe {
                    *result = CValue {
                        text: this.result.as_ptr().cast(),
                        len: this.result.len() - 1,
                        num: 0,
                    }
                };
            } else {
                unsafe { *result = to_c(&value) };
            }
            1
        }
        Err(failure) => {
            set_error(&failure.to_string());
            0
        }
    }
}

impl CPlugins {
    fn keep(&mut self, text: &str) -> *const c_char {
        self.text = c_text(text);
        self.text.as_ptr()
    }
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_next(
    plugins: *mut CPlugins,
    point: *const c_char,
    previous: *const c_char,
) -> *const c_char {
    let (this, point) = unsafe { (&mut *plugins, str_from(point)) };
    // Includes plugins that are off, so a plugin stopped mid-loop does not end it.
    let all = this
        .plugins
        .list()
        .iter()
        .flat_map(|p| p.adds.iter().map(move |c| (c, p.state == State::On)));
    let mut all = all.filter(|(c, _)| c.point == point);
    if !previous.is_null() {
        let previous = unsafe { str_from(previous) };
        all.find(|(c, _)| c.id == previous);
    }
    match all.find(|(_, on)| *on) {
        None => ptr::null(),
        Some((c, _)) => this
            .ids
            .entry(c.id.clone())
            .or_insert_with(|| c_text(&c.id))
            .as_ptr(),
    }
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_missing(plugins: *mut CPlugins, id: *const c_char) -> *const c_char {
    let (this, id) = unsafe { (&mut *plugins, str_from(id)) };
    match this.plugins.missing(id) {
        None => ptr::null(),
        Some(why) => this.keep(why.text()),
    }
}

/// # Safety
/// See `sugu.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sugu_manage(plugins: *mut CPlugins, line: *const c_char) -> *const c_char {
    let (this, line) = unsafe { (&mut *plugins, str_from(line)) };
    let text = this.plugins.manage(line);
    this.keep(&text)
}

#[unsafe(no_mangle)]
pub extern "C" fn sugu_error() -> *const c_char {
    ERROR.with(|error| error.borrow().as_ptr())
}

impl Missing {
    /// Completes "NAME ...".
    pub fn text(self) -> &'static str {
        match self {
            Missing::NotInstalled => "is not installed",
            Missing::Off => "is turned off",
            Missing::Stopped => "was stopped",
        }
    }
}
