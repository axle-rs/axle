use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use axle_test_utils::{TempDir, plugin, repo, write};
use lsp_server::{Connection, Message, Notification, Request, RequestId};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidOpenTextDocument, Exit, Initialized,
    Notification as _, PublishDiagnostics,
};
use lsp_types::request::{
    Completion, GotoDefinition, HoverRequest, Initialize, RegisterCapability, Request as _,
    Shutdown,
};
use lsp_types::{
    ClientCapabilities, CompletionParams, CompletionResponse, DiagnosticSeverity,
    DidChangeTextDocumentParams, DidChangeWatchedFilesClientCapabilities,
    DidChangeWatchedFilesParams, DidChangeWatchedFilesRegistrationOptions,
    DidOpenTextDocumentParams, FileChangeType, FileEvent, GlobPattern, GotoDefinitionParams,
    GotoDefinitionResponse, HoverContents, HoverParams, InitializeParams, InitializedParams,
    Position, PublishDiagnosticsParams, RegistrationParams, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentItem, TextDocumentPositionParams, Uri,
    VersionedTextDocumentIdentifier, WorkspaceClientCapabilities, WorkspaceFolder,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

const UI: &str = "{\n  \"name\": \"ui\",\n  \"scripts\": {\n    \"build\": \"tsc\"\n  }\n}\n";

fn repository() -> TempDir {
    repo(&[
        (
            "package.json",
            r#"{ "name": "root", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("package-lock.json", r#"{ "lockfileVersion": 3 }"#),
        ("axle.toml", ""),
        ("presets/base.toml", ""),
        (
            "packages/web/package.json",
            r#"{ "name": "web", "scripts": { "build": "vite build", "test": "vitest" }, "dependencies": { "ui": "*" } }"#,
        ),
        ("packages/web/axle.toml", ""),
        ("packages/ui/package.json", UI),
    ])
}

fn uri(path: &Path) -> Uri {
    url::Url::from_file_path(path)
        .expect("an absolute path")
        .as_str()
        .parse()
        .expect("a URI")
}

fn file(uri: &Uri) -> PathBuf {
    url::Url::parse(uri.as_str())
        .expect("a URL")
        .to_file_path()
        .expect("a file")
}

struct Client {
    connection: Connection,
    server: Option<JoinHandle<()>>,
    root: PathBuf,
    next: i32,
}

impl Client {
    fn start(root: &Path) -> Self {
        Self::with(root, ClientCapabilities::default())
    }

    fn with(root: &Path, capabilities: ClientCapabilities) -> Self {
        let (server, connection) = Connection::memory();
        let fallback = root.to_path_buf();
        let server = thread::spawn(move || {
            axle_lsp::serve(&server, fallback).expect("the server runs");
        });
        let mut client = Self {
            connection,
            server: Some(server),
            root: root.to_path_buf(),
            next: 0,
        };
        let params = InitializeParams {
            workspace_folders: Some(vec![WorkspaceFolder {
                uri: uri(root),
                name: "repository".to_owned(),
            }]),
            capabilities,
            ..InitializeParams::default()
        };
        let _: serde_json::Value = client.request(Initialize::METHOD, params);
        client.notify(Initialized::METHOD, InitializedParams {});
        client
    }

    fn request<R: DeserializeOwned>(&mut self, method: &str, params: impl Serialize) -> R {
        self.next += 1;
        let id = RequestId::from(self.next);
        self.connection
            .sender
            .send(Message::Request(Request::new(
                id.clone(),
                method.to_owned(),
                params,
            )))
            .expect("sent");
        loop {
            if let Message::Response(response) = self.connection.receiver.recv().expect("an answer")
                && response.id == id
            {
                let result = response.response_result.expect("the request succeeds");
                return serde_json::from_value(result).expect("a result");
            }
        }
    }

    fn notify(&self, method: &str, params: impl Serialize) {
        self.connection
            .sender
            .send(Message::Notification(Notification::new(
                method.to_owned(),
                params,
            )))
            .expect("sent");
    }

    fn diagnostics(&self) -> PublishDiagnosticsParams {
        loop {
            if let Message::Notification(notification) =
                self.connection.receiver.recv().expect("a notification")
                && notification.method == PublishDiagnostics::METHOD
            {
                return serde_json::from_value(notification.params).expect("diagnostics");
            }
        }
    }

    fn open(&self, path: &str, text: &str) -> PublishDiagnosticsParams {
        self.notify(
            DidOpenTextDocument::METHOD,
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem::new(
                    uri(&self.root.join(path)),
                    "toml".to_owned(),
                    1,
                    text.to_owned(),
                ),
            },
        );
        self.diagnostics()
    }

    fn at(&self, path: &str, text: &str, marker: &str) -> TextDocumentPositionParams {
        let offset = text.find(marker).expect("the marker is in the text") + marker.len();
        let line = text[..offset].matches('\n').count();
        let character = offset - text[..offset].rfind('\n').map_or(0, |end| end + 1);
        TextDocumentPositionParams::new(
            TextDocumentIdentifier::new(uri(&self.root.join(path))),
            Position::new(
                u32::try_from(line).expect("small"),
                u32::try_from(character).expect("small"),
            ),
        )
    }

    fn completions(&mut self, path: &str, text: &str, marker: &str) -> Vec<String> {
        let params = CompletionParams {
            text_document_position: self.at(path, text, marker),
            work_done_progress_params: lsp_types::WorkDoneProgressParams::default(),
            partial_result_params: lsp_types::PartialResultParams::default(),
            context: None,
        };
        match self.request::<Option<CompletionResponse>>(Completion::METHOD, params) {
            Some(CompletionResponse::Array(items)) => {
                items.into_iter().map(|item| item.label).collect()
            }
            _ => Vec::new(),
        }
    }

    fn hover(&mut self, path: &str, text: &str, marker: &str) -> String {
        let params = HoverParams {
            text_document_position_params: self.at(path, text, marker),
            work_done_progress_params: lsp_types::WorkDoneProgressParams::default(),
        };
        match self.request::<Option<lsp_types::Hover>>(HoverRequest::METHOD, params) {
            Some(lsp_types::Hover {
                contents: HoverContents::Markup(markup),
                ..
            }) => markup.value,
            _ => String::new(),
        }
    }

    fn definitions(&mut self, path: &str, text: &str, marker: &str) -> Vec<(PathBuf, u32)> {
        let params = GotoDefinitionParams {
            text_document_position_params: self.at(path, text, marker),
            work_done_progress_params: lsp_types::WorkDoneProgressParams::default(),
            partial_result_params: lsp_types::PartialResultParams::default(),
        };
        match self.request::<Option<GotoDefinitionResponse>>(GotoDefinition::METHOD, params) {
            Some(GotoDefinitionResponse::Array(found)) => found
                .into_iter()
                .map(|location| (file(&location.uri), location.range.start.line))
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _: Option<()> = self.request(Shutdown::METHOD, ());
        self.notify(Exit::METHOD, ());
        if let Some(server) = self.server.take() {
            server.join().expect("the server stops");
        }
    }
}

fn same_file(found: &Path, expected: &Path) -> bool {
    found.canonicalize().ok() == expected.canonicalize().ok()
}

#[test]
fn reports_a_mistake_as_you_type_with_its_message_page() {
    let root = repository();
    let client = Client::start(root.path());
    let opened = client.open("packages/web/axle.toml", "[tasks.build]\noutputz = []\n");
    let [mistake] = opened.diagnostics.as_slice() else {
        panic!("one mistake, got {:?}", opened.diagnostics);
    };
    assert_eq!(mistake.range.start, Position::new(1, 0));
    assert_eq!(mistake.range.end, Position::new(1, 7));
    assert!(mistake.message.contains("outputz"), "{}", mistake.message);
    assert_eq!(
        mistake
            .code_description
            .as_ref()
            .map(|found| found.href.as_str()),
        Some("https://axlers.dev/docs/messages/file-has-a-mistake/")
    );
    client.notify(
        DidChangeTextDocument::METHOD,
        DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier::new(opened.uri, 2),
            content_changes: vec![TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "[tasks.build]\noutputs = []\n".to_owned(),
            }],
        },
    );
    assert_eq!(client.diagnostics().diagnostics, []);
}

