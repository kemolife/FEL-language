//! Compiles the checks of a spec into a Rust program that runs them.
//!
//! The program prints `run LINE` before each check, then `ok LINE` or
//! `fail LINE MESSAGE`, and `done` at the end. If it stops early, the last `run`
//! line shows which check was responsible.

use crate::expr::Node;
use crate::signature::{Scalar, Signature, Ty};
use crate::{Check, Spec};
use std::fmt::Write;

const SUPPORT: &str = include_str!("../template/support.rs");
const PROPERTY: &str = include_str!("../template/property.rs");

/// The library that holds the module. The constant fixes the signature.
pub(crate) fn library(spec: &Spec) -> String {
    let sig = &spec.signature;
    format!(
        "#![forbid(unsafe_code)]\nmod module;\npub use module::{0};\nconst _: {1} = module::{0};\n",
        sig.name,
        sig.rust_fn_pointer()
    )
}

pub(crate) fn program(spec: &Spec) -> String {
    let mut out = String::from("#![allow(warnings, clippy::all)]\n");
    let _ = writeln!(
        out,
        "const SUBJECT: {} = fel_verify::{};",
        spec.signature.rust_fn_pointer(),
        spec.signature.name
    );
    out.push_str(SUPPORT);
    out.push_str(PROPERTY);
    out.push_str("\nfn main() {\n    quiet_panics();\n");
    for c in &spec.examples {
        let _ = writeln!(
            out,
            "    example({}, || {});",
            c.line,
            outcome(c, &spec.signature)
        );
    }
    for c in &spec.invariants {
        out.push_str(&invariant(c, &spec.signature));
    }
    out.push_str("    println!(\"done\");\n}\n");
    out
}

/// Variables become a nested pair, `(a, (b, (c, ())))`, so that any number of them
/// works the same way.
fn invariant(check: &Check, sig: &Signature) -> String {
    let mut edges = String::from("vec![()]");
    let mut inputs = String::from("Just(())");
    let mut pattern = String::from("()");
    for v in check.vars.iter().rev() {
        let ty = v.ty.rust_owned();
        edges = format!(
            "{{ let rest = {edges}; <{ty}>::edges().into_iter().flat_map(|e| \
             rest.iter().map(move |r| (e.clone(), r.clone())).collect::<Vec<_>>())\
             .collect::<Vec<_>>() }}"
        );
        inputs = format!("(<{ty}>::random(), {inputs})");
        pattern = format!("(v_{}, {pattern})", v.name);
    }
    let shown: Vec<String> = check
        .vars
        .iter()
        .map(|v| format!("{} = {{v_{0}:?}}", v.name))
        .collect();
    format!(
        "    invariant({}, {edges}, {inputs}, |{pattern}| format!(\"{}\"), |{pattern}| {});\n",
        check.line,
        shown.join(", "),
        outcome(check, sig)
    )
}

/// A block of type `Result<(), String>`.
fn outcome(check: &Check, sig: &Signature) -> String {
    match &check.expr {
        Node::Bin {
            op, left, right, ..
        } if op == "==" => format!("equal({}, {})", rust(left, sig), rust(right, sig)),
        other => format!("holds({})", rust(other, sig)),
    }
}

/// An expression that gives an owned value.
fn rust(node: &Node, sig: &Signature) -> String {
    match node {
        Node::Int(v) => format!("{v}i64"),
        Node::Float(v) => format!("{v:?}f64"),
        Node::Bool(v) => v.to_string(),
        Node::Str(v) => format!("{v:?}.to_string()"),
        Node::List(item, nodes) => {
            let items: Vec<String> = nodes.iter().map(|n| rust(n, sig)).collect();
            let ty = Ty::List(*item).rust_owned();
            format!("{{ let v: {ty} = vec![{}]; v }}", items.join(", "))
        }
        Node::Var(name, _) => format!("v_{name}.clone()"),
        Node::ToFloat(n) => format!("({} as f64)", rust(n, sig)),
        Node::Len(n) => format!("{}.length()", rust(n, sig)),
        Node::Call(args) => {
            let args: Vec<String> = args
                .iter()
                .map(|a| {
                    let borrow = if a.ty(sig).is_copy() { "" } else { "&" };
                    format!("{borrow}{}", rust(a, sig))
                })
                .collect();
            format!("counted(SUBJECT({}))", args.join(", "))
        }
        Node::Not(n) => format!("(!{})", rust(n, sig)),
        Node::Neg(Scalar::Float, n) => format!("(-{})", rust(n, sig)),
        Node::Neg(_, n) => format!("int_sub(0, {})", rust(n, sig)),
        Node::Bin {
            op,
            operands,
            left,
            right,
        } => {
            let (l, r) = (rust(left, sig), rust(right, sig));
            let helper = match (op.as_str(), *operands) {
                ("==", _) => return format!("{l}.same(&{r})"),
                ("!=", _) => return format!("(!{l}.same(&{r}))"),
                ("+", Ty::STR) => "concat",
                ("+", Ty::INT) => "int_add",
                ("-", Ty::INT) => "int_sub",
                ("*", Ty::INT) => "int_mul",
                ("/", Ty::INT) => "int_div",
                ("%", Ty::INT) => "int_rem",
                ("/", _) => "float_div",
                ("%", _) => "float_rem",
                _ => return format!("({l} {op} {r})"),
            };
            format!("{helper}({l}, {r})")
        }
    }
}
