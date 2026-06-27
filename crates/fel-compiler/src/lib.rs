mod codegen;
mod error;
mod runtime_decls;
mod symbols;

pub use error::CompileError;

use fel_parser::parse;
use std::path::Path;
use std::process::Command;

pub fn compile_source(src: &str, module_name: &str) -> Result<String, CompileError> {
    let (program, errors) = parse(src);
    if let Some(e) = errors.first() {
        return Err(CompileError::new(
            format!("parse error: {}", e.message),
            e.line,
        ));
    }
    let context = inkwell::context::Context::create();
    let mut cg = codegen::Codegen::new(&context, module_name);
    cg.compile(&program)?;
    Ok(cg.module_ir())
}

pub fn compile_to_object(src: &str, obj: &Path) -> Result<(), CompileError> {
    let (program, errors) = parse(src);
    if let Some(e) = errors.first() {
        return Err(CompileError::new(
            format!("parse error: {}", e.message),
            e.line,
        ));
    }
    let context = inkwell::context::Context::create();
    let mut cg = codegen::Codegen::new(&context, "fel_module");
    cg.compile(&program)?;
    write_object(cg.module(), obj).map_err(|e| CompileError::new(e, 0))
}

use inkwell::context::Context;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
};
use inkwell::OptimizationLevel;

/// Build a trivial module: `main` calls fel_gc_init, fel_display(fel_val_int(42)),
/// fel_gc_shutdown, returns 0. Used only by the spike test.
pub fn build_spike_object(obj_path: &Path) -> Result<(), String> {
    let context = Context::create();
    let module = context.create_module("spike");
    let builder = context.create_builder();

    let i32_t = context.i32_type();
    let i64_t = context.i64_type();
    let void_t = context.void_type();
    let ptr_t = context.ptr_type(inkwell::AddressSpace::default());

    // declarations
    let f_init = module.add_function("fel_gc_init", void_t.fn_type(&[], false), None);
    let f_shutdown = module.add_function("fel_gc_shutdown", void_t.fn_type(&[], false), None);
    let f_val_int = module.add_function("fel_val_int", ptr_t.fn_type(&[i64_t.into()], false), None);
    let f_display =
        module.add_function("fel_display", void_t.fn_type(&[ptr_t.into()], false), None);

    let main_fn = module.add_function("main", i32_t.fn_type(&[], false), None);
    let entry = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(entry);

    builder
        .build_call(f_init, &[], "")
        .map_err(|e| e.to_string())?;
    let v = builder
        .build_call(f_val_int, &[i64_t.const_int(42, false).into()], "v")
        .map_err(|e| e.to_string())?
        .try_as_basic_value()
        .basic()
        .ok_or("fel_val_int returned void")?;
    builder
        .build_call(f_display, &[v.into()], "")
        .map_err(|e| e.to_string())?;
    builder
        .build_call(f_shutdown, &[], "")
        .map_err(|e| e.to_string())?;
    builder
        .build_return(Some(&i32_t.const_int(0, false)))
        .map_err(|e| e.to_string())?;

    write_object(&module, obj_path)
}

/// Link an object file with the prebuilt fel-runtime staticlib into an executable.
pub fn link_executable(
    obj: &Path,
    out: &Path,
    runtime_staticlib: &Path,
) -> Result<(), CompileError> {
    let status = Command::new("cc")
        .arg(obj)
        .arg(runtime_staticlib)
        .arg("-o")
        .arg(out)
        .status()
        .map_err(|e| CompileError::new(format!("failed to invoke linker (cc): {e}"), 0))?;
    if !status.success() {
        return Err(CompileError::new("linker (cc) failed", 0));
    }
    Ok(())
}

/// Best-effort location of libfel_runtime.a within the cargo target tree.
pub fn locate_runtime_staticlib() -> Option<std::path::PathBuf> {
    // Walk up from the current exe (target/<profile>/fel) looking for the archive.
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent();
    while let Some(d) = dir {
        for cand in [
            d.join("libfel_runtime.a"),
            d.join("deps").join("libfel_runtime.a"),
        ] {
            if cand.exists() {
                return Some(cand);
            }
        }
        dir = d.parent();
    }
    None
}

/// Write any module to an object file for the host target.
pub fn write_object(module: &inkwell::module::Module, obj_path: &Path) -> Result<(), String> {
    Target::initialize_native(&InitializationConfig::default())?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let tm = target
        .create_target_machine(
            &triple,
            &TargetMachine::get_host_cpu_name().to_string(),
            &TargetMachine::get_host_cpu_features().to_string(),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or("failed to create target machine")?;
    tm.write_to_file(module, FileType::Object, obj_path)
        .map_err(|e| e.to_string())
}
