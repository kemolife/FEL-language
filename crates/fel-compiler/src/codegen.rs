use crate::error::CompileError;
use crate::runtime_decls::RuntimeDecls;
use crate::symbols::SymbolTable;
use fel_ast::{Block, Expr, Program, Stmt};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::values::{BasicValueEnum, FunctionValue, PointerValue};

pub struct Codegen<'ctx> {
    context: &'ctx Context,
    module: Module<'ctx>,
    builder: Builder<'ctx>,
    rt: RuntimeDecls<'ctx>,
    symbols: SymbolTable<'ctx>,
    fel_main: FunctionValue<'ctx>,
    label: u64,
    in_user_fn: bool,
    root_count: u32,
}

impl<'ctx> Codegen<'ctx> {
    pub fn new(context: &'ctx Context, module_name: &str) -> Self {
        let module = context.create_module(module_name);
        let builder = context.create_builder();
        let rt = RuntimeDecls::declare(context, &module);
        let i32_t = context.i32_type();
        let fel_main = module.add_function("fel_main", i32_t.fn_type(&[], false), None);
        Codegen {
            context,
            module,
            builder,
            rt,
            symbols: SymbolTable::new(),
            fel_main,
            label: 0,
            in_user_fn: false,
            root_count: 0,
        }
    }

    pub fn module_ir(&self) -> String {
        self.module.print_to_string().to_string()
    }

