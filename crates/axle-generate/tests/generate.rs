use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use axle_generate::{
    Choices, Contents, Creates, Error, Generator, Project, Repository, inside, render,
};
use tempfile::TempDir;

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn repository() -> Repository {
    Repository {
        root: "/repository".to_owned(),
        package_manager: "pnpm".to_owned(),
        axle_version: "1.2.3".to_owned(),
    }
}

fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().expect("a temporary folder");
    for (file, text) in files {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().expect("a parent folder")).expect("the folder");
        fs::write(path, text).expect("the file");
    }
    dir
}

fn mistake(dir: &Path) -> String {
    match Generator::read("component", dir) {
        Err(Error::Mistake { reason, .. }) => reason,
        other => panic!("expected a mistake, got {other:?}"),
    }
}

#[test]
fn fills_placeholders_and_filters_them() {
    let given = values(&[("name", "date pickerHTMLView2"), ("package", "web")]);
    assert_eq!(
        render(
            "{{ name }}|{{kebab(name)}}|{{ snake( name ) }}|{{ camel(name) }}|{{ pascal(name) }}|{{ upper(snake(name)) }}|{{ lower(package) }}",
            &given,
            &[]
        ),
        Ok("date pickerHTMLView2|date-picker-html-view2|date_picker_html_view2|datePickerHtmlView2|DatePickerHtmlView2|DATE_PICKER_HTML_VIEW2|web".to_owned())
    );
    assert_eq!(
        render(
            "@acme/ui-kit {{ pascal(name) }}",
            &values(&[("name", "@acme/ui-kit")]),
            &[]
        ),
        Ok("@acme/ui-kit AcmeUiKit".to_owned())
    );
}

#[test]
fn leaves_other_braces_alone() {
    let given = values(&[("name", "x")]);
    for text in [
        "<div style={{ color: 'red' }} />",
        "{{ a || b }}",
        "{{",
        "}} {{ unclosed",
        "{{{ nested }",
    ] {
        assert_eq!(render(text, &given, &[]), Ok(text.to_owned()), "{text}");
    }
    assert_eq!(
        render("{{ \"{{\" }} name }}", &given, &[]),
        Ok("{{ name }}".to_owned())
    );
}

#[test]
fn names_the_line_of_a_mistake() {
    let given = values(&[("name", "x")]);
    assert_eq!(
        render("one\ntwo {{ nmae }}", &given, &[]),
        Err("line 2: the generator has no variable named nmae".to_owned())
    );
    assert_eq!(
        render("{{ title(name) }}", &given, &[]),
        Err("line 1: there's no filter named title; the filters are kebab, camel, pascal, snake, upper, lower, folder".to_owned())
    );
}

#[test]
fn reads_variables_in_their_order_and_checks_values() {
    let dir = folder(&[
        (
            "generator.toml",
            "description = \"A component\"\ndestination = \"packages/{{ package }}/src\"\n\n[variables.name]\nprompt = \"The component's name\"\nhelp = \"In PascalCase, such as Button.\"\npattern = \"[A-Z][A-Za-z0-9]*\"\n\n[variables.package]\nchoices = \"packages\"\n\n[variables.style]\nchoices = [\"css\", \"none\"]\ndefault = \"css\"\n",
        ),
        ("files/x.txt", ""),
    ]);
    let generator = Generator::read("component", dir.path()).expect("the generator");
    assert_eq!(generator.description, "A component");
    let names: Vec<&str> = generator
        .variables
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    assert_eq!(names, ["name", "package", "style"]);
    let [name, package, style] = &generator.variables[..] else {
        panic!("three variables");
    };
    assert_eq!(name.prompt, "The component's name");
    assert_eq!(package.prompt, "package");
    assert_eq!(package.choices, Some(Choices::Packages));
    assert_eq!(style.default.as_deref(), Some("css"));
    let packages = ["web".to_owned()];
    assert_eq!(name.check("Button", &packages), Ok(()));
    assert_eq!(
        name.check("Button!", &packages),
        Err("it must match [A-Z][A-Za-z0-9]*. In PascalCase, such as Button.".to_owned())
    );
    assert_eq!(
        name.check("", &packages),
        Err("it can't be empty".to_owned())
    );
    assert_eq!(
        package.check("api", &packages),
        Err("it must be the name of a package in the workspace".to_owned())
    );
    assert_eq!(
        style.check("less", &packages),
        Err("less isn't one of css, none".to_owned())
    );
    assert_eq!(package.offered(&packages), Some(packages.to_vec()));
}

