//! Make a private Sugu reader for each type reached from a decode call.
//! The lexer and the generated functions run on all backends as ordinary Sugu.
use super::*;
use crate::diag::JSON_TARGET;
use std::fmt::Write;

impl FnLower<'_> {
    pub(super) fn decode_error(&self, callee: &ast::Callee) -> Option<Ty> {
        if callee.name != "decode" || callee.is_type {
            return None;
        }
        let (alias, at) = callee.qualifier.as_ref()?;
        let (path, interface) = self.scope.types.import(alias, *at).ok()?;
        if path.as_ref() != "std::json" {
            return None;
        }
        let error = interface.types.iter().find(|t| t.def.name == "Error")?;
        Some(Ty::Named(error.def.clone()))
    }

    pub(super) fn decode(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        expected: Option<&Ty>,
        err: Ty,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let Some(Ty::Variant(types)) = expected else {
            return Err(error(Code::TypeMismatch, span, JSON_TARGET));
        };
        let Some(target) = types.value.as_ref().filter(|_| types.error.is_some()) else {
            return Err(error(Code::TypeMismatch, span, JSON_TARGET));
        };
        let ret = crate::structs::container(
            Ty::Variant(Variants::result(Some(target.clone()), err).into()),
            span,
        )
        .map_err(|d| Some(Box::new(d)))?;
        let function = BuiltIn {
            name: "decode".into(),
            types: vec![("T", target.clone())],
            key: String::new(),
            at: span,
        };
        let params = [("source".into(), Ty::String)];
        let args: Vec<_> = args.iter().collect();
        self.call_built_in(
            callee,
            function,
            (&params, &[Mode::Value], Some(ret)),
            &args,
            span,
            out,
        )
        .map(|r| r.expect("decode returns a result"))
    }
}

fn take(ty: &Ty) -> &'static str {
    if ty.move_only() { "move " } else { "" }
}

fn expected(ty: &Ty) -> &str {
    match ty {
        Ty::Named(_) => "object or array",
        Ty::Map(_) => "object",
        Ty::Array(_) => "array",
        Ty::Variant(v) if v.error.is_none() => expected(v.value.as_ref().unwrap()),
        _ => ty.name(),
    }
}

#[derive(Clone)]
struct Reader {
    name: String,
    read: String,
    blank: String,
}

#[derive(Default)]
struct Readers {
    // The local name of each struct is independent of the caller's imports.
    known: Vec<(Ty, Reader)>,
    source: String,
}