    pub fn module(&self) -> &Module<'ctx> {
        &self.module
    }

    fn ptr_t(&self) -> inkwell::types::PointerType<'ctx> {
        self.context.ptr_type(inkwell::AddressSpace::default())
    }

    pub fn compile(&mut self, program: &Program) -> Result<(), CompileError> {
        // fel_main body
        let entry = self.context.append_basic_block(self.fel_main, "entry");
        self.builder.position_at_end(entry);

        for stmt in &program.stmts {
            self.compile_stmt(stmt)?;
        }

        let zero = self.context.i32_type().const_int(0, false);
        self.builder.build_return(Some(&zero)).map_err(|e| self.err(e))?;

        self.add_main_wrapper()?;
        Ok(())
    }

    fn add_main_wrapper(&mut self) -> Result<(), CompileError> {
        let i32_t = self.context.i32_type();
        let main_fn = self.module.add_function("main", i32_t.fn_type(&[], false), None);
        let entry = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(entry);
        self.call_void(self.rt.gc_init, &[])?;
        let exit = self
            .builder
            .build_call(self.fel_main, &[], "exit")
            .map_err(|e| self.err(e))?
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CompileError::new("fel_main returned void", 0))?;
        self.call_void(self.rt.gc_shutdown, &[])?;
        self.builder
            .build_return(Some(&exit.into_int_value()))
            .map_err(|e| self.err(e))?;
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), CompileError> {
        match stmt {
            Stmt::Expr { expr, .. } => {
                self.compile_expr(expr)?;
                Ok(())
            }
            Stmt::Let { name, value, .. } => self.compile_let(name, value.as_ref()),
            Stmt::Assign { name, value, .. } => self.compile_assign(name, value),
            other => Err(CompileError::unsupported(stmt_kind(other), stmt_line(other))),
        }
    }

    fn compile_let(&mut self, name: &str, value: Option<&Expr>) -> Result<(), CompileError> {
        let val = match value {
            Some(e) => self.compile_expr(e)?,
            None => self.call_ptr(self.rt.val_null, &[])?,
        };
        let lbl = self.next_label();
        let slot = self.builder
            .build_alloca(self.ptr_t(), &format!("var_{}_{}", name, lbl))
            .map_err(|e| self.err(e))?;
        self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
        self.symbols.define(name, slot);
        if !self.in_user_fn {
            self.call_void(self.rt.gc_push_root, &[slot.into()])?;
            self.root_count += 1;
        }
        Ok(())
    }

    fn compile_assign(&mut self, name: &str, value: &Expr) -> Result<(), CompileError> {
        let val = self.compile_expr(value)?;
        match self.symbols.resolve(name) {
            Some(slot) => {
                self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
            }
            None => {
                // auto-declare (PHP behavior): alloca + store + root at top level
                let lbl = self.next_label();
                let slot = self.builder
                    .build_alloca(self.ptr_t(), &format!("{}_{}", name, lbl))
                    .map_err(|e| self.err(e))?;
                self.builder.build_store(slot, val).map_err(|e| self.err(e))?;
                self.symbols.define(name, slot);
                if !self.in_user_fn {
                    self.call_void(self.rt.gc_push_root, &[slot.into()])?;
                    self.root_count += 1;
                }
            }
        }
        Ok(())
    }

    /// Returns the FelVal* SSA value for an expression (None-producing nodes return null).
    fn compile_expr(&mut self, expr: &Expr) -> Result<BasicValueEnum<'ctx>, CompileError> {
        match expr {
            // Expr::Int has 3 fields: (i64, String, Span) — adapt from brief's 2-field pattern
            Expr::Int(v, _, _) => self.call_ptr(self.rt.val_int, &[self.context.i64_type().const_int(*v as u64, true).into()]),
            // Expr::Float has 3 fields: (f64, String, Span) — adapt from brief's 2-field pattern
            Expr::Float(v, _, _) => self.call_ptr(self.rt.val_float, &[self.context.f64_type().const_float(*v).into()]),
            Expr::Bool(b, _) => self.call_ptr(self.rt.val_bool, &[self.context.i8_type().const_int(*b as u64, false).into()]),
            Expr::Str(s, _) => self.compile_string(s),
            Expr::Call { func, args, span } => self.compile_call(func, args, span.line),
            Expr::Ident(name, span) => {
                match self.symbols.resolve(name) {
                    Some(slot) => self
                        .builder
                        .build_load(self.ptr_t(), slot, "ld")
                        .map_err(|e| self.err(e)),
                    None => Err(CompileError::unsupported("unknown identifier (builtins not in native backend)", span.line)),
                }
            }
            Expr::Prefix { op, right, .. } => {
                let r = self.compile_expr(right)?;
                let code = if op == "-" { 1u64 } else { 0u64 };
                let opv = self.context.i8_type().const_int(code, false);
                self.call_ptr(self.rt.unop, &[opv.into(), r.into()])
            }
            Expr::If { cond, then, alt, .. } => self.compile_if(cond, then, alt.as_ref()),
            Expr::While { cond, body, .. } => self.compile_while(cond, body),
            Expr::Array { elements, .. } => self.compile_array(elements),
            Expr::Infix { op, left, right, span } => {
                let l = self.compile_expr(left)?;
                // spill-root the left operand across RHS evaluation
                let lbl = self.next_label();
                let slot = self.builder
                    .build_alloca(self.ptr_t(), &format!("troot_{}", lbl))
                    .map_err(|e| self.err(e))?;
                self.builder.build_store(slot, l).map_err(|e| self.err(e))?;
                self.call_void(self.rt.gc_push_root, &[slot.into()])?;
                let r = self.compile_expr(right)?;
                let code = op_code(op).ok_or_else(|| CompileError::unsupported(&format!("operator {op}"), span.line))?;
                let opv = self.context.i8_type().const_int(code, false);
                let res = self.call_ptr(self.rt.binop, &[opv.into(), l.into(), r.into()])?;
                self.pop_roots(1)?;
                Ok(res)
            }
            other => Err(CompileError::unsupported(expr_kind(other), expr_line(other))),
        }
    }

    fn current_fn(&self) -> FunctionValue<'ctx> {
        self.builder
            .get_insert_block()
            .and_then(|b| b.get_parent())
            .expect("builder positioned in a function")
    }

    fn compile_block(&mut self, block: &Block) -> Result<(), CompileError> {
        let roots_before = self.root_count;
        self.symbols.push();
        for stmt in &block.stmts {
            self.compile_stmt(stmt)?;
        }
        self.symbols.pop();
        let added = self.root_count - roots_before;
        if added > 0 {
            self.pop_roots(added)?;
            self.root_count = roots_before;
        }
        Ok(())
    }

    fn compile_if(
        &mut self,
        cond: &Expr,
        then: &Block,
        alt: Option<&Block>,
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        let cond_v = self.compile_expr(cond)?;
        let truthy = self.call_ptr_to_i8(self.rt.is_truthy, &[cond_v.into()])?;
        let cond_bool = self
            .builder
            .build_int_truncate(truthy, self.context.bool_type(), "cb")
            .map_err(|e| self.err(e))?;

        let func = self.current_fn();
        let n = self.next_label();
        let then_bb = self.context.append_basic_block(func, &format!("if_then_{n}"));
        let else_bb = alt.map(|_| self.context.append_basic_block(func, &format!("if_else_{n}")));
        let end_bb = self.context.append_basic_block(func, &format!("if_end_{n}"));

        let target_false = else_bb.unwrap_or(end_bb);
        self.builder
            .build_conditional_branch(cond_bool, then_bb, target_false)
            .map_err(|e| self.err(e))?;

        self.builder.position_at_end(then_bb);
        self.compile_block(then)?;
        self.builder.build_unconditional_branch(end_bb).map_err(|e| self.err(e))?;

        if let (Some(else_bb), Some(alt_block)) = (else_bb, alt) {
            self.builder.position_at_end(else_bb);
            self.compile_block(alt_block)?;
            self.builder.build_unconditional_branch(end_bb).map_err(|e| self.err(e))?;
        }

        self.builder.position_at_end(end_bb);
        self.call_ptr(self.rt.val_null, &[])
    }

    fn compile_while(
        &mut self,
        cond: &Expr,
        body: &Block,
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        let func = self.current_fn();
        let n = self.next_label();
        let cond_bb = self.context.append_basic_block(func, &format!("while_cond_{n}"));
        let body_bb = self.context.append_basic_block(func, &format!("while_body_{n}"));
        let end_bb = self.context.append_basic_block(func, &format!("while_end_{n}"));

        self.builder.build_unconditional_branch(cond_bb).map_err(|e| self.err(e))?;

        self.builder.position_at_end(cond_bb);
        let cond_v = self.compile_expr(cond)?;
        let truthy = self.call_ptr_to_i8(self.rt.is_truthy, &[cond_v.into()])?;
        let cond_bool = self
            .builder
            .build_int_truncate(truthy, self.context.bool_type(), "cb")
            .map_err(|e| self.err(e))?;
        self.builder
            .build_conditional_branch(cond_bool, body_bb, end_bb)
            .map_err(|e| self.err(e))?;

        self.builder.position_at_end(body_bb);
        self.compile_block(body)?;
        self.builder.build_unconditional_branch(cond_bb).map_err(|e| self.err(e))?;

        self.builder.position_at_end(end_bb);
        self.call_ptr(self.rt.val_null, &[])
    }

    fn compile_string(&mut self, s: &str) -> Result<BasicValueEnum<'ctx>, CompileError> {
        let label = self.next_label();
        let gv = self
            .builder
            .build_global_string_ptr(s, &format!("str_{label}"))
            .map_err(|e| self.err(e))?;
        let len = self.context.i64_type().const_int(s.len() as u64, false);
        self.call_ptr(self.rt.str_new, &[gv.as_pointer_value().into(), len.into()])
    }

    fn compile_call(
        &mut self,
        func: &Expr,
        args: &[Expr],
        line: u32,
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        // display(x) special case
        if let Expr::Ident(name, _) = func {
            if name == "display" {
                for a in args {
                    let v = self.compile_expr(a)?;
                    self.call_void(self.rt.display, &[v.into()])?;
                }
                return self.call_ptr(self.rt.val_null, &[]);
            }
        }
        Err(CompileError::unsupported("call to non-display function", line))
    }

    fn compile_array(&mut self, elements: &[Expr]) -> Result<BasicValueEnum<'ctx>, CompileError> {
        let cap = self.context.i64_type().const_int(elements.len() as u64, false);
        let arr = self.call_ptr(self.rt.arr_new, &[cap.into()])?;

        // root the array pointer during element construction
        let lbl = self.next_label();
        let slot = self.builder
            .build_alloca(self.ptr_t(), &format!("arr_tmp_{}", lbl))
            .map_err(|e| self.err(e))?;
        self.builder.build_store(slot, arr).map_err(|e| self.err(e))?;
        self.call_void(self.rt.gc_push_root, &[slot.into()])?;

        for el in elements {
            let v = self.compile_expr(el)?;
            self.call_void(self.rt.arr_push, &[arr.into(), v.into()])?;
        }

        self.pop_roots(1)?;
        Ok(arr)
    }

    // ── helpers ──
    fn next_label(&mut self) -> u64 {
        let l = self.label;
        self.label += 1;
        l
    }

    fn call_ptr(
        &self,
        f: FunctionValue<'ctx>,
        args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
    ) -> Result<BasicValueEnum<'ctx>, CompileError> {
        self.builder
            .build_call(f, args, "c")
            .map_err(|e| self.err(e))?
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CompileError::new("expected a value from runtime call", 0))
    }

    fn call_void(
        &self,
        f: FunctionValue<'ctx>,
        args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
    ) -> Result<(), CompileError> {
        self.builder.build_call(f, args, "").map_err(|e| self.err(e))?;
        Ok(())
    }

    fn call_ptr_to_i8(
        &self,
        f: FunctionValue<'ctx>,
        args: &[inkwell::values::BasicMetadataValueEnum<'ctx>],
    ) -> Result<inkwell::values::IntValue<'ctx>, CompileError> {
        let v = self
            .builder
            .build_call(f, args, "t")
            .map_err(|e| self.err(e))?
            .try_as_basic_value()
            .basic()
            .ok_or_else(|| CompileError::new("expected i8 from runtime call", 0))?;
        Ok(v.into_int_value())
    }

    fn err(&self, e: inkwell::builder::BuilderError) -> CompileError {
        CompileError::new(format!("llvm builder error: {e}"), 0)
    }

    // referenced by later tasks
    #[allow(dead_code)]
    fn alloca(&mut self, name: &str) -> Result<PointerValue<'ctx>, CompileError> {
        self.builder.build_alloca(self.ptr_t(), name).map_err(|e| self.err(e))
    }

    fn pop_roots(&self, n: u32) -> Result<(), CompileError> {
        if n == 0 {
            return Ok(());
        }
        let c = self.context.i32_type().const_int(n as u64, false);
        self.call_void(self.rt.gc_pop_roots, &[c.into()])
    }
}

