use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::values::FunctionValue;

/// Handles to every runtime function the codegen calls.
pub struct RuntimeDecls<'ctx> {
    pub val_int: FunctionValue<'ctx>,
    pub val_float: FunctionValue<'ctx>,
    pub val_bool: FunctionValue<'ctx>,
    pub val_null: FunctionValue<'ctx>,
    pub str_new: FunctionValue<'ctx>,
    pub arr_new: FunctionValue<'ctx>,
    pub arr_push: FunctionValue<'ctx>,
    pub binop: FunctionValue<'ctx>,
    pub unop: FunctionValue<'ctx>,
    pub is_truthy: FunctionValue<'ctx>,
    pub display: FunctionValue<'ctx>,
    pub gc_init: FunctionValue<'ctx>,
    pub gc_shutdown: FunctionValue<'ctx>,
    pub gc_push_root: FunctionValue<'ctx>,
    pub gc_pop_roots: FunctionValue<'ctx>,
}

impl<'ctx> RuntimeDecls<'ctx> {
    pub fn declare(context: &'ctx Context, module: &Module<'ctx>) -> Self {
        let i8_t = context.i8_type();
        let i32_t = context.i32_type();
        let i64_t = context.i64_type();
        let f64_t = context.f64_type();
        let void_t = context.void_type();
        let ptr_t = context.ptr_type(inkwell::AddressSpace::default());

        let f = |name: &str, ty: inkwell::types::FunctionType<'ctx>| {
            module.add_function(name, ty, None)
        };

        RuntimeDecls {
            val_int: f("fel_val_int", ptr_t.fn_type(&[i64_t.into()], false)),
            val_float: f("fel_val_float", ptr_t.fn_type(&[f64_t.into()], false)),
            val_bool: f("fel_val_bool", ptr_t.fn_type(&[i8_t.into()], false)),
            val_null: f("fel_val_null", ptr_t.fn_type(&[], false)),
            str_new: f(
                "fel_str_new",
                ptr_t.fn_type(&[ptr_t.into(), i64_t.into()], false),
            ),
            arr_new: f("fel_arr_new", ptr_t.fn_type(&[i64_t.into()], false)),
            arr_push: f(
                "fel_arr_push",
                void_t.fn_type(&[ptr_t.into(), ptr_t.into()], false),
            ),
            binop: f(
                "fel_binop",
                ptr_t.fn_type(&[i8_t.into(), ptr_t.into(), ptr_t.into()], false),
            ),
            unop: f(
                "fel_unop",
                ptr_t.fn_type(&[i8_t.into(), ptr_t.into()], false),
            ),
            is_truthy: f("fel_is_truthy", i8_t.fn_type(&[ptr_t.into()], false)),
            display: f("fel_display", void_t.fn_type(&[ptr_t.into()], false)),
            gc_init: f("fel_gc_init", void_t.fn_type(&[], false)),
            gc_shutdown: f("fel_gc_shutdown", void_t.fn_type(&[], false)),
            gc_push_root: f("fel_gc_push_root", void_t.fn_type(&[ptr_t.into()], false)),
            gc_pop_roots: f("fel_gc_pop_roots", void_t.fn_type(&[i32_t.into()], false)),
        }
    }
}
