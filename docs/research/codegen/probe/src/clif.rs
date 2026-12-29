//! Typed IR to Cranelift, for the JIT and for object files.

use std::sync::Arc;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    AbiParam, Block, BlockArg, Function as ClifFunction, InstBuilder, MemFlagsData, Signature,
    TrapCode, Type, UserFuncName, Value, types,
};
use cranelift_codegen::isa::{self, CallConv, TargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use sugu::diag::Span;
use sugu::ir::{BinOp, Callee, Function, MAX_CALL_DEPTH, Operand, Program, Rvalue, Stmt, Ty};

use crate::runtime::{self, CALL_DEPTH, DIVIDE_BY_ZERO, OVERFLOW};

struct Ids {
    functions: Vec<FuncId>,
    strings: Vec<DataId>,
    depth: DataId,
    /// print_int, print_bool, print_str, panic.
    runtime: [FuncId; 4],
}

fn clif_type(ty: Ty) -> Type {
    match ty {
        Ty::Int => types::I32,
        Ty::Bool => types::I8,
        Ty::String => types::I64,
    }
}

fn signature(conv: CallConv, params: &[Type], ret: Option<Type>) -> Signature {
    let mut sig = Signature::new(conv);
    sig.params
        .extend(params.iter().map(|ty| AbiParam::new(*ty)));
    sig.returns.extend(ret.map(AbiParam::new));
    sig
}

fn target(triple: Option<&str>, options: &[(&str, &str)]) -> Arc<dyn TargetIsa> {
    let mut flags = settings::builder();
    for (name, value) in options {
        flags.set(name, value).unwrap();
    }
    let builder = match triple {
        Some(triple) => isa::lookup_by_name(triple).unwrap(),
        None => cranelift_native::builder().unwrap(),
    };
    builder.finish(settings::Flags::new(flags)).unwrap()
}

/// Compiles in memory. Returns the program's entry point and its machine code size.
pub fn jit(program: &Program, options: &[(&str, &str)]) -> (Box<dyn Fn()>, usize) {
    let mut builder = JITBuilder::with_isa(target(None, options), default_libcall_names());
    builder.symbol("rt_print_int", runtime::print_int as *const u8);
    builder.symbol("rt_print_bool", runtime::print_bool as *const u8);
    builder.symbol("rt_print_str", runtime::print_str as *const u8);
    builder.symbol("rt_panic", runtime::panic as *const u8);
    let mut module = JITModule::new(builder);
    let (main, size) = compile(&mut module, program);
    module.finalize_definitions().unwrap();
    // SAFETY: `main` was compiled with this signature, and the closure keeps the module alive.
    let entry: extern "C" fn() =
        unsafe { std::mem::transmute(module.get_finalized_function(main)) };
    (
        Box::new(move || {
            let _ = &module;
            entry()
        }),
        size,
    )
}

/// Compiles to an object file for `triple`.
pub fn object(program: &Program, triple: &str) -> Vec<u8> {
    let target = target(Some(triple), &[("is_pic", "true"), ("opt_level", "none")]);
    let mut module =
        ObjectModule::new(ObjectBuilder::new(target, "sugu", default_libcall_names()).unwrap());
    compile(&mut module, program);
    module.finish().emit().unwrap()
}

/// Compiles the whole program into `module`. Returns `main` and the machine
/// code size in bytes.
pub fn compile<M: Module>(module: &mut M, program: &Program) -> (FuncId, usize) {
    let conv = module.target_config().default_call_conv;
    let mut runtime = |name: &str, params: &[Type]| {
        module
            .declare_function(name, Linkage::Import, &signature(conv, params, None))
            .unwrap()
    };
    let runtime = [
        runtime("rt_print_int", &[types::I32]),
        runtime("rt_print_bool", &[types::I32]),
        runtime("rt_print_str", &[types::I64]),
        runtime("rt_panic", &[types::I32; 3]),
    ];
    let depth = module
        .declare_data("rt_depth", Linkage::Export, true, false)
        .unwrap();
    let mut data = DataDescription::new();
    data.define(1u32.to_le_bytes().into());
    module.define_data(depth, &data).unwrap();
    let mut strings = Vec::new();
    for (id, text) in program.strings.iter().enumerate() {
        let bytes = module
            .declare_data(&format!("bytes{id}"), Linkage::Local, false, false)
            .unwrap();
        let mut data = DataDescription::new();
        data.define(if text.is_empty() {
            [0].into()
        } else {
            text.as_bytes().into()
        });
        module.define_data(bytes, &data).unwrap();
        let view = module
            .declare_data(&format!("str{id}"), Linkage::Local, true, false)
            .unwrap();
        let mut data = DataDescription::new();
        let mut contents = vec![0; 8];
        contents.extend(text.len().to_le_bytes());
        data.define(contents.into());
        data.set_align(8);
        let target = module.declare_data_in_data(bytes, &mut data);
        data.write_data_addr(0, target, 0);
        module.define_data(view, &data).unwrap();
        strings.push(view);
    }
    let signatures: Vec<Signature> = program
        .functions
        .iter()
        .map(|function| {
            let params: Vec<Type> = function.locals[..function.param_count]
                .iter()
                .map(|l| clif_type(l.ty))
                .collect();
            signature(conv, &params, function.ret.map(clif_type))
        })
        .collect();
    let functions = program
        .functions
        .iter()
        .zip(&signatures)
        .map(|(function, sig)| {
            module
                .declare_function(&format!("sugu_{}", function.name), Linkage::Export, sig)
                .unwrap()
        })
        .collect();
    let ids = Ids {
        functions,
        strings,
        depth,
        runtime,
    };

    let mut frontend = FunctionBuilderContext::new();
    let mut context = module.make_context();
    let mut size = 0;
    for (index, function) in program.functions.iter().enumerate() {
        context.func = ClifFunction::with_name_signature(
            UserFuncName::user(0, index as u32),
            signatures[index].clone(),
        );
        let builder = FunctionBuilder::new(&mut context.func, &mut frontend);
        Lower {
            builder,
            module,
            ids: &ids,
            function,
            variables: Vec::new(),
            exits: Vec::new(),
        }
        .function();
        module
            .define_function(ids.functions[index], &mut context)
            .unwrap();
        size += context.compiled_code().unwrap().code_buffer().len();
        module.clear_context(&mut context);
    }
    (ids.functions[program.main.unwrap()], size)
}

struct Lower<'a, M: Module> {
    builder: FunctionBuilder<'a>,
    module: &'a mut M,
    ids: &'a Ids,
    function: &'a Function,
    variables: Vec<Variable>,
    /// Where `Break` goes, innermost last.
    exits: Vec<Block>,
}

