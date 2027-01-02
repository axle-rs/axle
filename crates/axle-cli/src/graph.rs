use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use axle_config::Config;
use axle_engine::Failed;
use axle_engine::compare;
use axle_query::Graph;
use axle_repository::{Package, Workspace};
use axle_task_graph::{Plan, Request};
use serde_json::{Value, json};

use crate::arguments::{GraphFormat, GraphOptions};
use crate::output;
use crate::page::{FOLDER, Page};
use crate::repository;

const NAME_LENGTH: usize = 80;
const PAGE: Page = Page {
    html: include_str!("../../../graph/src/page.html"),
    style: include_str!("../../../graph/src/style.css"),
    logic: include_str!(concat!(env!("OUT_DIR"), "/graph.js")),
    app: include_str!(concat!(env!("OUT_DIR"), "/graph-app.js")),
};

enum Drawn {
    Projects(Graph, Vec<Value>),
    Tasks(Graph, Plan),
}

impl Drawn {
    const fn graph(&self) -> &Graph {
        match self {
            Self::Projects(graph, _) | Self::Tasks(graph, _) => graph,
        }
    }
}

pub(crate) fn run(options: &GraphOptions) -> ExitCode {
    let json = matches!(options.format, GraphFormat::Json) && !options.web;
    let shown = repository::configured(repository::plugins(options.affected)).and_then(
        |(workspace, config)| {
            let format = if options.web {
                GraphFormat::Html
            } else {
                options.format
            };
            let drawn = drawn(options, &workspace, &config, format)?;
            let title = title(options);
            let text = match format {
                GraphFormat::Text => text(&drawn),
                GraphFormat::Dot => dot(
                    drawn.graph(),
                    if options.tasks.is_empty() {
                        "projects"
                    } else {
                        "tasks"
                    },
                ),
                GraphFormat::Mermaid => mermaid(drawn.graph()),
                GraphFormat::Json => match &drawn {
                    Drawn::Projects(_, projects) => format!(
                        "{:#}",
                        json!({ "formatVersion": crate::FORMAT_VERSION, "projects": projects })
                    ),
                    Drawn::Tasks(_, plan) => format!(
                        "{:#}",
                        json!({
                            "formatVersion": crate::FORMAT_VERSION,
                            "tasks": axle_query::planned(plan),
                        })
                    ),
                },
                GraphFormat::Svg => {
                    let graph = drawn.graph();
                    axle_query::svg(graph, &axle_query::layout(graph))
                }
                GraphFormat::Html => html(drawn.graph(), &title, options.affected),
            };
            if options.web {
                return web(&workspace.root, &title, &text);
            }
            match &options.output {
                Some(path) => written(path, &text),
                None => Ok(text),
            }
        },
    );
    output::finish(shown, json)
}

fn drawn(
    options: &GraphOptions,
    workspace: &Workspace,
    config: &Config,
    format: GraphFormat,
) -> Result<Drawn, Failed> {
    let request = Request {
        tasks: options.tasks.clone(),
        filters: options.filter.clone(),
        ..Request::default()
    };
    let (mut request, _) = compare::request(
        workspace,
        config,
        request,
        options.affected,
        &(&options.compare).into(),
        &mut |warning| axle_ui::warning(&warning.to_string(), warning.hint()),
    )?;
    let marks_affected = options.affected && matches!(format, GraphFormat::Html | GraphFormat::Svg);
    let affected: HashSet<String> = if !marks_affected {
        HashSet::new()
    } else if options.tasks.is_empty() {
        workspace
            .packages
            .iter()
            .zip(request.affected.iter().flatten())
            .filter(|(_, affected)| **affected)
            .map(|(package, _)| package.name.clone())
            .collect()
    } else {
        let only = Request {
            only: true,
            ..request.clone()
        };
        axle_task_graph::plan(workspace, config, &only)
            .map_err(Failed::from)?
            .tasks
            .iter()
            .map(|task| task.id.to_string())
            .collect()
    };
    if marks_affected {
        request.affected = None;
        request.changes = None;
    }
    let is_affected = |id: &str| affected.contains(id);
    if options.tasks.is_empty() {
        let selected = axle_task_graph::select(workspace, &request).map_err(Failed::from)?;
        for warning in &selected.warnings {
            axle_ui::warning(&warning.to_string(), warning.hint());
        }
        let graph = Graph::of_projects(workspace, &selected.packages, &is_affected);
        let projects = projects(workspace, &graph);
        return Ok(Drawn::Projects(graph, projects));
    }
    let plan = axle_task_graph::plan(workspace, config, &request).map_err(Failed::from)?;
    for warning in &plan.warnings {
        axle_ui::warning(&warning.to_string(), warning.hint());
    }
    Ok(Drawn::Tasks(Graph::of_tasks(&plan, &is_affected), plan))
}

