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
        // The FEL language server is a PHP script shipped with the project.
        // It requires `php` on PATH and `composer install` run in the repo.
        let php = worktree
            .which("php")
            .ok_or_else(|| "php not found on PATH".to_string())?;

        let root = worktree.root_path();
        let server = format!("{root}/bin/fel-lsp");

        Ok(Command {
            command: php,
            args: vec![server],
            env: vec![],
        })
    }
}

zed::register_extension!(FelExtension);
