mod feature;
mod spec;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "fel")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compile a .fel file to a native executable.
    Compile {
        file: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        emit_llvm: bool,
    },
    /// Run a FEL program with the tree-walking interpreter.
    Run { file: PathBuf },
    /// Run the FEL language server over stdio.
    Lsp,
    /// Work with spec files (see docs/specs/format.md).
    Spec {
        #[command(subcommand)]
        cmd: spec::SpecCmd,
    },
    /// Work with features written as rules (see docs/features.md).
    Feature {
        #[command(subcommand)]
        cmd: feature::FeatureCmd,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Compile {
            file,
            out,
            emit_llvm,
        } => run_compile(file, out, emit_llvm),
        Cmd::Run { file } => {
            let src = match std::fs::read_to_string(&file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error: cannot read {}: {e}", file.display());
                    return ExitCode::FAILURE;
                }
            };
            let mut out = std::io::stdout().lock();
            match fel_interp::run_source(&src, &mut out) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Cmd::Spec { cmd } => spec::run(cmd),
        Cmd::Feature { cmd } => feature::run(cmd),
        Cmd::Lsp => {
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            fel_lsp::run(stdin.lock(), stdout.lock());
            ExitCode::SUCCESS
        }
    }
}

#[cfg(not(feature = "native"))]
fn run_compile(_file: PathBuf, _out: Option<PathBuf>, _emit_llvm: bool) -> ExitCode {
    eprintln!(
        "error: this `fel` was built without the `native` feature, so `fel compile` is unavailable"
    );
    eprintln!("rebuild with `cargo build -p fel-cli --features native` (needs LLVM 19)");
    ExitCode::FAILURE
}

#[cfg(feature = "native")]
fn run_compile(file: PathBuf, out: Option<PathBuf>, emit_llvm: bool) -> ExitCode {
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", file.display());
            return ExitCode::FAILURE;
        }
    };

    if emit_llvm {
        match fel_compiler::compile_source(&src, "fel_module") {
            Ok(ir) => {
                print!("{ir}");
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("a");
    let out_path = out.unwrap_or_else(|| PathBuf::from(stem));
    let obj = std::env::temp_dir().join(format!("{stem}.o"));

    if let Err(e) = fel_compiler::compile_to_object(&src, &obj) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }

    let runtime = match fel_compiler::locate_runtime_staticlib() {
        Some(p) => p,
        None => {
            eprintln!("error: libfel_runtime.a not found — run `cargo build -p fel-runtime` first");
            return ExitCode::FAILURE;
        }
    };

    if let Err(e) = fel_compiler::link_executable(&obj, &out_path, &runtime) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    eprintln!("compiled {} -> {}", file.display(), out_path.display());
    ExitCode::SUCCESS
}
