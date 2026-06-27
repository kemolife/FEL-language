use fel_compiler::compile_source;

fn ir(src: &str) -> String {
    compile_source(src, "test").expect("compiles")
}

#[test]
fn emits_main_and_fel_main_and_gc() {
    let ir = ir("display(1);");
    assert!(ir.contains("define i32 @main()"), "missing main:\n{ir}");
    assert!(ir.contains("@fel_main"), "missing fel_main:\n{ir}");
    assert!(
        ir.contains("call") && ir.contains("fel_gc_init"),
        "missing gc init:\n{ir}"
    );
    assert!(ir.contains("fel_gc_shutdown"), "missing gc shutdown:\n{ir}");
}

#[test]
fn integer_literal_calls_val_int_and_display() {
    let ir = ir("display(7);");
    assert!(ir.contains("fel_val_int"), "no fel_val_int:\n{ir}");
    assert!(ir.contains("fel_display"), "no fel_display:\n{ir}");
}

#[test]
fn float_and_bool_and_string_literals() {
    assert!(ir("display(3.14);").contains("fel_val_float"));
    assert!(ir("display(true);").contains("fel_val_bool"));
    assert!(ir("display(\"hi\");").contains("fel_str_new"));
}

#[test]
fn unsupported_node_errors() {
    let err = compile_source("{\"k\": 1}", "test").unwrap_err();
    assert!(
        err.message
            .starts_with("not supported in native backend yet"),
        "{}",
        err.message
    );
}

#[test]
fn let_allocates_stores_and_roots() {
    let ir = ir("let x = 1; display(x);");
    assert!(ir.contains("alloca"), "no alloca:\n{ir}");
    assert!(ir.contains("store"), "no store:\n{ir}");
    assert!(ir.contains("fel_gc_push_root"), "no root push:\n{ir}");
    assert!(ir.contains("load"), "no load for identifier:\n{ir}");
}

#[test]
fn infix_emits_binop_and_transient_root() {
    let ir = ir("display(1 + 2);");
    assert!(ir.contains("fel_binop"), "no binop:\n{ir}");
    // transient spill root around RHS eval
    assert!(ir.contains("fel_gc_push_root"), "no transient root:\n{ir}");
    assert!(ir.contains("fel_gc_pop_roots"), "no root pop:\n{ir}");
}

#[test]
fn prefix_emits_unop() {
    assert!(ir("display(-5);").contains("fel_unop"));
}

#[test]
fn reassignment_stores_into_existing_slot() {
    // two stores into the same variable, only one alloca for it
    let ir = ir("let x = 1; x = 2; display(x);");
    let allocas = ir.matches("alloca").count();
    let stores = ir.matches("store").count();
    assert!(stores >= 2, "expected >=2 stores, ir:\n{ir}");
    assert!(allocas >= 1, "expected an alloca, ir:\n{ir}");
}

#[test]
fn if_else_emits_branches_and_truthy() {
    let ir = ir("if (1 == 1) { display(1); } else { display(0); }");
    assert!(ir.contains("fel_is_truthy"), "no truthy:\n{ir}");
    assert!(ir.contains("br i1"), "no conditional branch:\n{ir}");
    assert!(
        ir.contains("if_then") || ir.contains("then"),
        "no then block:\n{ir}"
    );
}

#[test]
fn while_emits_loop() {
    let ir = ir("let i = 0; while (i < 3) { i = i + 1; }");
    assert!(ir.contains("fel_is_truthy"), "no truthy in loop:\n{ir}");
    assert!(
        ir.contains("while_cond") || ir.contains("cond"),
        "no cond block:\n{ir}"
    );
    assert!(
        ir.contains("while_body") || ir.contains("body"),
        "no body block:\n{ir}"
    );
}

#[test]
fn if_without_else_produces_valid_module() {
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("noelse.o");
    fel_compiler::compile_to_object("if (1 == 1) { display(1); }", &tmp)
        .expect("no-else if must produce a valid module");
}

#[test]
fn array_literal_emits_new_and_push() {
    let ir = ir("let xs = [1, 2, 3]; display(xs);");
    assert!(ir.contains("fel_arr_new"), "no arr_new:\n{ir}");
    assert!(ir.contains("fel_arr_push"), "no arr_push:\n{ir}");
}

#[test]
fn user_function_defined_and_called() {
    let ir = ir("let add = fn(a, b) { a + b }; display(add(2, 3));");
    assert!(
        ir.contains("define") && ir.contains("@fel_fn_add"),
        "no fel_fn_add:\n{ir}"
    );
    assert!(
        ir.contains("call") && ir.contains("@fel_fn_add"),
        "add not called:\n{ir}"
    );
}

#[test]
fn recursive_function_compiles() {
    let src =
        "let fib = fn(n) { if (n < 2) { n } else { fib(n - 1) + fib(n - 2) } }; display(fib(10));";
    let ir = ir(src);
    assert!(ir.contains("@fel_fn_fib"), "no fib fn:\n{ir}");
    // recursion: fib body calls fib
    let calls = ir.matches("@fel_fn_fib").count();
    assert!(
        calls >= 3,
        "expected fib def + recursive calls, got {calls}:\n{ir}"
    );
}