#[test]
fn refuses_a_generator_with_a_mistake() {
    let with = |definition: &str, extra: &[(&str, &str)]| {
        let mut files = vec![("generator.toml", definition)];
        files.extend_from_slice(extra);
        folder(&files)
    };
    let templates = [("files/x.txt", "")];
    assert!(mistake(with("[variables.1st]\n", &templates).path()).contains("a variable's name"));
    assert!(
        mistake(with("[variables.name]\npattern = \"(\"\n", &templates).path())
            .starts_with("variables.name.pattern isn't a valid pattern")
    );
    assert_eq!(
        mistake(with("[variables.name]\nchoices = \"files\"\n", &templates).path()),
        "variables.name.choices must be \"packages\" or a list of words"
    );
    assert!(mistake(with("folder = \"x\"\n", &templates).path()).contains("unknown field"));
    assert_eq!(
        mistake(with("", &[]).path()),
        "it needs a files folder of templates or a generator.ts next to it"
    );
    assert_eq!(
        mistake(with("", &[("files/x.txt", ""), ("generator.ts", "")]).path()),
        "it has more than one of files, generator.ts, generator.mjs, generator.js; keep one"
    );
}

#[test]
fn writes_templates_into_the_destination() {
    let dir = folder(&[
        (
            "generator.toml",
            "destination = \"packages/{{ package }}/src\"\n[variables.name]\n[variables.package]\n",
        ),
        (
            "files/{{ kebab(name) }}/index.ts.template",
            "export const {{ camel(name) }} = 1\n",
        ),
        ("files/{{ kebab(name) }}/.gitignore", "dist\n"),
    ]);
    let generator = Generator::read("component", dir.path()).expect("the generator");
    let given = values(&[("name", "DatePicker"), ("package", "web")]);
    assert_eq!(
        generator.files(&given, &[], &repository(), None),
        Ok(vec![
            (
                "packages/web/src/date-picker/.gitignore".to_owned(),
                Contents::Text("dist\n".to_owned())
            ),
            (
                "packages/web/src/date-picker/index.ts".to_owned(),
                Contents::Text("export const datePicker = 1\n".to_owned())
            ),
        ])
    );
    assert_eq!(
        generator
            .files(&given, &[], &repository(), Some("apps/admin"))
            .expect("the files")[0]
            .0,
        "apps/admin/date-picker/.gitignore"
    );
    assert_eq!(
        generator.files(
            &values(&[("name", "x"), ("package", "../..")]),
            &[],
            &repository(),
            None
        ),
        Err(Error::Outside {
            generator: "component".to_owned(),
            file: "packages/../../src/x/.gitignore".to_owned(),
        })
    );
}

#[test]
fn keeps_every_file_inside_the_repository() {
    assert_eq!(
        inside("packages/web", "src/index.ts"),
        Some("packages/web/src/index.ts".to_owned())
    );
    assert_eq!(inside("", "./a\\b.ts"), Some("a/b.ts".to_owned()));
    assert_eq!(inside("/", "a.ts"), Some("a.ts".to_owned()));
    for (destination, path) in [
        ("packages", "../a.ts"),
        ("C:", "a.ts"),
        ("", ".git/hooks/pre-commit"),
        ("packages/x/.GIT", "config"),
        ("packages", ""),
        ("packages", "./"),
    ] {
        assert_eq!(inside(destination, path), None, "{destination} {path}");
    }
}

