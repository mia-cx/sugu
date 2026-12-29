//! The named-against-positional variation. Constructors keep their field names, and
//! calls to a callback, `print` and `Array` stay positional, because they have no names.

use crate::ast::{Expr, Kind, Module, Stmt};
use crate::check::{Diag, Env};
use crate::interface::Names;

/// With `all`, every call with two or more arguments names each of them. Without it,
/// no call names any.
pub fn check(path: &str, ast: &Module, env: &dyn Env, all: bool) -> Vec<Diag> {
    let names = Names::new(path, ast);
    let local = names.interface(true);
    let mut diags = vec![];
    let mut visit = |e: &Expr| {
        let Kind::Call { callee, args } = &e.kind else {
            return;
        };
        let Kind::Name {
            module,
            name,
            is_type: false,
        } = callee.kind
        else {
            return;
        };
        let sig = match module {
            None => local.fns.get(name),
            Some(alias) => names
                .aliases
                .get(alias)
                .and_then(|m| env.interface(m)?.fns.get(name)),
        };
        let Some(sig) = sig else { return };
        let labelled = args.iter().filter(|a| a.0.is_some()).count();
        let message = if all && args.len() > 1 && labelled < args.len() {
            let params: Vec<_> = sig.params.iter().map(|p| format!("{}:", p.name)).collect();
            format!("name every argument of `{name}`: {}", params.join(", "))
        } else if !all && labelled > 0 {
            format!("arguments of `{name}` are given by position, without names")
        } else {
            return;
        };
        diags.push(Diag {
            line: e.line,
            code: "A002",
            message,
        });
    };
    for f in &ast.fns {
        block(&f.body, &mut visit);
    }
    diags
}

fn block(body: &[Stmt], visit: &mut dyn FnMut(&Expr)) {
    for s in body {
        match s {
            Stmt::Let { value, .. } => expr(value, visit),
            Stmt::Assign { place, value } => {
                expr(place, visit);
                expr(value, visit);
            }
            Stmt::If { cond, then, other } => {
                expr(cond, visit);
                block(then, visit);
                block(other, visit);
            }
            Stmt::While { cond, body } => {
                expr(cond, visit);
                block(body, visit);
            }
            Stmt::Return { value, .. } => value.iter().for_each(|v| expr(v, visit)),
            Stmt::Expr(e) => expr(e, visit),
        }
    }
}

fn expr(e: &Expr, visit: &mut dyn FnMut(&Expr)) {
    visit(e);
    match &e.kind {
        Kind::Field(a, _) | Kind::Move(a) | Kind::Neg(a) | Kind::Not(a) => expr(a, visit),
        Kind::Borrow { place, .. } => expr(place, visit),
        Kind::Index(a, b) | Kind::Binary(_, a, b) => {
            expr(a, visit);
            expr(b, visit);
        }
        Kind::Array(items) => items.iter().for_each(|i| expr(i, visit)),
        Kind::Call { args, .. } => args.iter().for_each(|a| expr(&a.1, visit)),
        Kind::Int(_) | Kind::Bool(_) | Kind::Str(_) | Kind::Name { .. } => {}
    }
}
