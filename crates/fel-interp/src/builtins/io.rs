//! Filesystem and stdin builtins.

use std::io::{BufRead, Write};

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── read_file / write_file / readline ────────────────────────────────────────

pub(super) fn builtin_read_file(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("read_file: want 1 STRING arg (path)");
    }
    let path = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("read_file: want 1 STRING arg (path)"),
    };
    if !std::path::Path::new(&path).exists() {
        return err(format!("read_file: file not found: {}", path));
    }
    match std::fs::read_to_string(&path) {
        Ok(contents) => Ok(Value::Str(contents.into())),
        Err(_) => err(format!("read_file: could not read: {}", path)),
    }
}

pub(super) fn builtin_write_file(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("write_file: want 2 args (path, content)");
    }
    let path = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("write_file: arg 1 must be STRING (path)"),
    };
    let content = match &args[1] {
        Value::Str(s) => s.to_string(),
        _ => return err("write_file: arg 2 must be STRING (content)"),
    };
    let bytes = content.as_bytes();
    match std::fs::File::create(&path) {
        Ok(mut f) => match f.write_all(bytes) {
            Ok(()) => Ok(Value::Int(bytes.len() as i64)),
            Err(_) => err(format!("write_file: could not write: {}", path)),
        },
        Err(_) => err(format!("write_file: could not write: {}", path)),
    }
}

pub(super) fn builtin_readline(args: Vec<Value>) -> EvalResult {
    // Optional prompt argument (ignored in non-interactive use, but printed if present)
    if args.len() > 1 {
        return err("readline: want 0 or 1 args (prompt?)");
    }
    if let Some(Value::Str(prompt)) = args.first() {
        // Print prompt without newline, then flush
        print!("{}", prompt);
        let _ = std::io::stdout().flush();
    }
    let stdin = std::io::stdin();
    let mut line = String::new();
    match stdin.lock().read_line(&mut line) {
        Ok(0) => Ok(Value::Null), // EOF
        Ok(_) => {
            // strip trailing newline (matches PHP rtrim($line, "\n"))
            if line.ends_with('\n') {
                line.pop();
            }
            Ok(Value::Str(line.into()))
        }
        Err(_) => Ok(Value::Null),
    }
}