fn stmt_kind(s: &Stmt) -> &'static str {
    match s {
        Stmt::Let { .. } => "let",
        Stmt::Assign { .. } => "assign",
        Stmt::Return { .. } => "return",
        Stmt::Break { .. } => "break",
        Stmt::Continue { .. } => "continue",
        Stmt::Throw { .. } => "throw",
        Stmt::Import { .. } => "import",
        Stmt::StructDef { .. } => "struct",
        Stmt::InterfaceDef { .. } => "interface",
        Stmt::MethodDef { .. } => "method",
        Stmt::Expr { .. } => "expr",
    }
}

fn stmt_line(s: &Stmt) -> u32 {
    match s {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Break { span }
        | Stmt::Continue { span }
        | Stmt::Throw { span, .. }
        | Stmt::Import { span, .. }
        | Stmt::StructDef { span, .. }
        | Stmt::InterfaceDef { span, .. }
        | Stmt::MethodDef { span, .. }
        | Stmt::Expr { span, .. } => span.line,
    }
}

fn expr_kind(e: &Expr) -> &'static str {
    match e {
        Expr::Ident(..) => "identifier",
        Expr::Int(..) => "int",
        Expr::Float(..) => "float",
        Expr::Str(..) => "string",
        Expr::Bool(..) => "bool",
        Expr::Null(..) => "null",
        Expr::Prefix { .. } => "prefix",
        Expr::Infix { .. } => "infix",
        Expr::If { .. } => "if",
        Expr::While { .. } => "while",
        Expr::ForIn { .. } => "for-in",
        Expr::Func { .. } => "function",
        Expr::Call { .. } => "call",
        Expr::Array { .. } => "array",
        Expr::Hash { .. } => "hash",
        Expr::Index { .. } => "index",
        Expr::StructLit { .. } => "struct literal",
        Expr::Match { .. } => "match",
        Expr::Yield { .. } => "yield",
        Expr::Try { .. } => "try",
    }
}

fn expr_line(e: &Expr) -> u32 {
    use Expr::*;
    match e {
        Ident(_, s) | Bool(_, s) | Null(s) => s.line,
        Int(_, _, s) | Float(_, _, s) | Str(_, s) => s.line,
        Prefix { span, .. }
        | Infix { span, .. }
        | If { span, .. }
        | While { span, .. }
        | ForIn { span, .. }
        | Func { span, .. }
        | Call { span, .. }
        | Array { span, .. }
        | Hash { span, .. }
        | Index { span, .. }
        | StructLit { span, .. }
        | Match { span, .. }
        | Yield { span, .. }
        | Try { span, .. } => span.line,
    }
}

fn op_code(op: &str) -> Option<u64> {
    Some(match op {
        "+" => 1, "-" => 2, "*" => 3, "/" => 4, "%" => 5,
        "==" => 6, "!=" => 7, "<" => 8, ">" => 9, "<=" => 10, ">=" => 11,
        "&&" => 12, "||" => 13,
        _ => return None,
    })
}

// `Block` is used by later tasks; keep the import alive.
#[allow(dead_code)]
fn _block_marker(_: &Block) {}
