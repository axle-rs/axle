use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{Axle, run};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Projects {
    #[serde(default)]
    filter: Vec<String>,
    #[serde(default)]
    affected: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chosen {
    tasks: Vec<String>,
    #[serde(default)]
    filter: Vec<String>,
    #[serde(default)]
    affected: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    head: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    task: String,
}

const FILTER: &str = "Package selectors, as for --filter: a name such as web, a folder such as ./apps/*, web... for web and what it depends on, ...ui for ui and what depends on it, !docs to leave docs out, or [main] for packages changed since main";
const AFFECTED: &str =
    "Only packages that changed since the base branch, and those that depend on them";

fn tool(
    (name, title, description): (&str, &str, &str),
    properties: &Value,
    required: &[&str],
    annotations: &Value,
) -> Value {
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": annotations,
    })
}

pub(crate) fn list() -> Vec<Value> {
    let filter = json!({ "type": "array", "items": { "type": "string" }, "description": FILTER });
    let affected = json!({ "type": "boolean", "description": AFFECTED });
    let tasks = json!({
        "type": "array",
        "items": { "type": "string" },
        "minItems": 1,
        "description": "Task names such as build or test, or one package's task such as web#build",
    });
    let selected = json!({ "tasks": tasks, "filter": filter, "affected": affected });
    let reading = json!({ "readOnlyHint": true, "openWorldHint": false });
    vec![
        tool(
            (
                "list_projects",
                "List projects",
                "Lists the repository's packages and projects, with their folders, scripts, tasks and the packages each depends on, as axle list --json does.",
            ),
            &json!({ "filter": filter, "affected": affected }),
            &[],
            &reading,
        ),
        tool(
            (
                "show_project",
                "Show a project",
                "Shows one package's or project's final task settings and where each one came from, as axle show --json does.",
            ),
            &json!({ "name": { "type": "string", "description": "The package's name" } }),
            &["name"],
            &reading,
        ),
        tool(
            (
                "list_tasks",
                "List the tasks of a run",
                "Lists every task a run of these tasks would include, in each package, with its description and the tasks it waits for, as axle graph --format json does.",
            ),
            &selected,
            &["tasks"],
            &reading,
        ),
        tool(
            (
                "affected",
                "Find what a change affects",
                "Lists the packages a change affects and why: the files that changed in each, or the dependency that was affected. Compares the working tree with the default base branch unless base or head says otherwise.",
            ),
            &json!({
                "base": { "type": "string", "description": "The branch, tag or commit to compare with" },
                "head": { "type": "string", "description": "The commit to compare, instead of the working tree" },
            }),
            &[],
            &reading,
        ),
        tool(
            (
                "explain_miss",
                "Explain a cache miss",
                "Explains why a task would run instead of coming from the cache: what changed since it last ran, such as a file, an environment variable or a dependency's result.",
            ),
            &json!({ "task": { "type": "string", "description": "One package's task, such as web#build" } }),
            &["task"],
            &reading,
        ),
        tool(
            (
                "run_tasks",
                "Run tasks",
                "Runs tasks as axle run does, dependencies first and from the cache where nothing changed, and answers with each task's status and the last 200 lines of each failed task's output. It doesn't run persistent tasks, such as dev servers, since they never finish.",
            ),
            &selected,
            &["tasks"],
            &json!({
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": false,
            }),
        ),
    ]
}

pub(crate) fn call(
    name: &str,
    arguments: Map<String, Value>,
    axle: &mut impl Axle,
) -> Option<Value> {
    let arguments = Value::Object(arguments);
    let called = match name {
        "list_projects" => read::<Projects>(arguments).map(|projects| {
            let mut command = words(&["list", "--json"]);
            command.extend(chosen(&projects.filter, projects.affected));
            command
        }),
        "show_project" => read::<Project>(arguments).and_then(|project| {
            Ok(vec![
                "show".to_owned(),
                named(project.name, "name must be a package's name")?,
                "--json".to_owned(),
            ])
        }),
        "list_tasks" => read::<Chosen>(arguments).and_then(|tasks| {
            let mut command = vec!["graph".to_owned()];
            command.extend(names(tasks.tasks)?);
            command.push("--format=json".to_owned());
            command.extend(chosen(&tasks.filter, tasks.affected));
            Ok(command)
        }),
        "affected" => read::<Change>(arguments).map(|change| {
            let mut command = words(&["affected", "--json"]);
            command.extend(change.base.map(|base| format!("--base={base}")));
            command.extend(change.head.map(|head| format!("--head={head}")));
            command
        }),
        "explain_miss" => read::<Task>(arguments).and_then(|task| {
            Ok(vec![
                "why".to_owned(),
                "miss".to_owned(),
                named(
                    task.task,
                    "task must be one package's task, such as web#build",
                )?,
            ])
        }),
        "run_tasks" => read::<Chosen>(arguments).and_then(|tasks| {
            let mut command = vec!["run".to_owned()];
            command.extend(names(tasks.tasks)?);
            command.extend(chosen(&tasks.filter, tasks.affected));
            Ok(command)
        }),
        _ => return None,
    };
    Some(match called {
        Ok(command) if name == "run_tasks" => run::tasks(axle, &command),
        Ok(command) => answered(axle, &command),
        Err(message) => refused(&message),
    })
}

fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| format!("Wrong arguments: {error}"))
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn named(name: String, rule: &str) -> Result<String, String> {
    if name.is_empty() || name.starts_with('-') {
        Err(format!("{rule}, not {name:?}"))
    } else {
        Ok(name)
    }
}

fn names(tasks: Vec<String>) -> Result<Vec<String>, String> {
    if tasks.is_empty() {
        return Err("Name at least one task, such as build".to_owned());
    }
    tasks
        .into_iter()
        .map(|task| named(task, "Each task must be a task's name, such as build"))
        .collect()
}

fn chosen(filter: &[String], affected: bool) -> Vec<String> {
    let mut chosen: Vec<String> = filter
        .iter()
        .map(|filter| format!("--filter={filter}"))
        .collect();
    if affected {
        chosen.push("--affected".to_owned());
    }
    chosen
}

pub(crate) fn refused(message: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": message }], "isError": true })
}

fn answered(axle: &mut impl Axle, command: &[String]) -> Value {
    let mut printed = Vec::new();
    let finished = match axle.run(command, &mut |line| printed.push(line.to_owned())) {
        Ok(finished) => finished,
        Err(error) => return refused(&format!("Axle couldn't start: {error}")),
    };
    let printed = printed.join("\n").trim().to_owned();
    let stderr = finished.stderr.trim();
    if !finished.success {
        let text = [printed.as_str(), stderr]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        return refused(&text);
    }
    let mut content = vec![json!({ "type": "text", "text": printed })];
    if !stderr.is_empty() {
        content.push(json!({ "type": "text", "text": stderr }));
    }
    let mut result = json!({ "content": content, "isError": false });
    if let Ok(structured @ Value::Object(_)) = serde_json::from_str::<Value>(&printed) {
        result["structuredContent"] = structured;
    }
    result
}