impl Readers {
    // Passing the destination separately keeps even a 4096-byte element
    // legal. A Result containing that element would exceed the type limit.
    fn reader(&mut self, ty: &Ty, path: &str) -> Result<Reader, String> {
        if let Some((_, reader)) = self.known.iter().find(|(t, _)| t == ty) {
            return Ok(reader.clone());
        }
        let (name, blank, body) = match ty {
            Ty::String | Ty::Bool | Ty::Int | Ty::Float => {
                let name = ty.name();
                let blank = match ty {
                    Ty::String => "\"\"",
                    Ty::Bool => "false",
                    Ty::Float => "0.0",
                    _ => "0",
                };
                (
                    name.into(),
                    blank.into(),
                    format!("out = try read{name}(&mut c, depth)"),
                )
            }
            Ty::Variant(v) if v.error.is_none() => {
                let t = v.value.as_ref().unwrap();
                let Reader { name, read, blank } = self.reader(t, path)?;
                let take = take(t);
                (
                    format!("Option<{name}>"),
                    "None".into(),
                    format!(
                        r#"
if skipSpace(&mut c) == 110 {{
    try skip(&mut c, depth)
    out = None
}} else {{
    let x: {name} = {blank}
    try {read}(&mut c, depth, &mut x)
    out = Some({take}x)
}}
"#
                    ),
                )
            }
            Ty::Array(t) => {
                let Reader { name, read, blank } = self.reader(t, &format!("{path}[]"))?;
                let take = take(t);
                (
                    format!("Array<{name}>"),
                    "[]".into(),
                    format!(
                        r#"
if skipSpace(&mut c) != 91 {{
    return Err(mismatch(&mut c, depth, "array"))
}}
c.at += 1
out = []
let failure: Option<Error> = None
if skipSpace(&mut c) == 93 {{
    c.at += 1
}} else {{
    while true {{
        if let Some(first) = failure {{
            try skip(&mut c, depth + 1)
        }} else {{
            let x: {name} = {blank}
            match {read}(&mut c, depth + 1, &mut x) {{
                Ok => Array#push(&mut out, {take}x)
                Err(e) => failure = Some(prefix("[" + String#fromInt(Array#len(&out)) + "]", e))
            }}
        }}
        if not (try more(&mut c, 93)) {{
            break
        }}
    }}
}}
if let Some(e) = failure {{
    return Err(e)
}}
"#
                    ),
                )
            }
            Ty::Map(t) if t.key == Ty::String => {
                let Reader { name, read, blank } = self.reader(&t.value, &format!("{path}[]"))?;
                // Replacing an entry keeps its first position. Only a key
                // whose last value failed can still have an error at the end.
                let dispatch = format!(
                    r#"
out[k] = {blank}
match {read}(&mut c, depth + 1, &mut out[k]) {{
    Ok => {{
        if Map#len(&errors) != 0 {{
            Map#remove(&mut errors, k)
        }}
    }}
    Err(e) => {{
        out[k] = {blank}
        errors[k] = e
    }}
}}
"#
                );
                let body = format!(
                    r#"
out = Map()
let errors: Map<String, Error> = Map()
{}
if Map#len(&errors) != 0 {{
    for k in &out {{
        if Map#has(&errors, k) {{
            return Err(prefix("[" + json#quote(k) + "]", errors[k]))
        }}
    }}
}}
"#,
                    object(&dispatch)
                );
                (format!("Map<String, {name}>"), "Map()".into(), body)
            }
            Ty::Named(d) if !d.members.fields().is_empty() => {
                self.structure(d.members.fields(), path)?
            }
            _ => return Err(format!("cannot decode {ty} at {path} from JSON")),
        };
        let read = format!("read{}", self.known.len());
        writeln!(
            self.source,
            "fn {read}(c: &mut Cursor, depth: Int, out: &mut {name}) -> Result<Nothing, Error> {{\n{body}\nreturn Ok()\n}}"
        )
        .unwrap();
        let reader = Reader { name, read, blank };
        self.known.push((ty.clone(), reader.clone()));
        Ok(reader)
    }

    fn structure(
        &mut self,
        fields: &[(String, Ty)],
        path: &str,
    ) -> Result<(String, String, String), String> {
        let mut defaults = String::new();
        let mut init = String::new();
        let mut flags = String::new();
        let mut initial = String::new();
        let mut children = Vec::new();
        for (field, t) in fields {
            let child = self.reader(t, &format!("{path}.{field}"))?;
            children.push(child.read);
            writeln!(defaults, "{field}: {},", child.blank).unwrap();
            let optional = matches!(t, Ty::Variant(v) if v.error.is_none());
            if optional {
                // This object can replace one already read into the same slot.
                writeln!(init, "out.{field} = None").unwrap();
            }
            writeln!(flags, "{field}: Bool").unwrap();
            writeln!(initial, "{field}: {optional},").unwrap();
        }
        let id = self.known.len();
        let name = format!("D{id}");
        writeln!(
            self.source,
            "fn blank{id}() -> {name} {{\nreturn {name}(\n{defaults})\n}}"
        )
        .unwrap();
        writeln!(self.source, "struct Flags{id} {{\n{flags}}}").unwrap();
        writeln!(init, "let ok = Flags{id}(\n{initial})").unwrap();
        let mut dispatch = String::new();
        let mut check = String::new();
        // Bound each function's locals. A legal struct can have 4096 Bool
        // fields, more than fit in a single reader's 64 KiB stack frame.
        const GROUP: usize = 256;
        let split = fields.len() > GROUP;
        for (group, chunk) in fields.chunks(GROUP).enumerate() {
            let mut cases = String::new();
            let mut tests = String::new();
            let found = if split { "return true" } else { "continue" };
            for (j, (field, t)) in chunk.iter().enumerate() {
                let i = group * GROUP + j;
                writeln!(cases,
                    "if k == \"{field}\" {{\nok.{field} = record(&mut errors, {i}, {}(&mut c, depth + 1, &mut out.{field}))\n{found}\n}}",
                    children[i]
                ).unwrap();
                writeln!(tests,
                    "if not ok.{field} {{\nreturn Err(fieldFailure(&errors, {i}, \".{field}\", \"{}\", c.at - 1))\n}}",
                    expected(t)
                ).unwrap();
            }
            if !split {
                dispatch = cases;
                check = tests;
                break;
            }
            let part = format!("{id}x{group}");
            writeln!(self.source, r#"
fn set{part}(k: String, c: &mut Cursor, depth: Int, out: &mut {name}, ok: &mut Flags{id}, errors: &mut Map<Int, Error>) -> Bool {{
    {cases}
    return false
}}
fn check{part}(c: &Cursor, ok: &Flags{id}, errors: &Map<Int, Error>) -> Result<Nothing, Error> {{
    {tests}
    return Ok()
}}
"#).unwrap();
            writeln!(
                dispatch,
                "if set{part}(k, &mut c, depth, &mut out, &mut ok, &mut errors) {{\ncontinue\n}}"
            )
            .unwrap();
            writeln!(check, "try check{part}(&c, &ok, &errors)").unwrap();
        }
        dispatch.push_str("try skip(&mut c, depth + 1)");
        let mut names = String::new();
        for (i, (field, _)) in fields.iter().enumerate() {
            writeln!(names, "if i == {i} {{\nreturn \"{field}\"\n}}").unwrap();
        }
        writeln!(
            self.source,
            "fn field{id}(i: Int) -> String {{\n{names}return \"\"\n}}"
        )
        .unwrap();
        let body = format!(
            "let errors: Map<Int, Error> = Map()\n{init}\n{}\n{check}",
            object_or_row(&dispatch, id, fields.len())
        );
        Ok((name, format!("blank{id}()"), body))
    }
}