#[test]
fn leaves_other_toml_files_alone() {
    let root = repository();
    let client = Client::start(root.path());
    client.notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem::new(
                uri(&root.path().join("Cargo.toml")),
                "toml".to_owned(),
                1,
                "[package]
name = \"tool\"
"
                .to_owned(),
            ),
        },
    );
    assert_eq!(client.open("axle.toml", "").diagnostics, []);
}

#[test]
fn says_a_package_file_cant_have_a_name() {
    let root = repository();
    let client = Client::start(root.path());
    let opened = client.open("packages/web/axle.toml", "name = \"web\"\n");
    assert_eq!(opened.diagnostics.len(), 1);
    assert_eq!(client.open("axle.toml", "[tasks.build]\n").diagnostics, []);
}

#[test]
fn completes_keys_values_and_task_names() {
    let root = repository();
    let mut client = Client::start(root.path());
    let text = "[run]\ncontinue = \n\n[tasks.build]\ndependsOn = [\"\"]\nou\n";
    client.open("axle.toml", text);
    let values = client.completions("axle.toml", text, "continue = ");
    assert!(
        values.contains(&"\"dependencies-successful\"".to_owned()),
        "{values:?}"
    );
    let tasks = client.completions("axle.toml", text, "dependsOn = [\"");
    for expected in ["build", "^build", "ui#build", "web#test"] {
        assert!(tasks.contains(&expected.to_owned()), "{tasks:?}");
    }
    let keys = client.completions("axle.toml", text, "\nou");
    assert!(keys.contains(&"outputs".to_owned()), "{keys:?}");
    let package = "[tasks.build]\ndependsOn = [\"\"]\n";
    client.open("packages/web/axle.toml", package);
    let own = client.completions("packages/web/axle.toml", package, "[\"");
    assert!(own.contains(&"test".to_owned()), "{own:?}");
    assert!(!own.contains(&"vitest".to_owned()));
    let top = client.completions("packages/web/axle.toml", "", "");
    assert!(top.contains(&"tags".to_owned()) && !top.contains(&"extends".to_owned()));
}

