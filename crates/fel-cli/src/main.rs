mod feature;
mod spec;

use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "fel", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Work with features written as rules (see docs/features.md).
    Feature {
        #[command(subcommand)]
        cmd: feature::FeatureCmd,
    },
    /// Work with spec files (see docs/specs/format.md).
    Spec {
        #[command(subcommand)]
        cmd: spec::SpecCmd,
    },
}

fn main() -> ExitCode {
    match Cli::parse().cmd {
        Cmd::Feature { cmd } => feature::run(cmd),
        Cmd::Spec { cmd } => spec::run(cmd),
    }
}
