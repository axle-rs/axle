use axle_repository::{PackageManager, Workspace};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstObject, CstRootNode};

use crate::edits::{self, Change};
use crate::failed::Failed;
use crate::{ci, installs_axle};

const SERVER: &str = "axle";
const LAUNCHER: &str = "node_modules/@axle-rs/axle/bin/axle.js";
const PLUG_AND_PLAY: &str = ".pnp.cjs";
const WORKSPACE_FOLDER: &str = "${workspaceFolder}";
const COMMAND: &str = "axle setup agents";
const AGENTS_FILE: &str = "AGENTS.md";
const GEMINI_FILE: &str = "GEMINI.md";
const SKILL_FILE: &str = ".claude/skills/axle/SKILL.md";
const START: &str = "<!-- Start of Axle's guidance, written by axle setup agents -->";
const END: &str = "<!-- End of Axle's guidance -->";
const GUIDANCE: &str = include_str!("agents/guidance.md");
const SKILL: &str = include_str!("agents/skill.md");
const SKILL_HEADER: &str = "---\nname: axle\ndescription: Builds, tests and checks this repository with Axle, its monorepo build tool. Use it to run build, test, lint or any other package script, to find what a change affects, to work out why a task missed the cache, or to change axle.toml.\n---\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Cursor,
    Vscode,
    Gemini,
}

impl Agent {
    pub const ALL: [Self; 4] = [Self::Claude, Self::Cursor, Self::Vscode, Self::Gemini];