/// A struct also takes a list, whose items are its fields in order.
fn object_or_row(dispatch: &str, id: usize, fields: usize) -> String {
    let items = if fields == 1 { "item" } else { "items" };
    format!(
        r#"
let close = 125
if skipSpace(&mut c) == 91 {{
    close = 93
}} else if skipSpace(&mut c) != 123 {{
    return Err(mismatch(&mut c, depth, "object or array"))
}}
c.at += 1
if skipSpace(&mut c) == close {{
    c.at += 1
}} else {{
    let next = 0
    while next == 0 or (try more(&mut c, close)) {{
        let k = ""
        if close == 125 {{
            k = try key(&mut c)
        }} else if next == {fields} {{
            return Err(tooLong(&mut c, depth, "{fields} {items}"))
        }} else {{
            k = field{id}(next)
        }}
        next += 1
        {dispatch}
    }}
}}
"#
    )
}

fn object(dispatch: &str) -> String {
    format!(
        r#"
if skipSpace(&mut c) != 123 {{
    return Err(mismatch(&mut c, depth, "object"))
}}
c.at += 1
if skipSpace(&mut c) == 125 {{
    c.at += 1
}} else {{
    let first = true
    while first or (try more(&mut c, 125)) {{
        first = false
        let k = try key(&mut c)
        {dispatch}
    }}
}}
"#
    )
}

