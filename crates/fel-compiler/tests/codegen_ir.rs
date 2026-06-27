use fel_compiler::compile_source;

fn ir(src: &str) -> String {
    compile_source(src, "test").expect("compiles")
}

#[test]
fn emits_main_and_fel_main_and_gc() {
    let ir = ir("display(1);");
    assert!(ir.contains("define i32 @main()"), "missing main:\n{ir}");
    assert!(ir.contains("@fel_main"), "missing fel_main:\n{ir}");
    assert!(ir.contains("call") && ir.contains("fel_gc_init"), "missing gc init:\n{ir}");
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
    assert!(err.message.starts_with("not supported in native backend yet"), "{}", err.message);
}
