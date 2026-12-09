use std::process::ExitCode;

use axle_server::Config;
use tokio::net::TcpListener;

async fn stopped() {
    let interrupted = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminated) => {
                tokio::select! {
                    _ = interrupted => {}
                    _ = terminated.recv() => {}
                }
            }
            Err(_) => {
                let _ = interrupted.await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = interrupted.await;
    }
}

async fn start() -> Result<(), String> {
    let config = Config::from_env(|name| std::env::var(name).ok())?;
    let storage = axle_server::storage(&config)?;
    let listener = TcpListener::bind(config.address)
        .await
        .map_err(|error| format!("{} can't be listened on: {error}", config.address))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("the server has no address: {error}"))?;
    println!(
        "axle-server {} listening on http://{address}",
        env!("CARGO_PKG_VERSION")
    );
    axle_server::serve(listener, storage, config, stopped())
        .await
        .map_err(|error| format!("the server stopped: {error}"))
}

const HELP: &str = "\
A remote cache server for Axle, set up with environment variables

Usage: axle-server [--help | --version]

Environment variables:
  AXLE_SERVER_TOKENS           name:access:token items separated by commas, where access is r or rw
  AXLE_SERVER_OPEN             1 lets anyone read and write without a token; not together with tokens
  AXLE_SERVER_STORAGE          a folder, or s3://bucket/prefix (default: data)
  AXLE_SERVER_ADDRESS          the address and port to listen on (default: 0.0.0.0:8080)
  AXLE_SERVER_MAX_AGE          in a folder, remove entries unused for this long (default: 14d)
  AXLE_SERVER_MAX_SIZE         in a folder, remove the least recently used above this size (default: 100GB)
  AXLE_SERVER_MAX_ENTRY        refuse entries larger than this (default: 1GB)
  AXLE_SERVER_HEADER_TIMEOUT   close connections slower than this to send their headers (default: 30s)
  AXLE_SERVER_MAX_CONNECTIONS  the most connections served at once (default: 1024)

Documentation: https://axlers.dev/docs/reference/remote-cache/#running-axle-server";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--version" | "-V"] => {
            println!("axle-server {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        ["--help" | "-h"] => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!(
                "error: axle-server takes no arguments but --help and --version, and got {}\nhint: Set it up with environment variables; run axle-server --help to see them.",
                arguments.join(" ")
            );
            return ExitCode::FAILURE;
        }
    }
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: the server couldn't start: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(start()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