pub(super) fn lower(
    scope: &Scope,
    interfaces: &Interfaces,
    strings: &mut Vec<Rc<str>>,
    functions: &mut BTreeMap<Rc<str>, Function>,
    built_ins: &mut Vec<BuiltIn>,
) -> Result<(), Diagnostic> {
    let mut requests = built_ins.extract_if(.., |b| b.name == "decode").peekable();
    let Some(first) = requests.peek().cloned() else {
        return Ok(());
    };
    let mut readers = Readers {
        source: include_str!("decode.sg").into(),
        ..Readers::default()
    };
    let mut entries = Vec::new();
    for request in requests {
        let target = &request.types[0].1;
        let Reader { name, read, blank } = readers
            .reader(target, target.name())
            .map_err(|m| Diagnostic::new(Code::TypeMismatch, request.at, m))?;
        // The leading zero that hides a function is added after parsing.
        let entry = &built_in_name(&request)[1..];
        let source = format!(
            r#"
fn {entry}(source: String) -> Result<{name}, Error> {{
    let c = Cursor(source: source, at: 0, syntax: None)
    let data: {name} = {blank}
    let status = {read}(&mut c, 0, &mut data)
    if let Some(e) = c.syntax {{
        return Err(e)
    }}
    if skipSpace(&mut c) != -1 {{
        return Err(Error(at: c.at, reason: "unexpected text after the value"))
    }}
    try status else e => Err(prefix("$", e))
    return Ok({}data)
}}
"#,
            take(target)
        );
        entries.push((source, request.at));
    }
    let parse = |source: &str, at: Span| {
        let mut tokens = crate::lexer::lex(source);
        for token in &mut tokens {
            token.span = at;
        }
        crate::parser::parse(tokens).map_err(|e| *e)
    };
    // No single call is the place of what they share. See `ir::Function::stands_for_readers`.
    let shared = Span { line: 0, col: 0 };
    let mut file = parse(&readers.source, shared)?;
    for (source, at) in entries {
        file.functions.extend(parse(&source, at)?.functions);
    }
    let json = parse(crate::library::source("std::json").unwrap(), shared)?;
    file.functions
        .extend(json.functions.into_iter().filter(|f| {
            matches!(
                f.name.as_str(),
                "peek"
                    | "take"
                    | "skipSpace"
                    | "literal"
                    | "digit"
                    | "digits"
                    | "numeric"
                    | "append"
                    | "finish"
                    | "endOfRun"
                    | "quoted"
                    | "withEscapes"
                    | "escape"
                    | "unicode"
                    | "hexQuad"
            )
        }));
    file.types
        .extend(json.types.into_iter().filter(|d| d.name == "Fragments"));
    // Keep distinct type identities even if the caller defines Cursor or
    // Fragments. Only the private reader scope uses the original spellings.
    for def in &mut file.types {
        def.name.insert(0, '0');
    }
    let mut types = Types::new(scope.path.clone(), &file, false, &[], interfaces)
        .map_err(|mut ds| ds.remove(0))?;
    // A loop, because `collect` would bring 6 KB of code to sort these few names.
    for (name, d) in std::mem::take(&mut types.local) {
        types.local.insert(name[1..].into(), d);
    }
    let (module, interface) = interfaces.get_key_value("std::json").unwrap();
    types.bind("json", module, interface);
    for export in &interface.as_ref().unwrap().types {
        types
            .local
            .insert(export.def.name.clone(), export.def.clone());
    }
    for (ty, reader) in readers.known {
        if let Ty::Named(d) = ty {
            types.local.insert(reader.name, d);
        }
    }
    let fail = |d: Option<Box<Diagnostic>>| *d.expect("all reader imports are present");
    let mut sigs = BTreeMap::new();
    for decl in &file.functions {
        let sig = signature(decl, &[], &[], &types).map_err(fail)?;
        sigs.insert(Rc::from(decl.name.as_str()), Some(sig));
    }
    let hidden = Scope {
        path: scope.path,
        types,
        functions: sigs,
        hosts: vec![],
        jobs: false,
    };
    for decl in &file.functions {
        let sig = hidden.functions[decl.name.as_str()].as_ref().unwrap();
        let mut lower = FnLower::new(&hidden, decl, sig, strings, built_ins, false);
        lower.built_in = Some(first.clone());
        let (mut function, _) = lower.finish(decl).map_err(fail)?;
        function.stands_for_readers = function.origin.line != 0;
        functions.insert(format!("0{}", decl.name).into(), function);
    }
    Ok(())
}
