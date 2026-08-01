//! Interpreter unit tests, one module per domain. Shared helpers live here.

mod builtins;
mod date;
mod eval;
mod expr;
mod generator;
mod http;
mod imports;
mod io_json;
mod operator;
mod overflow;

use fel_ast::Program;

use crate::eval::Interp;
use crate::signal::Signal;
use crate::value::Value;
use crate::SharedWriter;

fn parse_or_panic(src: &str) -> Program {
    let (program, errors) = fel_parser::parse(src);
    assert!(errors.is_empty(), "parse errors: {:?}", errors);
    program
}

/// Evaluate `src` and return its final value, mapping a runtime error to `Err`.
fn eval_str(src: &str) -> Result<Value, String> {
    let program = parse_or_panic(src);
    match Interp::new().eval_program(&program) {
        Ok(v) => Ok(v),
        Err(Signal::Return(v)) => Ok(v),
        Err(Signal::Error(m)) => Err(m),
        Err(other) => Err(format!("unexpected signal: {:?}", other)),
    }
}

/// Evaluate `src` and return whatever it wrote to the output sink. Runtime
/// errors are ignored: the assertion under test is the output produced so far.
fn run_capture(src: &str) -> String {
    let program = parse_or_panic(src);
    let buf = SharedWriter::new();
    let mut interp = Interp::with_output(Box::new(buf.clone()));
    let _ = interp.eval_program(&program);
    String::from_utf8(buf.bytes()).unwrap()
}
