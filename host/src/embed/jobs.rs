//! A submission, a calculation and a completion run in that order. The
//! host owns the gaps between them and decides whether to take each step.
use super::*;
use crate::{interface::Interface, lower};
use std::thread::{self, JoinHandle};

/// The checked program contains Rc values, and callbacks belong to the owner
/// thread. Only source and declarations go to the worker. A registration
/// after compilation can't change which names the worker resolves.
pub(super) struct Source {
    text: String,
    modules: Vec<(String, String)>,
    functions: Vec<Declaration>,
}

/// Standalone Rust functions take and return only scalars.
struct Declaration {
    name: String,
    params: Vec<String>,
    result: Option<String>,
}

impl Source {
    pub(super) fn new(runtime: &Runtime, source: &str) -> Self {
        let modules = runtime
            .modules
            .values()
            .flatten()
            .map(|m| (m.path.clone(), format!("{m:#}")))
            .collect();
        let functions = runtime
            .hosts
            .iter()
            .map(|h| &h.sig)
            .filter(|s| !s.name.contains('#'))
            .map(|s| Declaration {
                name: s.name.clone(),
                params: s.params.iter().map(|(ty, _)| ty.to_string()).collect(),
                result: s.ret.as_ref().map(ToString::to_string),
            })
            .collect();
        Self {
            text: source.into(),
            modules,
            functions,
        }
    }

    fn compile(&self) -> interp::Executable {
        let scalar = |name: &str| lower::scalar(name).expect("a registered scalar");
        let mut hosts: Vec<_> = self
            .functions
            .iter()
            .map(|f| HostSig {
                name: f.name.clone(),
                params: f.params.iter().map(|s| (scalar(s), Mode::Value)).collect(),
                ret: f.result.as_deref().map(scalar),
            })
            .collect();
        let mut modules = lower::Interfaces::new();
        for (path, text) in &self.modules {
            let interface = Interface::parse(path, text).expect("a registered interface");
            for export in &interface.exports {
                hosts.push(
                    export
                        .signature
                        .host(lower::host_function(path, &export.name)),
                );
            }
            modules.insert(path.as_str().into(), Some(interface));
        }
        let program = crate::compile_embedded(&self.text, &hosts, &modules)
            .expect("the same script and declarations");
        interp::Executable::link(program)
    }
}

pub(super) struct Limits {
    pub fuel: u64,
    pub heap: usize,
    pub stop: Option<Arc<AtomicBool>>,
}

impl Limits {
    pub(super) fn new(runtime: &Runtime) -> Self {
        Self {
            fuel: runtime.fuel,
            heap: runtime.heap_limit,
            stop: runtime.stop.clone(),
        }
    }

    pub(super) fn check(&self) -> Result<(), CallError> {
        if self
            .stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Relaxed))
        {
            return Err(CallError::Cancelled);
        }
        Ok(())
    }
}

enum Data {
    Int(i32),
    Array(Vec<i32>),
}

impl Data {
    fn take(
        value: interp::Value,
        limits: &Limits,
        span: Span,
        program: &interp::Executable,
    ) -> Result<Self, CallError> {
        limits.check()?;
        match value {
            interp::Value::Int(n) => Ok(Self::Int(n)),
            interp::Value::Array(a) => a
                .transfer(span)
                .map(Self::Array)
                .map_err(|trap| Runtime::failure(program, "", trap)),
            _ => unreachable!("checked job data"),
        }
    }

    fn argument(self) -> interp::Incoming {
        match self {
            Self::Int(n) => interp::Incoming::Value(interp::Value::Int(n)),
            Self::Array(items) => interp::Incoming::Integers(items),
        }
    }
}

/// A successful submission. Drop it to discard the input without starting a thread.
pub struct Job<'s> {
    script: &'s Script,
    run: String,
    then: String,
    input: Data,
    limits: Limits,
    span: Span,
}