fn projects(workspace: &Workspace, graph: &Graph) -> Vec<Value> {
    graph
        .nodes
        .iter()
        .enumerate()
        .map(|(place, node)| {
            let package = workspace
                .packages
                .iter()
                .find(|package| package.name == node.id);
            json!({
                "name": node.id,
                "path": package.map(|package| package.path.as_str()),
                "kind": package.map(|package| package.kind),
                "dependencies": graph
                    .before(place)
                    .iter()
                    .map(|before| graph.nodes[*before].id.as_str())
                    .collect::<Vec<_>>(),
                "tags": package.map_or(&[][..], |package| &package.tags),
                "uses": package.map_or_else(Vec::new, |package| used(workspace, package)),
            })
        })
        .collect()
}

fn used<'a>(workspace: &Workspace, package: &'a Package) -> Vec<&'a str> {
    let mut used: Vec<&str> = package
        .ranges
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| workspace.packages.iter().all(|other| other.name != *name))
        .collect();
    used.sort_unstable();
    used.dedup();
    used
}

fn title(options: &GraphOptions) -> String {
    if options.tasks.is_empty() {
        "Projects".to_owned()
    } else {
        format!("Tasks: {}", options.tasks.join(", "))
    }
}

fn text(drawn: &Drawn) -> String {
    let (graph, joiner) = match drawn {
        Drawn::Projects(graph, _) => (graph, "uses"),
        Drawn::Tasks(graph, _) => (graph, "after"),
    };
    let lines: Vec<String> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(place, node)| {
            let before: Vec<&str> = graph
                .before(place)
                .iter()
                .map(|before| graph.nodes[*before].id.as_str())
                .collect();
            if before.is_empty() {
                node.id.clone()
            } else {
                format!("{} {joiner} {}", node.id, before.join(", "))
            }
        })
        .collect();
    if lines.is_empty() {
        "Nothing to show.".to_owned()
    } else {
        lines.join("\n")
    }
}

fn dot(graph: &Graph, name: &str) -> String {
    let names: Vec<String> = graph
        .nodes
        .iter()
        .map(|node| node.id.replace('\\', r"\\").replace('"', r#"\""#))
        .collect();
    let nodes = names.iter().map(|name| format!("  \"{name}\";"));
    let edges = graph
        .edges
        .iter()
        .map(|(before, after)| format!("  \"{}\" -> \"{}\";", names[*before], names[*after]));
    let lines: Vec<String> = nodes.chain(edges).collect();
    format!("digraph {name} {{\n{}\n}}", lines.join("\n"))
}

fn mermaid(graph: &Graph) -> String {
    let nodes = graph.nodes.iter().enumerate().map(|(place, node)| {
        let name = node.id.replace('"', "#quot;");
        format!("  n{place}[\"{name}\"]")
    });
    let edges = graph
        .edges
        .iter()
        .map(|(before, after)| format!("  n{before} --> n{after}"));
    let lines: Vec<String> = nodes.chain(edges).collect();
    format!("graph LR\n{}", lines.join("\n"))
}

fn html(graph: &Graph, title: &str, affected: bool) -> String {
    let layout = axle_query::layout(graph);
    let nodes: Vec<Value> = graph
        .nodes
        .iter()
        .zip(&layout.nodes)
        .map(|(node, placed)| {
            json!({
                "id": node.id,
                "kind": node.kind,
                "affected": node.affected,
                "x": placed.x,
                "y": placed.y,
                "width": placed.width,
            })
        })
        .collect();
    let data = json!({
        "title": title,
        "nodes": nodes,
        "edges": graph.edges,
        "width": layout.width,
        "height": layout.height,
        "affected": affected,
    });
    PAGE.with(&data)
}

fn written(path: &Path, text: &str) -> Result<String, Failed> {
    fs::write(path, text).map_err(|error| not_written(path, &error))?;
    Ok(format!("Wrote the graph to {}.", path.display()))
}

fn not_written(path: &Path, error: &std::io::Error) -> Failed {
    Failed::new(
        "graph-not-written",
        &format!(
            "Axle couldn't write the graph to {}: {error}",
            path.display()
        ),
        "Check that the folder exists and can be written.",
    )
}

fn web(root: &Path, title: &str, page: &str) -> Result<String, Failed> {
    let folder = root.join(FOLDER);
    let graphs = folder.join("graph");
    fs::create_dir_all(&graphs).map_err(|error| not_written(&graphs, &error))?;
    axle_engine::caching::ignored(&folder);
    let name: String = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(NAME_LENGTH)
        .collect();
    let name = name.trim_end_matches('-');
    let path = graphs.join(format!("{name}.html"));
    fs::write(&path, page).map_err(|error| not_written(&path, &error))?;
    Ok(if open(&path) {
        format!("Opened {} in your browser.", path.display())
    } else {
        format!(
            "Wrote the graph to {}; open it in your browser.",
            path.display()
        )
    })
}

fn open(path: &Path) -> bool {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    command
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
