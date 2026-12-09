use std::process::ExitCode;

use axle_engine::Failed;

pub(crate) fn run() -> ExitCode {
    let start = std::env::current_dir().unwrap_or_default();
    match axle_lsp::run(start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let failed = Failed::new(
                "language-server-stopped",
                &format!("the language server stopped: {error}"),
                "Restart the language server from the editor.",
            );
            axle_ui::error(&failed.message, &failed.hint);
            ExitCode::FAILURE
        }
    }
}
