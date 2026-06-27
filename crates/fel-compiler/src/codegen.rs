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
            other => Err(CompileError::unsupported(stmt_kind(other), stmt_line(other))),
        }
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
            other => Err(CompileError::unsupported(expr_kind(other), expr_line(other))),
        }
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

    fn err(&self, e: inkwell::builder::BuilderError) -> CompileError {
        CompileError::new(format!("llvm builder error: {e}"), 0)
    }

    // referenced by later tasks
    #[allow(dead_code)]
    fn alloca(&mut self, name: &str) -> Result<PointerValue<'ctx>, CompileError> {
        self.builder.build_alloca(self.ptr_t(), name).map_err(|e| self.err(e))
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

// `Block` is used by later tasks; keep the import alive.
#[allow(dead_code)]
fn _block_marker(_: &Block) {}
