use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axle_config::{Error, FileKind};
use lsp_server::{Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument, DidOpenTextDocument,
    DidSaveTextDocument, Notification as _, PublishDiagnostics,
};
use lsp_types::request::{Completion, GotoDefinition, HoverRequest, Request as _};
use lsp_types::{
    CodeDescription, CompletionItem, CompletionItemKind, CompletionParams, CompletionResponse,
    CompletionTextEdit, Diagnostic, DiagnosticSeverity, Documentation, GotoDefinitionParams,
    GotoDefinitionResponse, Hover, HoverContents, HoverParams, MarkupContent, MarkupKind,
    NumberOrString, Position, PublishDiagnosticsParams, Range, TextEdit, Uri,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::document::{self, Spot, Target};
use crate::model::{Found, Model, Skipped};
use crate::schema::Schema;

const PAGES: &str = "https://axlers.dev/docs/messages/";
const SOURCE: &str = "axle";
const REFERENCES: [&str; 2] = ["dependsOn", "with"];
const DEPENDENCIES: &str = "implicitDependencies";
const EXTENDS: &str = "extends";

type Suggestion = (String, CompletionItemKind, Option<String>);

fn item(
    range: Range,
    label: String,
    kind: CompletionItemKind,
    detail: Option<String>,
) -> CompletionItem {
    CompletionItem {
        text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
            range,
            label.clone(),
        ))),
        filter_text: Some(label.clone()),
        label,
        kind: Some(kind),
        documentation: detail.filter(|text| !text.is_empty()).map(|value| {
            Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            })
        }),
        ..CompletionItem::default()
    }
}

#[derive(Debug)]
pub(crate) struct Server {
    start: PathBuf,
    model: Model,
    root_schema: Schema,
    project_schema: Schema,
    documents: HashMap<String, String>,
}

pub(crate) fn uri(path: &Path) -> Option<Uri> {
    url::Url::from_file_path(path).ok()?.as_str().parse().ok()
}

fn path(uri: &Uri) -> Option<PathBuf> {
    url::Url::parse(uri.as_str()).ok()?.to_file_path().ok()
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let inside = if let Ok(inside) = path.strip_prefix(root) {
        inside.to_path_buf()
    } else {
        let folder = std::fs::canonicalize(path.parent()?).ok()?;
        folder
            .join(path.file_name()?)
            .strip_prefix(std::fs::canonicalize(root).ok()?)
            .ok()?
            .to_path_buf()
    };
    Some(
        inside
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn markdown(value: String) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: None,
    }
}

