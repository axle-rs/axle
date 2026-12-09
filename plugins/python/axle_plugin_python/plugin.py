from pathlib import Path
from typing import Any

from axle_plugin_python import rpc
from axle_plugin_python.workspace import Project, locked, normalize, projects

PROTOCOL = 1
WATCH = ["**/pyproject.toml", "**/uv.lock", "**/poetry.lock", "**/.gitignore"]
BUILDS = {"uv": "uv build --out-dir dist", "poetry": "poetry build --output dist"}
RUNS = {"uv": "uv run", "poetry": "poetry run"}
TOOLS = {
    "test": ("pytest", "pytest"),
    "lint": ("ruff", "ruff check"),
    "format": ("ruff", "ruff format"),
}
DEFAULTS: dict[str, Any] = {
    "build": {"command": BUILDS["uv"], "outputs": ["dist/**"]},
    "test": {"command": "uv run pytest", "outputs": []},
    "lint": {"command": "uv run ruff check", "outputs": []},
    "format": {"command": "uv run ruff format", "outputs": [], "cache": False},
}


def tasks_from(settings: dict[str, Any]) -> dict[str, dict[str, Any]]:
    given = settings.get("tasks", {})
    if not isinstance(given, dict):
        raise ValueError("tasks in its settings has to be a table of task names")
    chosen: dict[str, dict[str, Any]] = {}
    for name, given_task in {**DEFAULTS, **given}.items():
        if given_task is False:
            continue
        task = {"command": given_task} if isinstance(given_task, str) else given_task
        if not isinstance(task, dict) or not isinstance(task.get("command"), str):
            raise ValueError(
                f"the task {name} in its settings has to be a command, "
                "a table with a command, or false"
            )
        chosen[name] = task
    return chosen


class Plugin:
    def __init__(self) -> None:
        self.root = Path()
        self.settings: dict[str, Any] = {}
        self.discovered: dict[str, Project] = {}

    def initialize(self, params: dict[str, Any]) -> dict[str, Any]:
        self.root = Path(params["root"])
        self.settings = params.get("settings") or {}
        tasks_from(self.settings)
        return {"protocol": PROTOCOL, "capabilities": ["discover", "tasks"], "watch": WATCH}

    def found(self, known: list[dict[str, str]]) -> list[Project]:
        taken = {project["folder"] for project in known} | {"", "."}
        return [project for project in projects(self.root) if project.folder not in taken]

    def discover(self, params: dict[str, Any]) -> dict[str, Any]:
        found = self.found(params["projects"])
        self.discovered = {project.folder: project for project in found}
        names = {normalize(project.name): project.name for project in found}
        return {
            "projects": [
                {
                    "name": project.name,
                    "folder": project.folder,
                    "dependencies": sorted(
                        names[required]
                        for required in project.requires
                        if required in names and names[required] != project.name
                    ),
                    "lockfile": locked(self.root, project),
                }
                for project in found
            ],
            "lockfiles": sorted(
                {project.lockfile for project in found if (self.root / project.lockfile).is_file()}
            ),
        }

    def tasks(self, params: dict[str, Any]) -> dict[str, Any]:
        chosen = tasks_from(self.settings)
        return {
            "tasks": [
                {
                    "project": project["name"],
                    "name": name,
                    "command": self.command(name, project["folder"], task),
                    "settings": {key: value for key, value in task.items() if key != "command"},
                }
                for project in params["projects"]
                if project["folder"] in self.discovered
                for name, task in chosen.items()
                if self.used(name, project["folder"])
            ]
        }

    def given(self, name: str) -> bool:
        return name in self.settings.get("tasks", {})

    def used(self, name: str, folder: str) -> bool:
        if name not in TOOLS or self.given(name):
            return True
        return TOOLS[name][0] in self.discovered[folder].requires

    def command(self, name: str, folder: str, task: dict[str, Any]) -> str:
        if name not in DEFAULTS or self.given(name):
            return task["command"]
        manager = self.discovered[folder].manager
        if name in TOOLS:
            return f"{RUNS[manager]} {TOOLS[name][1]}"
        return BUILDS[manager]


def main() -> None:
    plugin = Plugin()
    rpc.run(
        {
            "initialize": plugin.initialize,
            "discover": plugin.discover,
            "tasks": plugin.tasks,
            "shutdown": lambda _: None,
        }
    )