    #[must_use]
    pub const fn file(self) -> &'static str {
        match self {
            Self::Claude => ".mcp.json",
            Self::Cursor => ".cursor/mcp.json",
            Self::Vscode => ".vscode/mcp.json",
            Self::Gemini => ".gemini/settings.json",
        }
    }

    const fn guidance(self) -> &'static str {
        match self {
            Self::Claude => SKILL_FILE,
            Self::Cursor | Self::Vscode | Self::Gemini => AGENTS_FILE,
        }
    }

    const fn servers(self) -> &'static str {
        match self {
            Self::Vscode => "servers",
            Self::Claude | Self::Cursor | Self::Gemini => "mcpServers",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Server(&'static str),
    Guidance(&'static str),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Planned {
    pub changes: Vec<Change>,
    pub kept: Vec<Kept>,
}

pub fn plan(workspace: &Workspace, agents: &[Agent]) -> Result<Planned, Failed> {
    let mut planned = Planned::default();
    for agent in agents {
        let file = agent.file();
        let before = edits::read(&workspace.root, file, COMMAND)?;
        match added(before.as_deref(), *agent, &server(workspace, *agent))? {
            Some(after) => planned.changes.push(Change {
                file: file.to_owned(),
                before,
                after,
            }),
            None => planned.kept.push(Kept::Server(file)),
        }
    }
    let axle = ci::command(workspace);
    let tasks = ci::usual_tasks(workspace);
    let fill = |text: &str| text.replace("{axle}", axle).replace("{tasks}", &tasks);
    for (file, text, header) in [
        (AGENTS_FILE, GUIDANCE, ""),
        (SKILL_FILE, SKILL, SKILL_HEADER),
    ] {
        if !agents.iter().any(|agent| agent.guidance() == file) {
            continue;
        }
        let before = edits::read(&workspace.root, file, COMMAND)?;
        match guided(before.as_deref(), &fill(text), header, file)? {
            Some(after) => planned.changes.push(Change {
                file: file.to_owned(),
                before,
                after,
            }),
            None => planned.kept.push(Kept::Guidance(file)),
        }
    }
    Ok(planned)
}

fn guided(
    before: Option<&str>,
    text: &str,
    header: &str,
    file: &str,
) -> Result<Option<String>, Failed> {
    let block = format!("{START}\n\n{}\n\n{END}", text.trim_end());
    let after = match before.filter(|text| !text.trim().is_empty()) {
        None if header.is_empty() => format!("{block}\n"),
        None => format!("{header}\n{block}\n"),
        Some(before) => match (before.find(START), before.find(END)) {
            (Some(start), Some(end)) if start < end => {
                format!("{}{block}{}", &before[..start], &before[end + END.len()..])
            }
            (None, None) => format!("{}\n\n{block}\n", before.trim_end()),
            _ => {
                return Err(mistake(
                    file,
                    &format!(
                        "it needs both of the lines \"{START}\" and \"{END}\", in that order, around Axle's guidance"
                    ),
                ));
            }
        },
    };
    Ok((before != Some(after.as_str())).then_some(after))
}

fn launcher(workspace: &Workspace) -> (&'static str, Vec<&'static str>) {
    if !installs_axle(workspace) {
        return ("axle", vec!["mcp"]);
    }
    if workspace.package_manager == PackageManager::Yarn
        && workspace.root.join(PLUG_AND_PLAY).exists()
    {
        return ("yarn", vec!["axle", "mcp"]);
    }
    ("node", vec![LAUNCHER, "mcp"])
}

fn server(workspace: &Workspace, agent: Agent) -> CstInputValue {
    let (command, arguments) = launcher(workspace);
    let mut fields = Vec::new();
    if agent == Agent::Vscode {
        fields.push(("type".to_owned(), CstInputValue::String("stdio".to_owned())));
    }
    fields.push((
        "command".to_owned(),
        CstInputValue::String(command.to_owned()),
    ));
    fields.push((
        "args".to_owned(),
        CstInputValue::Array(
            arguments
                .into_iter()
                .map(|argument| CstInputValue::String(argument.to_owned()))
                .collect(),
        ),
    ));
    if agent == Agent::Vscode {
        fields.push((
            "cwd".to_owned(),
            CstInputValue::String(WORKSPACE_FOLDER.to_owned()),
        ));
    }
    CstInputValue::Object(fields)
}

fn added(
    before: Option<&str>,
    agent: Agent,
    server: &CstInputValue,
) -> Result<Option<String>, Failed> {
    let file = agent.file();
    let root = CstRootNode::parse(before.unwrap_or_default(), &ParseOptions::default())
        .map_err(|error| mistake(file, &error.kind().to_string()))?;
    let top = root
        .object_value_or_create()
        .ok_or_else(|| mistake(file, "the file must hold one object"))?;
    let servers = top
        .object_value_or_create(agent.servers())
        .ok_or_else(|| mistake(file, &format!("{} must be an object", agent.servers())))?;
    let mut changed = servers.get(SERVER).is_none();
    if changed {
        servers.append(SERVER, server.clone());
    }
    if agent == Agent::Gemini {
        changed |= reads_guidance(&top, file)?;
    }
    if !changed {
        return Ok(None);
    }
    let mut after = root.to_string();
    if !after.ends_with('\n') {
        after.push('\n');
    }
    Ok(Some(after))
}

fn reads_guidance(top: &CstObject, file: &str) -> Result<bool, Failed> {
    let context = top
        .object_value_or_create("context")
        .ok_or_else(|| mistake(file, "context must be an object"))?;
    let name = |node: &CstNode| {
        node.as_string_lit()
            .and_then(|found| found.decoded_value().ok())
    };
    let Some(found) = context.get("fileName") else {
        context.append("fileName", names(&[AGENTS_FILE, GEMINI_FILE]));
        return Ok(true);
    };
    let value = found.value();
    if let Some(list) = value.as_ref().and_then(CstNode::as_array) {
        if list
            .elements()
            .iter()
            .any(|element| name(element).as_deref() == Some(AGENTS_FILE))
        {
            return Ok(false);
        }
        list.append(CstInputValue::String(AGENTS_FILE.to_owned()));
        return Ok(true);
    }
    match value.as_ref().and_then(name) {
        Some(only) if only == AGENTS_FILE => Ok(false),
        Some(only) => {
            found.set_value(names(&[&only, AGENTS_FILE]));
            Ok(true)
        }
        None => Err(mistake(
            file,
            "context.fileName must be a file name or a list of them",
        )),
    }
}

fn names(names: &[&str]) -> CstInputValue {
    CstInputValue::Array(
        names
            .iter()
            .map(|name| CstInputValue::String((*name).to_owned()))
            .collect(),
    )
}

fn mistake(file: &str, reason: &str) -> Failed {
    Failed::new(
        "file-has-a-mistake",
        &format!("{file} has a mistake: {reason}"),
        format!("Fix {file}, then run axle setup agents again."),
    )
}