#[test]
fn warns_of_a_broken_plugin_and_keeps_serving_the_rest() {
    let root = repository();
    let source = plugin("crashes").display().to_string().replace('\\', "/");
    let text = format!(
        "scanImports = false\n\n\n[plugins.crashes]\nsource = \"{source}\"\n\n[tasks.build]\ndependsOn = [\"\"]\n"
    );
    write(root.path(), &[("axle.toml", &text)]);
    let mut client = Client::start(root.path());
    let opened = client.open("axle.toml", &text);
    let [warning] = opened.diagnostics.as_slice() else {
        panic!("one warning, got {:?}", opened.diagnostics);
    };
    assert_eq!(warning.severity, Some(DiagnosticSeverity::WARNING));
    assert_eq!(warning.range.start, Position::new(3, 0));
    assert!(
        warning.message.starts_with(
            "Axle carried on without the plugin crashes, so its projects and tasks are missing"
        ),
        "{}",
        warning.message
    );
    assert_eq!(
        warning
            .code_description
            .as_ref()
            .map(|found| found.href.as_str()),
        Some("https://axlers.dev/docs/messages/plugin-skipped/")
    );
    let tasks = client.completions("axle.toml", &text, "dependsOn = [\"");
    assert!(tasks.contains(&"web#test".to_owned()), "{tasks:?}");
}

#[test]
fn completes_after_an_escape_that_follows_a_letter_outside_ascii() {
    let root = repository();
    let mut client = Client::start(root.path());
    let text = "[tasks.build]\ndependsOn = [\"é\\n";
    client.open("axle.toml", text);
    let found = client.completions("axle.toml", text, "é\\n");
    assert!(found.contains(&"build".to_owned()), "{found:?}");
}