#[test]
fn writes_what_a_script_returns_from_the_projects_and_the_package_manager() {
    let dir = folder(&[
        (
            "generator.toml",
            "destination = \"lists\"\n[variables.name]\n",
        ),
        (
            "generator.ts",
            "type Input = { variables: { name: string }; projects: { name: string; path: string }[]; packageManager: string; axleVersion: string }\nexport default async ({ variables, projects, packageManager, axleVersion }: Input): Promise<Record<string, string>> => {\n    console.log('printed on the way')\n    const listed = projects.map((project) => `${project.name} ${project.path}`)\n    return { [`${variables.name}.txt`]: [...listed, `${packageManager} ${axleVersion}`].join('\\n') }\n}\n",
        ),
    ]);
    let generator = Generator::read("lists", dir.path()).expect("the generator");
    let projects = [Project {
        name: "web".to_owned(),
        path: "packages/web".to_owned(),
        dependencies: Vec::new(),
        module_kind: "module".to_owned(),
    }];
    assert_eq!(
        generator.files(
            &values(&[("name", "projects")]),
            &projects,
            &repository(),
            None
        ),
        Ok(vec![(
            "lists/projects.txt".to_owned(),
            Contents::Text("web packages/web\npnpm 1.2.3".to_owned())
        )])
    );
}

#[test]
fn reports_a_script_that_fails_or_answers_wrongly() {
    let failed = |script: &str| {
        let dir = folder(&[("generator.toml", ""), ("generator.mjs", script)]);
        let generator = Generator::read("broken", dir.path()).expect("the generator");
        match generator.files(&BTreeMap::new(), &[], &repository(), None) {
            Err(Error::Failed { reason, output, .. }) => (reason, output),
            other => panic!("expected a failure, got {other:?}"),
        }
    };
    let (reason, output) = failed("throw new Error('no templates here')\n");
    assert_eq!(reason, "its script stopped with an error");
    assert!(output.contains("no templates here"), "{output}");
    let (reason, _) = failed("export default () => ['a.txt']\n");
    assert_eq!(
        reason,
        "its script must return an object with each file's path and contents"
    );
    let (reason, _) = failed("export default () => ({ 'a.txt': 1 })\n");
    assert_eq!(
        reason,
        "its script returned something other than text, { json: { ... } }, { missing: \"...\" } or { update: \"...\" }, for a.txt"
    );
    let (reason, _) = failed("export default () => ({ 'a.json': { json: 1 } })\n");
    assert_eq!(
        reason,
        "its script returned something other than text, { json: { ... } }, { missing: \"...\" } or { update: \"...\" }, for a.json"
    );
    let (reason, output) = failed("export const files = {}\n");
    assert_eq!(reason, "its script stopped with an error");
    assert!(
        output.contains("must export a function as its default export"),
        "{output}"
    );
}

#[test]
fn refuses_names_windows_reads_as_other_files() {
    for path in [
        ".git./hooks/post-commit",
        ".git /config",
        "packages/GIT~1/config",
        "NUL",
        "src/con.ts",
        "com1",
        "LPT\u{b9}",
        "conin$",
        "a?.ts",
        "a\u{7}.ts",
    ] {
        assert_eq!(inside("", path), None, "{path}");
    }
    assert_eq!(inside("", "a~b/v1.0.ts"), Some("a~b/v1.0.ts".to_owned()));
}

#[test]
fn finds_a_packages_folder() {
    let projects = [Project {
        name: "@acme/web".to_owned(),
        path: "apps/web".to_owned(),
        dependencies: Vec::new(),
        module_kind: "module".to_owned(),
    }];
    let given = values(&[("package", "@acme/web")]);
    assert_eq!(
        render("{{ folder(package) }}/src", &given, &projects),
        Ok("apps/web/src".to_owned())
    );
    assert_eq!(
        render(
            "{{ folder(package) }}",
            &values(&[("package", "shop")]),
            &projects
        ),
        Err("line 1: there's no package named shop for folder".to_owned())
    );
}

