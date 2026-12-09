mod document;
mod model;
mod schema;
mod server;

use std::error::Error;
use std::path::PathBuf;

use lsp_server::{Connection, Message, ProtocolError, Request, RequestId};
use lsp_types::notification::{DidChangeWatchedFiles, Notification as _};
use lsp_types::request::{RegisterCapability, Request as _};
use lsp_types::{
    CompletionOptions, DidChangeWatchedFilesRegistrationOptions, FileSystemWatcher, GlobPattern,
    HoverProviderCapability, InitializeParams, InitializeResult, OneOf, Registration,
    RegistrationParams, SaveOptions, ServerCapabilities, ServerInfo, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions,
};

use crate::server::Server;

pub type Failure = Box<dyn Error + Send + Sync>;

fn capabilities() -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(
                    SaveOptions::default(),
                )),
                ..TextDocumentSyncOptions::default()
            },
        )),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(["\"", "^", "#", "[", "."].map(str::to_owned).to_vec()),
            ..CompletionOptions::default()
        }),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        ..ServerCapabilities::default()
    }
}

const WATCHED: [&str; 2] = ["**/package.json", "**/axle.toml"];

fn watch(params: &InitializeParams) -> Result<Option<Message>, Failure> {
    let supported = params
        .capabilities
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.did_change_watched_files)
        .and_then(|watched| watched.dynamic_registration)
        .unwrap_or(false);
    if !supported {
        return Ok(None);
    }
    let watchers = WATCHED
        .map(|glob| FileSystemWatcher {
            glob_pattern: GlobPattern::String(glob.to_owned()),
            kind: None,
        })
        .to_vec();
    let registration = Registration {
        id: "axle-files".to_owned(),
        method: DidChangeWatchedFiles::METHOD.to_owned(),
        register_options: Some(serde_json::to_value(
            DidChangeWatchedFilesRegistrationOptions { watchers },
        )?),
    };
    Ok(Some(Message::Request(Request::new(
        RequestId::from("axle-files".to_owned()),
        RegisterCapability::METHOD.to_owned(),
        RegistrationParams {
            registrations: vec![registration],
        },
    ))))
}

fn start(params: &InitializeParams, fallback: PathBuf) -> PathBuf {
    params
        .workspace_folders
        .iter()
        .flatten()
        .find_map(|folder| {
            url::Url::parse(folder.uri.as_str())
                .ok()?
                .to_file_path()
                .ok()
        })
        .unwrap_or(fallback)
}

fn explained(error: ProtocolError) -> Failure {
    if error.channel_is_disconnected() {
        "the editor closed the connection".into()
    } else {
        error.into()
    }
}

pub fn serve(connection: &Connection, fallback: PathBuf) -> Result<(), Failure> {
    let (id, params) = connection.initialize_start().map_err(explained)?;
    let params: InitializeParams = serde_json::from_value(params)?;
    connection.initialize_finish(
        id,
        serde_json::to_value(InitializeResult {
            capabilities: capabilities(),
            server_info: Some(ServerInfo {
                name: "axle".to_owned(),
                version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            }),
        })?,
    )?;
    if let Some(request) = watch(&params)? {
        connection.sender.send(request)?;
    }
    let mut server = Server::new(start(&params, fallback));
    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request).map_err(explained)? {
                    return Ok(());
                }
                connection.sender.send(server.request(request).into())?;
            }
            Message::Notification(notification) => {
                for reply in server.notify(notification) {
                    connection.sender.send(reply)?;
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

pub fn run(fallback: PathBuf) -> Result<(), Failure> {
    let (connection, threads) = Connection::stdio();
    serve(&connection, fallback)?;
    drop(connection);
    threads.join()?;
    Ok(())
}