impl Runtime {
    /// Calls a function returning nothing with permission to queue one job.
    /// No worker starts until the host calls [`Job::start`].
    pub fn submit<'s>(
        &mut self,
        script: &'s Script,
        name: &str,
        args: impl Arguments,
    ) -> Result<Option<Job<'s>>, CallError> {
        let func = self.find(script, name)?;
        self.compare(func, name, args.shapes(), None)?;
        let args = args.into_values();
        Self::validate(func, name, &args)?;
        let mut limits = Limits::new(self);
        limits.stop.get_or_insert_with(Default::default);
        let (_, queued) = self.execute(&script.program, func, name, args, &mut limits, true)?;
        let Some(queued) = queued else {
            return Ok(None);
        };
        let interp::Pending {
            run,
            then,
            input,
            span,
        } = *queued;
        let input = Data::take(input, &limits, span, &script.program)?;
        Ok(Some(Job {
            script,
            run,
            then,
            input,
            limits,
            span,
        }))
    }
}

/// A worker owned by the host. Dropping this handle cancels and joins it.
pub struct Running<'s> {
    script: &'s Script,
    then: String,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(Data, Limits), CallError>>>,
}

impl<'s> Job<'s> {
    /// Runs the calculation on a new thread with the budget left by submission.
    pub fn start(self) -> Result<Running<'s>, CallError> {
        let Self {
            script,
            run,
            then,
            input,
            mut limits,
            span,
        } = self;
        limits.check()?;
        let source = script.worker.clone().expect("a script with a submission");
        let stop = limits.stop.clone().unwrap();
        let worker = thread::Builder::new()
            .spawn(move || {
                limits.check()?;
                let program = source.compile();
                let func = program.function("", &run).expect("checked worker");
                let (result, _) = Runtime::new().execute(
                    &program,
                    func,
                    &run,
                    vec![input.argument()],
                    &mut limits,
                    false,
                )?;
                let output = Data::take(result.unwrap(), &limits, func.code.origin, &program)?;
                Ok((output, limits))
            })
            .map_err(|error| CallError::Host {
                function: lower::jobs::START.into(),
                message: error.to_string(),
                span,
            })?;
        Ok(Running {
            script,
            then,
            stop,
            worker: Some(worker),
        })
    }
}

impl<'s> Running<'s> {
    /// Whether a join can collect the result now.
    pub fn is_finished(&self) -> bool {
        self.worker.as_ref().unwrap().is_finished()
    }

    /// Requests cancellation without waiting.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Waits for the worker. The host can still discard a successful result.
    pub fn join(mut self) -> Result<Done<'s>, CallError> {
        let (output, limits) = self
            .worker
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|p| std::panic::resume_unwind(p))?;
        limits.check()?;
        Ok(Done {
            script: self.script,
            then: std::mem::take(&mut self.then),
            output,
            limits,
        })
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.stop();
            if let Err(panic) = worker.join()
                && !thread::panicking()
            {
                std::panic::resume_unwind(panic);
            }
        }
    }
}

/// A worker result waiting for the host. Dropping it skips the completion.
pub struct Done<'s> {
    script: &'s Script,
    then: String,
    output: Data,
    limits: Limits,
}

impl Done<'_> {
    /// Calls `then` once on the original runtime, using this job's flag and limits.
    pub fn finish<R: Receives>(mut self, runtime: &mut Runtime) -> Result<R, CallError> {
        if runtime.id != self.script.runtime {
            return Err(CallError::ForeignScript);
        }
        let program = &self.script.program;
        let func = program
            .function("", &self.then)
            .expect("checked completion");
        let shape = module::Shape::Plain(func.code.locals[0].ty.clone());
        runtime.compare(func, &self.then, vec![shape], R::shape())?;
        let (result, _) = runtime.execute(
            program,
            func,
            &self.then,
            vec![self.output.argument()],
            &mut self.limits,
            false,
        )?;
        self.limits.check()?;
        Ok(R::receive(result))
    }
}