fn kinds() -> Generator {
    let dir = folder(&[
        (
            "generator.toml",
            r#"
description = "A page"

[variables.name]
help = "Shown under the field."
group = "Basics"

[variables.styling]
choices = ["css", "tailwind", "none"]
default = "css"

[variables.extras]
kind = "choices"
choices = ["loading", "error", "layout"]
default = ["loading", "error"]

[variables.publish]
kind = "yes-no"
default = false
advanced = true

[variables.format]
choices = ["esm", "both"]
when = { publish = true }

[variables.theme]
when = { styling = ["css", "tailwind"], extras = "layout" }
"#,
        ),
        ("files/a.txt", "a"),
    ]);
    Generator::read("page", dir.path()).expect("a generator")
}

#[test]
fn reads_each_kind_of_variable() {
    let generator = kinds();
    let kinds: Vec<(&str, &str)> = generator
        .variables
        .iter()
        .map(|variable| (variable.name.as_str(), variable.kind.name()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("name", "text"),
            ("styling", "choice"),
            ("extras", "choices"),
            ("publish", "yes-no"),
            ("format", "choice"),
            ("theme", "text"),
        ]
    );
    let name = &generator.variables[0];
    assert_eq!(name.help.as_deref(), Some("Shown under the field."));
    assert_eq!(name.group.as_deref(), Some("Basics"));
    assert_eq!(
        generator.variables[2].default.as_deref(),
        Some("loading,error")
    );
    assert_eq!(generator.variables[3].default.as_deref(), Some("false"));
    assert!(generator.variables[3].advanced);
}

#[test]
fn checks_values_by_kind() {
    let generator = kinds();
    let [_, styling, extras, publish, ..] = generator.variables.as_slice() else {
        panic!("six variables");
    };
    assert!(styling.check("tailwind", &[]).is_ok());
    assert!(styling.check("sass", &[]).is_err());
    assert!(extras.check("", &[]).is_ok());
    assert!(extras.check("layout, loading", &[]).is_ok());
    assert_eq!(
        extras.check("layout,sass", &[]),
        Err("sass isn't one of loading, error, layout".to_owned())
    );
    assert_eq!(
        extras.check("layout,layout", &[]),
        Err("layout is chosen twice".to_owned())
    );
    assert!(publish.check("true", &[]).is_ok());
    assert_eq!(
        publish.check("yes", &[]),
        Err("it must be true or false".to_owned())
    );
    assert_eq!(publish.unset(), "false");
}

#[test]
fn shows_a_variable_only_when_its_conditions_hold() {
    let generator = kinds();
    let format = &generator.variables[4];
    let theme = &generator.variables[5];
    assert!(!format.shown(&values(&[("publish", "false")])));
    assert!(format.shown(&values(&[("publish", "true")])));
    assert!(theme.shown(&values(&[("styling", "css"), ("extras", "error,layout")])));
    assert!(!theme.shown(&values(&[("styling", "none"), ("extras", "layout")])));
    assert!(!theme.shown(&values(&[("styling", "css"), ("extras", "error")])));
}