fn summary(found: &[Found<'_>]) -> Option<String> {
    let lines: Vec<String> = found
        .iter()
        .map(|Found { project, task }| {
            let runs = match &task.command {
                Some(command) => format!("`{}#{}` runs `{command}`", project.name, task.name),
                None => format!("`{}#{}` has no command", project.name, task.name),
            };
            match &task.description {
                Some(description) => format!("{runs}\n\n{description}"),
                None => runs,
            }
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n\n"))
}

fn last(key: &[String]) -> &str {
    key.last().map_or("", String::as_str)
}

impl Server {
    pub(crate) fn new(start: PathBuf) -> Self {
        let mut server = Self {
            model: Model {
                root: start.clone(),
                ..Model::default()
            },
            start,
            root_schema: Schema::new(axle_config::file_schema(FileKind::Root)),
            project_schema: Schema::new(axle_config::file_schema(FileKind::Package)),
            documents: HashMap::new(),
        };
        server.reload();
        server
    }

    fn reload(&mut self) {
        if let Ok(model) = Model::load(&self.start) {
            self.model = model;
        }
    }

    fn file(&self, uri: &Uri) -> Option<String> {
        let path = path(uri)?;
        if path.file_name()? != axle_config::FILE {
            return None;
        }
        relative(&self.model.root, &path)
    }

    fn schema(&self, kind: FileKind) -> &Schema {
        if kind == FileKind::Root {
            &self.root_schema
        } else {
            &self.project_schema
        }
    }

    pub(crate) fn request(&self, request: Request) -> Response {
        let id = request.id.clone();
        match request.method.as_str() {
            Completion::METHOD => answer(id, request, |params: CompletionParams| {
                self.complete(
                    &params.text_document_position.text_document.uri,
                    params.text_document_position.position,
                )
                .map(CompletionResponse::Array)
            }),
            HoverRequest::METHOD => answer(id, request, |params: HoverParams| {
                let at = params.text_document_position_params;
                self.hover(&at.text_document.uri, at.position)
            }),
            GotoDefinition::METHOD => answer(id, request, |params: GotoDefinitionParams| {
                let at = params.text_document_position_params;
                self.definition(&at.text_document.uri, at.position)
                    .map(GotoDefinitionResponse::Array)
            }),
            _ => Response::new_err(
                id,
                lsp_server::ErrorCode::MethodNotFound as i32,
                format!("axle lsp doesn't handle {}", request.method),
            ),
        }
    }

    pub(crate) fn notify(&mut self, notification: Notification) -> Vec<Message> {
        match notification.method.as_str() {
            DidOpenTextDocument::METHOD => {
                let Some(params) = params::<lsp_types::DidOpenTextDocumentParams>(notification)
                else {
                    return Vec::new();
                };
                let uri = params.text_document.uri;
                self.documents
                    .insert(uri.as_str().to_owned(), params.text_document.text);
                self.publish(&uri).into_iter().collect()
            }
            DidChangeTextDocument::METHOD => {
                let Some(params) = params::<lsp_types::DidChangeTextDocumentParams>(notification)
                else {
                    return Vec::new();
                };
                let uri = params.text_document.uri;
                if let Some(change) = params.content_changes.into_iter().last() {
                    self.documents.insert(uri.as_str().to_owned(), change.text);
                }
                self.publish(&uri).into_iter().collect()
            }
            DidCloseTextDocument::METHOD => {
                let Some(params) = params::<lsp_types::DidCloseTextDocumentParams>(notification)
                else {
                    return Vec::new();
                };
                let uri = params.text_document.uri;
                self.documents.remove(uri.as_str());
                vec![diagnostics_message(uri, Vec::new())]
            }
            DidSaveTextDocument::METHOD | DidChangeWatchedFiles::METHOD => {
                self.reload();
                let open: Vec<Uri> = self
                    .documents
                    .keys()
                    .filter_map(|uri| uri.parse().ok())
                    .collect();
                open.iter().filter_map(|uri| self.publish(uri)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn publish(&self, uri: &Uri) -> Option<Message> {
        let text = self.documents.get(uri.as_str())?;
        let file = self.file(uri)?;
        let kind = self.model.kind(&file);
        let mut found = match axle_config::check_text(&self.model.root, &file, text, kind) {
            Ok(()) => Vec::new(),
            Err(error) => vec![diagnostic(text, &file, &error)],
        };
        if kind == FileKind::Root {
            found.extend(
                self.model
                    .skipped
                    .iter()
                    .map(|skipped| skipped_plugin(text, skipped)),
            );
        }
        Some(diagnostics_message(uri.clone(), found))
    }

    fn complete(&self, uri: &Uri, position: Position) -> Option<Vec<CompletionItem>> {
        let text = self.documents.get(uri.as_str())?;
        let file = self.file(uri)?;
        let offset = document::offset(text, position);
        let context = document::context(text, offset)?;
        let start = document::position(text, offset.saturating_sub(context.typed.len()));
        let range = Range::new(start, position);
        Some(
            self.suggestions(&file, context.spot)
                .into_iter()
                .map(|(label, kind, detail)| item(range, label, kind, detail))
                .collect(),
        )
    }

    fn suggestions(&self, file: &str, spot: Spot) -> Vec<Suggestion> {
        let kind = self.model.kind(file);
        let tasks = |names: Vec<String>| -> Vec<Suggestion> {
            names
                .into_iter()
                .map(|name| (name, CompletionItemKind::REFERENCE, None))
                .collect()
        };
        match spot {
            Spot::Header { path } | Spot::Key { path } if path == ["tasks"] => tasks(
                self.model
                    .task_names()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            ),
            Spot::Header { path } => self
                .schema(kind)
                .keys(&path)
                .into_iter()
                .filter(|key| key.table)
                .map(|key| (key.name, CompletionItemKind::MODULE, Some(key.description)))
                .collect(),
            Spot::Key { path } => self
                .schema(kind)
                .keys(&path)
                .into_iter()
                .map(|key| {
                    (
                        key.name,
                        CompletionItemKind::PROPERTY,
                        Some(key.description),
                    )
                })
                .collect(),
            Spot::Value { key, quoted } => {
                let quote = |text: String| if quoted { text } else { format!("\"{text}\"") };
                if REFERENCES.contains(&last(&key)) {
                    tasks(self.references(file).into_iter().map(quote).collect())
                } else if last(&key) == DEPENDENCIES {
                    tasks(
                        self.model
                            .projects
                            .iter()
                            .map(|project| quote(project.name.clone()))
                            .collect(),
                    )
                } else {
                    self.schema(kind)
                        .values(&key)
                        .into_iter()
                        .map(|value| {
                            let value = if quoted {
                                value.trim_matches('"').to_owned()
                            } else {
                                value
                            };
                            (value, CompletionItemKind::VALUE, None)
                        })
                        .collect()
                }
            }
        }
    }

    fn references(&self, file: &str) -> Vec<String> {
        let names = self.model.task_names();
        let own: Vec<String> = match self.model.kind(file) {
            FileKind::Root => names.iter().map(|name| (*name).to_owned()).collect(),
            _ => self.model.owner(file).map_or_default(|project| {
                project.tasks.iter().map(|task| task.name.clone()).collect()
            }),
        };
        own.into_iter()
            .chain(names.iter().map(|name| format!("^{name}")))
            .chain(self.model.projects.iter().flat_map(|project| {
                project
                    .tasks
                    .iter()
                    .map(move |task| format!("{}#{}", project.name, task.name))
            }))
            .collect()
    }

    fn hover(&self, uri: &Uri, position: Position) -> Option<Hover> {
        let text = self.documents.get(uri.as_str())?;
        let file = self.file(uri)?;
        let kind = self.model.kind(&file);
        match document::target(text, document::offset(text, position))? {
            Target::Key(path) if path.len() == 2 && path[0] == "tasks" => {
                summary(&self.model.tasks(&file, &path[1])).map(markdown)
            }
            Target::Key(path) => self.schema(kind).description(&path).map(markdown),
            Target::Value { key, text } if REFERENCES.contains(&last(&key)) => {
                summary(&self.model.tasks(&file, &text)).map(markdown)
            }
            Target::Value { key, text } if last(&key) == DEPENDENCIES => {
                let project = self.model.package(text.trim_start_matches('!'))?;
                Some(markdown(format!(
                    "`{}` in `{}`",
                    project.name, project.folder
                )))
            }
            Target::Value { .. } => None,
        }
    }

    fn definition(&self, uri: &Uri, position: Position) -> Option<Vec<lsp_types::Location>> {
        let text = self.documents.get(uri.as_str())?;
        let file = self.file(uri)?;
        let found: Vec<axle_query::Location> =
            match document::target(text, document::offset(text, position))? {
                Target::Key(path) if path.len() == 2 && path[0] == "tasks" => self
                    .model
                    .tasks(&file, &path[1])
                    .iter()
                    .filter_map(|found| found.task.defined_at.clone())
                    .collect(),
                Target::Value { key, text } if REFERENCES.contains(&last(&key)) => self
                    .model
                    .tasks(&file, &text)
                    .iter()
                    .filter_map(|found| found.task.defined_at.clone())
                    .collect(),
                Target::Value { key, text } if last(&key) == DEPENDENCIES => self
                    .model
                    .package(text.trim_start_matches('!'))
                    .map(crate::model::Project::manifest)
                    .into_iter()
                    .collect(),
                Target::Value { key, text } if last(&key) == EXTENDS => {
                    let preset = axle_config::preset(&self.model.root, &path(uri)?, &text)?;
                    return Some(vec![lsp_types::Location::new(
                        self::uri(&preset)?,
                        Range::default(),
                    )]);
                }
                Target::Key(_) | Target::Value { .. } => Vec::new(),
            };
        Some(
            found
                .into_iter()
                .filter_map(|location| {
                    let line = u32::try_from(location.line.saturating_sub(1)).ok()?;
                    Some(lsp_types::Location::new(
                        self::uri(&self.model.root.join(&location.file))?,
                        Range::new(Position::new(line, 0), Position::new(line, 0)),
                    ))
                })
                .collect(),
        )
    }
}

fn params<T: DeserializeOwned>(notification: Notification) -> Option<T> {
    serde_json::from_value(notification.params).ok()
}

fn answer<P: DeserializeOwned, R: Serialize>(
    id: RequestId,
    request: Request,
    handle: impl FnOnce(P) -> Option<R>,
) -> Response {
    match serde_json::from_value::<P>(request.params) {
        Ok(params) => Response::new_ok(id, handle(params)),
        Err(error) => Response::new_err(
            id,
            lsp_server::ErrorCode::InvalidParams as i32,
            error.to_string(),
        ),
    }
}

fn diagnostics_message(uri: Uri, diagnostics: Vec<Diagnostic>) -> Message {
    Message::Notification(Notification::new(
        PublishDiagnostics::METHOD.to_owned(),
        PublishDiagnosticsParams {
            uri,
            diagnostics,
            version: None,
        },
    ))
}

fn token_end(text: &str, start: usize) -> usize {
    let rest = &text[start..];
    let end = if let Some(quoted) = rest.strip_prefix('"') {
        quoted.find('"').map_or(rest.len(), |end| end + 2)
    } else {
        rest.find(|char: char| char.is_whitespace() || matches!(char, ',' | ']' | '}' | '='))
            .unwrap_or(rest.len())
    };
    let first = rest.chars().next().map_or(0, char::len_utf8);
    start + end.max(first).min(rest.len())
}

fn line_range(text: &str, line: usize) -> Range {
    let start = document::line_column(text, line, 1);
    let end = text[start..]
        .find('\n')
        .map_or(text.len(), |end| start + end);
    Range::new(
        document::position(text, start),
        document::position(text, end),
    )
}

fn described(
    range: Range,
    severity: DiagnosticSeverity,
    code: &str,
    message: String,
) -> Diagnostic {
    Diagnostic {
        range,
        severity: Some(severity),
        code: Some(NumberOrString::String(code.to_owned())),
        code_description: format!("{PAGES}{code}/")
            .parse()
            .ok()
            .map(|href| CodeDescription { href }),
        source: Some(SOURCE.to_owned()),
        message,
        ..Diagnostic::default()
    }
}

fn skipped_plugin(text: &str, skipped: &Skipped) -> Diagnostic {
    let header = format!("[plugins.{}]", skipped.plugin);
    let line = text
        .lines()
        .position(|line| line.trim() == header)
        .map_or(1, |index| index + 1);
    described(
        line_range(text, line),
        DiagnosticSeverity::WARNING,
        "plugin-skipped",
        skipped.message.clone(),
    )
}

fn diagnostic(text: &str, file: &str, error: &Error) -> Diagnostic {
    let (range, message) = match error {
        Error::Parse {
            file: found,
            line,
            column,
            reason,
        } if found == file && *line > 0 => {
            let start = document::line_column(text, *line, *column);
            (
                Range::new(
                    document::position(text, start),
                    document::position(text, token_end(text, start)),
                ),
                reason.clone(),
            )
        }
        Error::InvalidGlob {
            file: found,
            line,
            column,
            ..
        } if found == file => {
            let start = document::line_column(text, *line, *column);
            (
                Range::new(
                    document::position(text, start),
                    document::position(text, token_end(text, start)),
                ),
                error.to_string(),
            )
        }
        Error::MissingPreset {
            file: found, line, ..
        } if found == file => (line_range(text, *line), error.to_string()),
        _ => (line_range(text, 1), error.to_string()),
    };
    described(range, DiagnosticSeverity::ERROR, error.code(), message)
}
