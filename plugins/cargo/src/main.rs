mod files;
mod json;
mod lock;
mod plugin;
mod rpc;
#[cfg(test)]
mod testing;
mod workspace;

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut plugin = plugin::Plugin::default();
    match rpc::serve(io::stdin().lock(), io::stdout().lock(), |method, params| {
        plugin.handle(method, params)
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the cargo plugin couldn't talk to Axle: {error}");
            ExitCode::FAILURE
        }
    }
}
