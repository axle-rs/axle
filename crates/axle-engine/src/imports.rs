use axle_boundaries::Import;
use axle_repository::Workspace;

pub(crate) fn resolved(file: &str, specifier: &str) -> Option<String> {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in specifier.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

pub(crate) fn scanned(workspace: &Workspace, ignored: &[String]) -> Vec<(String, String)> {
    let imports = axle_imports::imports(&workspace.root);
    let folders = workspace.folders();
    let positions = workspace.positions();
    let mut edges = Vec::new();
    for (file, specifiers) in &imports {
        let Some(owner) = folders.owner(file) else {
            continue;
        };
        for specifier in specifiers
            .iter()
            .filter(|specifier| !axle_boundaries::ignored(ignored, specifier))
        {
            let target = match axle_boundaries::import(specifier) {
                Import::Relative(relative) => {
                    resolved(file, relative).and_then(|path| folders.owner(&format!("{path}/")))
                }
                Import::Package(name) => positions.get(name).copied(),
                Import::Other => None,
            };
            if let Some(target) = target
                && target != owner
            {
                edges.push((
                    workspace.packages[owner].name.clone(),
                    workspace.packages[target].name.clone(),
                ));
            }
        }
    }
    edges
}
