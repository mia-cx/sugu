//! An embedded submission is a host call with two checked function names.
//! Neither function escapes as a first-class value.
use super::*;

pub(crate) const MODULE: &str = "std::jobs";
pub(crate) const START: &str = "jobs#start";

pub(crate) fn signatures() -> [HostSig; 2] {
    [Ty::Int, Ty::Array(Rc::new(Ty::Int))].map(|input| HostSig {
        name: START.into(),
        params: vec![
            (Ty::String, Mode::Value),
            (Ty::String, Mode::Value),
            (input, Mode::Value),
        ],
        ret: None,
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Callback {
    Run,
    Then,
}

impl FnLower<'_> {
    pub(super) fn starts_job(&self, callee: &ast::Callee) -> bool {
        !callee.is_type
            && callee.name == "start"
            && callee.qualifier.as_ref().is_some_and(|(alias, at)| {
                self.scope
                    .types
                    .import(alias, *at)
                    .is_ok_and(|(path, _)| path.as_ref() == MODULE)
            })
    }

    /// Printing and host calls have no service of their own but can't run on the worker.
    pub(super) fn effect(&mut self, callee: &ast::Callee) {
        if self.scope.jobs {
            self.uses.push(Use {
                name: match &callee.qualifier {
                    Some((alias, _)) => format!("{alias}#{}", callee.name),
                    None => callee.name.clone(),
                },
                local: None,
                callback: None,
                services: Services::default(),
                provided: self.provided,
                span: callee.span,
            });
        }
    }

    pub(super) fn start_job(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        let find = |label: &str| {
            args.iter()
                .find(|arg| arg.name.as_ref().is_some_and(|(name, _)| name == label))
        };
        let (Some(run), Some(input), Some(then), 3) =
            (find("run"), find("with"), find("then"), args.len())
        else {
            return Err(error(
                Code::NamedArgument,
                span,
                "write `jobs#start(run: work, with: move data, then: finish)`",
            ));
        };
        let mut callback = |arg: &Arg, label, role| {
            let at = arg.value.span;
            Self::check_mode(arg, Mode::Value, label)?;
            let ExprKind::Var(name, _) = &arg.value.kind else {
                return Err(error(
                    Code::TypeMismatch,
                    at,
                    format!("`{label}` takes the name of a function in this script"),
                ));
            };
            let Some((name, sig)) = self.scope.functions.get_key_value(name.as_str()) else {
                return Err(error(
                    Code::UnknownFunction,
                    at,
                    format!("no function `{name}` in this script"),
                ));
            };
            let sig = sig.as_ref().ok_or(None)?;
            if sig.modes != [Mode::Value] {
                return Err(error(
                    Code::ArgumentMode,
                    at,
                    format!("`{name}` must take one argument by value"),
                ));
            }
            self.uses.push(Use {
                name: name.to_string(),
                local: Some(name.clone()),
                callback: Some(role),
                services: if role == Callback::Run {
                    Services::JOBS
                } else {
                    Services::default()
                },
                provided: self.provided,
                span: at,
            });
            Ok((name, sig))
        };
        let (work, worker) = callback(run, "run", Callback::Run)?;
        let (finish, owner) = callback(then, "then", Callback::Then)?;
        let ty = &worker.params[0].1;
        let transfers = |t: &Ty| *t == Ty::Int || matches!(t, Ty::Array(item) if **item == Ty::Int);
        if !transfers(ty) || !worker.ret.as_ref().is_some_and(transfers) {
            return Err(error(
                Code::TypeMismatch,
                run.value.span,
                format!("`{work}` must take and return an Int or Array<Int>"),
            ));
        }
        if worker.ret.as_ref() != Some(&owner.params[0].1) {
            return Err(error(
                Code::TypeMismatch,
                then.value.span,
                format!(
                    "`{finish}` must take the {} returned by `{work}`",
                    worker.ret.as_ref().unwrap()
                ),
            ));
        }
        let mut values = self.arguments(
            callee,
            &[("with".into(), ty.clone())],
            &[Mode::Value],
            [input],
            span,
            out,
        )?;
        let id = self
            .scope
            .hosts
            .iter()
            .position(|(name, sig)| *name == START && sig.params[2].1 == *ty)
            .expect("embedded jobs have both signatures");
        out.push(Stmt::Call {
            callee: Callee::Host(id),
            args: vec![
                Argument::Value(self.fixed(work)),
                Argument::Value(self.fixed(finish)),
                values.pop().unwrap(),
            ],
            span: Offset::between(self.origin, span),
        });
        Ok(())
    }
}

/// Follow local calls, including cycles. Keep the path to the effect for the diagnostic.
pub(super) fn check(uses: &BTreeMap<Rc<str>, Vec<Use>>) -> Result<(), Vec<Diagnostic>> {
    let mut checked = BTreeSet::new();
    for start in uses.values().flatten().filter(|u| u.callback.is_some()) {
        let worker = start.callback == Some(Callback::Run);
        let root = start.name.as_str();
        let mut open = vec![root];
        let mut parent = BTreeMap::new();
        while let Some(name) = open.pop() {
            if !checked.insert((worker, name)) {
                continue;
            }
            for used in &uses[name] {
                if used.callback.is_none()
                    && let Some(local) = &used.local
                {
                    if !checked.contains(&(worker, local.as_ref()))
                        && parent.insert(local.as_ref(), name).is_none()
                    {
                        open.push(local);
                    }
                    continue;
                }
                if !worker && used.callback.is_none() {
                    continue;
                }
                let mut path = vec![name];
                while let Some(previous) = parent.get(path.last().unwrap()) {
                    path.push(*previous);
                }
                path.reverse();
                let effect = if used.callback.is_some() {
                    START
                } else {
                    &used.name
                };
                let role = if worker { "run" } else { "then" };
                path.push(effect);
                let message = format!(
                    "`{root}` can't call `{effect}` as a job's `{role}` function. The calls are `{}`",
                    path.join(" → ")
                );
                return Err(vec![Diagnostic::new(
                    Code::UnsupportedFeature,
                    used.span,
                    message,
                )]);
            }
        }
    }
    Ok(())
}
