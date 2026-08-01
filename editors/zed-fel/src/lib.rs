use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct FelExtension;

impl zed::Extension for FelExtension {
    fn new() -> Self {
        FelExtension
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        // The language server is the `fel` binary's `lsp` subcommand. Prefer a
        // `fel` on PATH (installed toolchain); otherwise fall back to the
        // release build inside the worktree, which is what a repo checkout has
        // after `cargo build --release`.
        let fel = worktree.which("fel").unwrap_or_else(|| {
            let root = worktree.root_path();
            format!("{root}/target/release/fel")
        });

        Ok(Command {
            command: fel,
            args: vec!["lsp".to_string()],
            env: vec![],
        })
    }
}

zed::register_extension!(FelExtension);