#[test]
fn refuses_variables_whose_kind_and_keys_disagree() {
    for (variable, expected) in [
        (
            "kind = \"choices\"",
            "variables.x has kind choices, so it needs choices",
        ),
        (
            "kind = \"yes-no\"\nchoices = [\"a\"]",
            "variables.x has kind yes-no, so it can't have choices; use kind choice",
        ),
        (
            "kind = \"yes-no\"\npattern = \"a\"",
            "variables.x has kind yes-no, so it can't have a pattern",
        ),
        (
            "kind = \"number\"",
            "variables.x.kind must be text, choice, choices or yes-no, not \"number\"",
        ),
        (
            "kind = \"yes-no\"\ndefault = \"yes\"",
            "variables.x.default must be true or false",
        ),
        (
            "when = { later = \"a\" }\n[variables.later]",
            "variables.x.when names later, which isn't a variable listed before it",
        ),
        (
            "choices = [\"next\"]\ntitles = { vite = \"Vite\" }",
            "variables.x.titles.vite isn't one of its choices, next",
        ),
        (
            "titles = { vite = \"Vite\" }",
            "variables.x.titles needs a list of choices to name",
        ),
    ] {
        let dir = folder(&[
            ("generator.toml", &format!("[variables.x]\n{variable}\n")),
            ("files/a.txt", "a"),
        ]);
        assert_eq!(mistake(dir.path()), expected, "{variable}");
    }
    let dir = folder(&[
        (
            "generator.toml",
            "[variables.style]\nchoices = [\"css\"]\n[variables.x]\nwhen = { style = \"sass\" }\n",
        ),
        ("files/a.txt", "a"),
    ]);
    assert_eq!(
        mistake(dir.path()),
        "variables.x.when.style can't be sass; it's one of css"
    );
}

#[test]
fn names_its_choices_and_returns_json_to_add() {
    let dir = folder(&[
        (
            "generator.toml",
            "creates = \"app\"\n[variables.name]\n[variables.framework]\nchoices = [\"vite\", \"next\"]\ntitles = { next = \"Next.js\" }\n",
        ),
        (
            "generator.mjs",
            "export default ({ variables }) => ({ 'package.json': { json: { name: variables.name } } })\n",
        ),
    ]);
    let generator = Generator::read("react:app", dir.path()).expect("the generator");
    assert_eq!(generator.creates, Some(Creates::App));
    let framework = &generator.variables[1];
    assert_eq!(framework.title("next"), "Next.js");
    assert_eq!(framework.title("vite"), "vite");
    assert_eq!(
        generator.files(
            &values(&[("name", "web"), ("framework", "next")]),
            &[],
            &repository(),
            Some("apps/web")
        ),
        Ok(vec![(
            "apps/web/package.json".to_owned(),
            Contents::Json(serde_json::json!({ "name": "web" }))
        )])
    );
}

#[test]
fn returns_new_contents_for_a_file_that_is_already_there() {
    let dir = folder(&[
        ("generator.toml", "[variables.name]\n"),
        (
            "generator.mjs",
            "export default () => ({ 'src/app.ts': { update: 'updated' } })\n",
        ),
    ]);
    let generator = Generator::read("nestjs:resource", dir.path()).expect("the generator");
    assert_eq!(
        generator.files(
            &values(&[("name", "users")]),
            &[],
            &repository(),
            Some("apps/api")
        ),
        Ok(vec![(
            "apps/api/src/app.ts".to_owned(),
            Contents::Update("updated".to_owned())
        )])
    );
}

#[test]
fn needs_a_name_to_create_a_project() {
    let dir = folder(&[
        ("generator.toml", "creates = \"app\"\n"),
        ("files/a.txt", "a"),
    ]);
    assert_eq!(
        mistake(dir.path()),
        "it creates a project, so it needs a text variable named name for it"
    );
    let dir = folder(&[
        (
            "generator.toml",
            "creates = \"library\"\n[variables.name]\n",
        ),
        ("files/a.txt", "a"),
    ]);
    assert_eq!(
        mistake(dir.path()),
        "unknown variant `library`, expected `app` or `package`"
    );
    let dir = folder(&[
        (
            "generator.toml",
            "creates = \"app\"\ndestination = \"apps\"\n[variables.name]\n",
        ),
        ("files/a.txt", "a"),
    ]);
    assert_eq!(
        mistake(dir.path()),
        "it creates a project, which goes in its own folder, so it can't have a destination"
    );
}