impl<M: Module> Lower<'_, M> {
    fn function(mut self) {
        let entry = self.builder.create_block();
        self.builder.append_block_params_for_function_params(entry);
        self.builder.switch_to_block(entry);
        self.builder.seal_block(entry);
        for (id, local) in self.function.locals.iter().enumerate() {
            let ty = clif_type(local.ty);
            let variable = self.builder.declare_var(ty);
            let value = if id < self.function.param_count {
                self.builder.block_params(entry)[id]
            } else {
                self.builder.ins().iconst(ty, 0)
            };
            self.builder.def_var(variable, value);
            self.variables.push(variable);
        }
        if !self.block(&self.function.body) {
            if self.function.ret.is_none() {
                self.builder.ins().return_(&[]);
            } else {
                self.builder.ins().trap(TrapCode::unwrap_user(1));
            }
        }
        let config = self.module.target_config();
        self.builder.finalize(config);
    }

    /// Lowers statements in order. Returns whether control cannot fall through.
    fn block(&mut self, stmts: &[Stmt]) -> bool {
        stmts.iter().any(|stmt| self.stmt(stmt))
    }

    fn operand(&mut self, operand: Operand) -> Value {
        match operand {
            Operand::Local(id) => self.builder.use_var(self.variables[id]),
            Operand::Int(n) => self.builder.ins().iconst(types::I32, i64::from(n)),
            Operand::Bool(b) => self.builder.ins().iconst(types::I8, i64::from(b)),
            Operand::Str(id) => {
                let data = self
                    .module
                    .declare_data_in_func(self.ids.strings[id], self.builder.func);
                self.builder.ins().symbol_value(types::I64, data)
            }
        }
    }

    fn runtime(&mut self, index: usize, args: &[Value]) {
        let func = self
            .module
            .declare_func_in_func(self.ids.runtime[index], self.builder.func);
        self.builder.ins().call(func, args);
    }

    /// Panics out of line when `failed` is nonzero, else continues.
    fn check(&mut self, failed: Value, code: i32, span: Span) {
        let (cold, next) = (self.builder.create_block(), self.builder.create_block());
        self.builder.set_cold_block(cold);
        let none: [BlockArg; 0] = [];
        self.builder.ins().brif(failed, cold, &none, next, &none);
        self.builder.switch_to_block(cold);
        self.builder.seal_block(cold);
        let args = [code, span.line as i32, span.col as i32]
            .map(|n| self.builder.ins().iconst(types::I32, i64::from(n)));
        self.runtime(3, &args);
        self.builder.ins().trap(TrapCode::unwrap_user(1));
        self.builder.switch_to_block(next);
        self.builder.seal_block(next);
    }

    fn stmt(&mut self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::Assign { dst, value } => {
                let value = self.rvalue(value);
                self.builder.def_var(self.variables[*dst], value);
            }
            Stmt::Call { callee, args, span } => {
                self.call(*callee, args, *span);
            }
            Stmt::Print(operand) => {
                let value = self.operand(*operand);
                match self.function.operand_ty(*operand) {
                    Ty::Int => self.runtime(0, &[value]),
                    Ty::Bool => {
                        let wide = self.builder.ins().uextend(types::I32, value);
                        self.runtime(1, &[wide]);
                    }
                    Ty::String => self.runtime(2, &[value]),
                }
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond = self.operand(*cond);
                let [then_block, else_block, after] = [(); 3].map(|()| self.builder.create_block());
                let none: [BlockArg; 0] = [];
                self.builder
                    .ins()
                    .brif(cond, then_block, &none, else_block, &none);
                let mut ends = true;
                for (block, body) in [(then_block, then_body), (else_block, else_body)] {
                    self.builder.switch_to_block(block);
                    self.builder.seal_block(block);
                    if !self.block(body) {
                        self.builder.ins().jump(after, &none);
                        ends = false;
                    }
                }
                if ends {
                    return true;
                }
                self.builder.switch_to_block(after);
                self.builder.seal_block(after);
            }
            Stmt::Loop(body) => {
                let (head, exit) = (self.builder.create_block(), self.builder.create_block());
                let none: [BlockArg; 0] = [];
                self.builder.ins().jump(head, &none);
                self.builder.switch_to_block(head);
                self.exits.push(exit);
                if !self.block(body) {
                    self.builder.ins().jump(head, &none);
                }
                self.exits.pop();
                self.builder.seal_block(head);
                self.builder.switch_to_block(exit);
                self.builder.seal_block(exit);
            }
            Stmt::Break => {
                let none: [BlockArg; 0] = [];
                self.builder.ins().jump(*self.exits.last().unwrap(), &none);
                return true;
            }
            Stmt::Return(value) => {
                let value = value.map(|value| self.operand(value));
                self.builder.ins().return_(value.as_slice());
                return true;
            }
        }
        false
    }

    fn call(&mut self, callee: Callee, args: &[Operand], span: Span) -> Option<Value> {
        let Callee::Fn(callee) = callee else {
            panic!("no host functions here")
        };
        let args: Vec<Value> = args.iter().map(|arg| self.operand(*arg)).collect();
        let flags = MemFlagsData::trusted();
        let depth = self
            .module
            .declare_data_in_func(self.ids.depth, self.builder.func);
        let address = self.builder.ins().symbol_value(types::I64, depth);
        let active = self.builder.ins().load(types::I32, flags, address, 0);
        let full = self.builder.ins().icmp_imm_u(
            IntCC::UnsignedGreaterThanOrEqual,
            active,
            i64::from(MAX_CALL_DEPTH),
        );
        self.check(full, CALL_DEPTH, span);
        let deeper = self.builder.ins().iadd_imm_s(active, 1);
        self.builder.ins().store(flags, deeper, address, 0);
        let func = self
            .module
            .declare_func_in_func(self.ids.functions[callee], self.builder.func);
        let call = self.builder.ins().call(func, &args);
        self.builder.ins().store(flags, active, address, 0);
        self.builder.inst_results(call).first().copied()
    }

    fn rvalue(&mut self, value: &Rvalue) -> Value {
        match value {
            Rvalue::Use(operand) => self.operand(*operand),
            Rvalue::Not(operand) => {
                let value = self.operand(*operand);
                self.builder.ins().icmp_imm_u(IntCC::Equal, value, 0)
            }
            Rvalue::Neg { operand, span } => {
                let value = self.operand(*operand);
                let zero = self.builder.ins().iconst(types::I32, 0);
                let (result, failed) = self.builder.ins().ssub_overflow(zero, value);
                self.check(failed, OVERFLOW, *span);
                result
            }
            Rvalue::Call { callee, args, span } => self.call(*callee, args, *span).unwrap(),
            Rvalue::Binary { op, lhs, rhs, span } => {
                let (a, b) = (self.operand(*lhs), self.operand(*rhs));
                let compare = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul => {
                        let ins = self.builder.ins();
                        let (result, failed) = match op {
                            BinOp::Add => ins.sadd_overflow(a, b),
                            BinOp::Sub => ins.ssub_overflow(a, b),
                            _ => ins.smul_overflow(a, b),
                        };
                        self.check(failed, OVERFLOW, *span);
                        return result;
                    }
                    BinOp::Div | BinOp::Rem => return self.divide(*op, a, b, *rhs, *span),
                    BinOp::Lt => IntCC::SignedLessThan,
                    BinOp::Le => IntCC::SignedLessThanOrEqual,
                    BinOp::Gt => IntCC::SignedGreaterThan,
                    BinOp::Ge => IntCC::SignedGreaterThanOrEqual,
                    BinOp::Eq => IntCC::Equal,
                    BinOp::Ne => IntCC::NotEqual,
                };
                self.builder.ins().icmp(compare, a, b)
            }
        }
    }

    fn divide(&mut self, op: BinOp, a: Value, b: Value, divisor: Operand, span: Span) -> Value {
        // A literal other than 0 and -1 can neither divide by zero nor overflow.
        if !matches!(divisor, Operand::Int(n) if n != 0 && n != -1) {
            let zero = self.builder.ins().icmp_imm_u(IntCC::Equal, b, 0);
            self.check(zero, DIVIDE_BY_ZERO, span);
            let negative = self.builder.ins().icmp_imm_s(IntCC::Equal, b, -1);
            if op == BinOp::Rem {
                // INT_MIN % -1 is 0 but traps in hardware, and n % 1 is also 0.
                let one = self.builder.ins().iconst(types::I32, 1);
                let safe = self.builder.ins().select(negative, one, b);
                return self.builder.ins().srem(a, safe);
            }
            let least = self
                .builder
                .ins()
                .icmp_imm_s(IntCC::Equal, a, i64::from(i32::MIN));
            let overflow = self.builder.ins().band(negative, least);
            self.check(overflow, OVERFLOW, span);
        }
        match op {
            BinOp::Div => self.builder.ins().sdiv(a, b),
            _ => self.builder.ins().srem(a, b),
        }
    }
}