#[test]
fn watches_package_files_and_reads_them_again_when_they_change() {
    let root = repository();
    let capabilities = ClientCapabilities {
        workspace: Some(WorkspaceClientCapabilities {
            did_change_watched_files: Some(DidChangeWatchedFilesClientCapabilities {
                dynamic_registration: Some(true),
                ..DidChangeWatchedFilesClientCapabilities::default()
            }),
            ..WorkspaceClientCapabilities::default()
        }),
        ..ClientCapabilities::default()
    };
    let mut client = Client::with(root.path(), capabilities);
    let Message::Request(request) = client.connection.receiver.recv().expect("a request") else {
        panic!("the server asks to watch files first");
    };
    assert_eq!(request.method, RegisterCapability::METHOD);
    let params: RegistrationParams = serde_json::from_value(request.params).expect("params");
    let options: DidChangeWatchedFilesRegistrationOptions = serde_json::from_value(
        params.registrations[0]
            .register_options
            .clone()
            .expect("options"),
    )
    .expect("watchers");
    let globs: Vec<GlobPattern> = options
        .watchers
        .into_iter()
        .map(|watcher| watcher.glob_pattern)
        .collect();
    assert_eq!(
        globs,
        [
            GlobPattern::String("**/package.json".to_owned()),
            GlobPattern::String("**/axle.toml".to_owned())
        ]
    );
    let text = "[tasks.build]
dependsOn = [\"\"]
";
    client.open("axle.toml", text);
    assert!(
        !client
            .completions("axle.toml", text, "[\"")
            .contains(&"ui#e2e".to_owned())
    );
    let manifest = root.path().join("packages/ui/package.json");
    std::fs::write(
        &manifest,
        UI.replace(
            "\"tsc\"",
            "\"tsc\",
    \"e2e\": \"playwright test\"",
        ),
    )
    .expect("written");
    client.notify(
        DidChangeWatchedFiles::METHOD,
        DidChangeWatchedFilesParams {
            changes: vec![FileEvent::new(uri(&manifest), FileChangeType::CHANGED)],
        },
    );
    client.diagnostics();
    let tasks = client.completions("axle.toml", text, "[\"");
    assert!(tasks.contains(&"ui#e2e".to_owned()), "{tasks:?}");
}

#[test]
fn hovers_with_what_a_key_means_and_what_a_task_runs() {
    let root = repository();
    let mut client = Client::start(root.path());
    let text = "[tasks.build]\ndependsOn = [\"^build\"]\n";
    client.open("packages/web/axle.toml", text);
    let key = client.hover("packages/web/axle.toml", text, "depends");
    assert!(key.contains("waits for"), "{key}");
    let task = client.hover("packages/web/axle.toml", text, "^bu");
    assert_eq!(task, "`ui#build` runs `tsc`");
    let header = client.hover("packages/web/axle.toml", text, "[tasks.bu");
    assert_eq!(header, "`web#build` runs `vite build`");
}

#[test]
fn hovers_with_a_tasks_description() {
    let root = repository();
    std::fs::write(
        root.path().join("packages/ui/axle.toml"),
        "[tasks.build]\ndescription = \"Compiles the components\"\n",
    )
    .expect("written");
    let mut client = Client::start(root.path());
    let text = "[tasks.build]\ndependsOn = [\"^build\"]\n";
    client.open("packages/web/axle.toml", text);
    let task = client.hover("packages/web/axle.toml", text, "^bu");
    assert_eq!(task, "`ui#build` runs `tsc`\n\nCompiles the components");
}

#[test]
fn goes_to_the_script_a_task_runs_and_the_preset_a_file_extends() {
    let root = repository();
    let mut client = Client::start(root.path());
    let text = "[tasks.build]\ndependsOn = [\"^build\"]\n";
    client.open("packages/web/axle.toml", text);
    let found = client.definitions("packages/web/axle.toml", text, "^bu");
    let [(path, line)] = found.as_slice() else {
        panic!("one definition, got {found:?}");
    };
    assert!(same_file(
        path,
        &root.path().join("packages/ui/package.json")
    ));
    assert_eq!(*line, 3);
    let preset = "extends = [\"./presets/base.toml\"]\n";
    client.open("axle.toml", preset);
    let found = client.definitions("axle.toml", preset, "./pre");
    assert!(
        matches!(found.as_slice(), [(path, 0)] if same_file(path, &root.path().join("presets/base.toml"))),
        "{found:?}"
    );
}

#[test]
fn marks_a_mistake_that_starts_with_a_wide_space() {
    let root = repository();
    let client = Client::start(root.path());
    let opened = client.open("axle.toml", "[run]\ncontinue =\u{a0}true\n");
    let [mistake] = opened.diagnostics.as_slice() else {
        panic!("one mistake, got {:?}", opened.diagnostics);
    };
    assert_eq!(mistake.range.start.line, 1);
}
