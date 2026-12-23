//! The Hex extension for Zed (T441): starts `hex lsp` for `.hex` files.
//!
//! `hex` is the one in Zed's settings (`lsp.hex-lsp.binary.path`), then the
//! one on the worktree's `PATH`, then `~/.hex/bin/hex`, where the installer
//! puts it.

use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

struct Hex;

impl zed::Extension for Hex {
    fn new() -> Self {
        Hex
    }

    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree)
            .ok()
            .and_then(|settings| settings.binary);
        let env = worktree.shell_env();
        let configured = binary.as_ref().and_then(|b| b.path.clone());
        let path = configured
            .or_else(|| worktree.which("hex"))
            .or_else(|| {
                let home = env.iter().find(|(name, _)| name == "HOME")?;
                Some(format!("{}/.hex/bin/hex", home.1))
            })
            .ok_or("`hex` was not found: install it from https://hex.sh/install")?;
        let args = binary
            .and_then(|b| b.arguments)
            .unwrap_or_else(|| vec!["lsp".to_string()]);
        Ok(zed::Command {
            command: path,
            args,
            env,
        })
    }
}

zed::register_extension!(Hex);
