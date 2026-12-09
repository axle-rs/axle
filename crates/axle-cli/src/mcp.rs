use std::io;
use std::process::ExitCode;

use axle_engine::Failed;

pub(crate) fn run() -> ExitCode {
    let served = std::env::current_exe().and_then(|path| {
        axle_mcp::serve(
            io::stdin().lock(),
            io::stdout().lock(),
            &mut axle_mcp::Program::new(path),
        )
    });
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let failed = Failed::new(
                "mcp-server-stopped",
                &format!("the MCP server stopped: {error}"),
                "Restart the server from the agent.",
            );
            axle_ui::error(&failed.message, &failed.hint);
            ExitCode::FAILURE
        }
    }
}
