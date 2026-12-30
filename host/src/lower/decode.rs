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
        Ty::Named(_) | Ty::Map(_) => "object",
        Ty::Array(_) => "array",
        Ty::Variant(v) if v.error.is_none() => expected(v.value.as_ref().unwrap()),
        _ => ty.name(),
    }
}

#[derive(Default)]
struct Readers {
    // The local name of each struct is independent of the caller's imports.
    known: Vec<(Ty, String, String)>,
    source: String,
}

impl Readers {
    fn reader(&mut self, ty: &Ty, path: &str) -> Result<(String, String), String> {
        if let Some((_, name, reader)) = self.known.iter().find(|(t, ..)| t == ty) {
            return Ok((name.clone(), reader.clone()));
        }
        let (name, body) = match ty {
            Ty::String | Ty::Bool | Ty::Int | Ty::Float => {
                return Ok((ty.name().into(), format!("read{}", ty.name())));
            }
            Ty::Variant(v) if v.error.is_none() => {
                let (item, child) = self.reader(v.value.as_ref().unwrap(), path)?;
                (
                    format!("Option<{item}>"),
                    format!(
                        r#"
if skipSpace(&mut c) == 110 {{
    try skip(&mut c, depth)
    return Ok(None)
}}
return Ok(Some(try {child}(&mut c, depth)))
"#
                    ),
                )
            }
            Ty::Array(t) => {
                let (item, child) = self.reader(t, &format!("{path}[]"))?;
                let take = take(t);
                (
                    format!("Array<{item}>"),
                    format!(
                        r#"
if skipSpace(&mut c) != 91 {{
    return Err(mismatch(&mut c, depth, "array"))
}}
c.at += 1
let rows: Array<{item}> = []
let failure: Option<Error> = None
if skipSpace(&mut c) == 93 {{
    c.at += 1
}} else {{
    while true {{
        if let Some(first) = failure {{
            try skip(&mut c, depth + 1)
        }} else {{
            match {child}(&mut c, depth + 1) {{
                Ok(x) => Array#push(&mut rows, {take}x)
                Err(e) => failure = Some(prefix("[" + String#fromInt(Array#len(&rows)) + "]", e))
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
return Ok(move rows)
"#
                    ),
                )
            }
            Ty::Map(t) if t.key == Ty::String => {
                // Keep the last result for each key. Removing it in first-key
                // order lets even a move-only value go straight into the map.
                let (item, child) = self.reader(&t.value, &format!("{path}[]"))?;
                let take = take(&t.value);
                let body = format!(
                    r#"
let items: Map<String, Result<{item}, Error>> = Map()
{}
let keys: Array<String> = []
for k in &items {{
    Array#push(&mut keys, k)
}}
let rows: Map<String, {item}> = Map()
for k in &keys {{
    let item = try Map#remove(&mut items, k) else continue
    rows[k] = try {take}item else e => Err(prefix("[" + json#quote(k) + "]", e))
}}
return Ok(move rows)
"#,
                    object(&format!("items[k] = {child}(&mut c, depth + 1)"))
                );
                (format!("Map<String, {item}>"), body)
            }
            Ty::Named(d) if !d.members.fields().is_empty() => {
                let mut init = String::new();
                let mut dispatch = String::new();
                let mut fields = String::new();
                for (i, (field, t)) in d.members.fields().iter().enumerate() {
                    let (item, child) = self.reader(t, &format!("{path}.{field}"))?;
                    let default = if matches!(t, Ty::Variant(v) if v.error.is_none()) {
                        "Ok(None)".into()
                    } else {
                        format!(r#"Err(Error(at: -1, reason: "{}"))"#, expected(t))
                    };
                    writeln!(init, "let r{i}: Result<{item}, Error> = {default}").unwrap();
                    write!(
                        dispatch,
                        "if k == \"{field}\" {{\nr{i} = {child}(&mut c, depth + 1)\ncontinue\n}}\n"
                    )
                    .unwrap();
                    writeln!(
                        fields,
                        "{field}: try {}r{i} else e => Err(fieldFailure(\".{field}\", e, c.at - 1)),",
                        take(t)
                    ).unwrap();
                }
                dispatch.push_str("try skip(&mut c, depth + 1)");
                let name = format!("D{}", self.known.len());
                let body = format!(
                    "{init}\n{}\nreturn Ok({name}(\n{fields}))",
                    object(&dispatch)
                );
                (name, body)
            }
            _ => return Err(format!("cannot decode {ty} at {path} from JSON")),
        };
        let reader = format!("read{}", self.known.len());
        writeln!(
            self.source,
            "fn {reader}(c: &mut Cursor, depth: Int) -> Result<{name}, Error> {{\n{body}\n}}"
        )
        .unwrap();
        self.known.push((ty.clone(), name.clone(), reader.clone()));
        Ok((name, reader))
    }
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
    for request in requests {
        let target = &request.types[0].1;
        let (name, reader) = readers
            .reader(target, target.name())
            .map_err(|m| Diagnostic::new(Code::TypeMismatch, request.at, m))?;
        // The leading zero that hides a function is added after parsing.
        let entry = &built_in_name(&request)[1..];
        writeln!(
            readers.source,
            r#"
fn {entry}(source: String) -> Result<{name}, Error> {{
    let c = Cursor(source: source, at: 0, syntax: None)
    let data = {reader}(&mut c, 0)
    if let Some(e) = c.syntax {{
        return Err(e)
    }}
    if skipSpace(&mut c) != -1 {{
        return Err(Error(at: c.at, reason: "unexpected text after the value"))
    }}
    return Ok(try {}data else e => Err(prefix("$", e)))
}}
"#,
            take(target)
        )
        .unwrap();
    }
    let parse = |source: &str| {
        let mut tokens = crate::lexer::lex(source);
        for token in &mut tokens {
            token.span = first.at;
        }
        crate::parser::parse(tokens).map_err(|e| *e)
    };
    let mut file = parse(&readers.source)?;
    let json = parse(crate::library::source("std::json").unwrap())?;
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
    types.local = types
        .local
        .into_iter()
        .map(|(name, d)| (name[1..].into(), d))
        .collect();
    let (module, interface) = interfaces.get_key_value("std::json").unwrap();
    types.bind("json", module, interface);
    for export in &interface.as_ref().unwrap().types {
        types
            .local
            .insert(export.def.name.clone(), export.def.clone());
    }
    for (ty, alias, _) in readers.known {
        if let Ty::Named(d) = ty {
            types.local.insert(alias, d);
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
    };
    for decl in &file.functions {
        let sig = hidden.functions[decl.name.as_str()].as_ref().unwrap();
        let mut lower = FnLower::new(&hidden, decl, sig, strings, built_ins, false);
        lower.built_in = Some(first.clone());
        let (function, _) = lower.finish(decl).map_err(fail)?;
        functions.insert(format!("0{}", decl.name).into(), function);
    }
    Ok(())
}
