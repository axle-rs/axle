import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from axle_plugin_python.plugin import Plugin
from tests.samples import LOCK, POETRY, POETRY_LOCK, WORKSPACE, Repository, manifest

PLUGIN = Path(__file__).parent.parent


def started(root: Path, settings: dict[str, object] | None = None) -> Plugin:
    plugin = Plugin()
    plugin.initialize(
        {"protocol": 1, "axle": "0.0.0", "root": str(root), "settings": settings or {}}
    )
    return plugin


@pytest.fixture
def root(repository: Repository) -> Path:
    return repository(
        {
            "python/pyproject.toml": WORKSPACE,
            "python/uv.lock": LOCK,
            "python/packages/api/pyproject.toml": manifest("api", "core", "web"),
            "python/packages/core/pyproject.toml": manifest("core"),
            "packages/web/pyproject.toml": manifest("web"),
        }
    )


def test_finds_projects_with_their_dependencies_and_versions(root: Path) -> None:
    plugin = started(root)
    answer = plugin.discover({"projects": [{"name": "web", "folder": "packages/web"}]})
    assert answer["lockfiles"] == ["python/uv.lock"]
    found = answer["projects"]
    assert [project["name"] for project in found] == ["api", "core"]
    assert found[0]["dependencies"] == ["core"]
    assert found[0]["lockfile"][0] == {"name": "fastapi", "version": "0.135.1"}


def test_adds_a_build_task_to_each_project_it_found(root: Path) -> None:
    plugin = started(root)
    known = [{"name": "web", "folder": "packages/web"}]
    found = plugin.discover({"projects": known})["projects"]
    everything = known + [{"name": p["name"], "folder": p["folder"]} for p in found]
    tasks = plugin.tasks({"projects": everything})["tasks"]
    assert tasks == [
        {
            "project": name,
            "name": "build",
            "command": "uv build --out-dir dist",
            "settings": {"outputs": ["dist/**"]},
        }
        for name in ["api", "core"]
    ]


def test_adds_test_lint_and_format_to_projects_with_pytest_and_ruff(
    repository: Repository,
) -> None:
    root = repository(
        {
            "app/pyproject.toml": '[project]\nname = "app"\nversion = "0.1.0"\n\n'
            '[dependency-groups]\ndev = ["pytest>=9.2.0", "ruff>=0.17.6"]\n',
        }
    )
    plugin = started(root)
    plugin.discover({"projects": []})
    tasks = plugin.tasks({"projects": [{"name": "app", "folder": "app"}]})["tasks"]
    assert [(task["name"], task["command"], task["settings"]) for task in tasks] == [
        ("build", "uv build --out-dir dist", {"outputs": ["dist/**"]}),
        ("test", "uv run pytest", {"outputs": []}),
        ("lint", "uv run ruff check", {"outputs": []}),
        ("format", "uv run ruff format", {"outputs": [], "cache": False}),
    ]


def test_takes_its_tasks_from_its_settings(root: Path) -> None:
    plugin = started(
        root,
        {
            "tasks": {
                "build": False,
                "test": "uv run pytest",
                "lint": {"command": "uv run ruff check", "cache": False},
            }
        },
    )
    plugin.discover({"projects": []})
    tasks = plugin.tasks({"projects": [{"name": "core", "folder": "python/packages/core"}]})[
        "tasks"
    ]
    assert [(task["name"], task["command"], task["settings"]) for task in tasks] == [
        ("test", "uv run pytest", {}),
        ("lint", "uv run ruff check", {"cache": False}),
    ]


def test_refuses_settings_it_cannot_use(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="the task test in its settings has to be a command"):
        started(tmp_path, {"tasks": {"test": 3}})


def test_speaks_the_protocol_on_standard_input_and_output(root: Path) -> None:
    messages = [
        {
            "id": 1,
            "method": "initialize",
            "params": {"protocol": 1, "axle": "0", "root": str(root), "settings": {}},
        },
        {"id": 2, "method": "discover", "params": {"projects": []}},
        {"id": 3, "method": "dependencies", "params": {"projects": []}},
        {"id": 4, "method": "shutdown", "params": None},
        [1, 2],
        {"id": 5, "method": ["discover"]},
        {"method": "exit"},
    ]
    done = subprocess.run(
        [sys.executable, "-B", "main.py"],
        cwd=PLUGIN,
        input="".join(
            json.dumps(message if isinstance(message, list) else {"jsonrpc": "2.0", **message})
            + "\n"
            for message in messages
        ),
        capture_output=True,
        text=True,
        check=True,
        timeout=30,
    )
    answers = [json.loads(line) for line in done.stdout.splitlines()]
    assert answers[0]["result"]["capabilities"] == ["discover", "tasks"]
    assert answers[0]["result"]["watch"] == [
        "**/pyproject.toml",
        "**/uv.lock",
        "**/poetry.lock",
        "**/.gitignore",
    ]
    assert len(answers[1]["result"]["projects"]) == 3
    assert answers[2]["error"]["message"] == "the plugin can't answer dependencies"
    assert answers[3] == {"jsonrpc": "2.0", "id": 4, "result": None}
    assert answers[4]["error"]["code"] == -32_600
    assert answers[5]["error"]["code"] == -32_601
    assert answers[5]["error"]["message"] == "the plugin can't answer that"


def test_reads_utf8_whatever_encoding_the_system_uses(repository: Repository) -> None:
    root = repository({"café/api/pyproject.toml": manifest("api")}) / "café"
    messages = [
        {
            "id": 1,
            "method": "initialize",
            "params": {"protocol": 1, "axle": "0", "root": str(root), "settings": {}},
        },
        {"id": 2, "method": "discover", "params": {"projects": []}},
        {"method": "exit"},
    ]
    done = subprocess.run(
        [sys.executable, "-B", "main.py"],
        cwd=PLUGIN,
        input="".join(
            json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False) + "\n"
            for message in messages
        ).encode("utf-8"),
        capture_output=True,
        check=True,
        timeout=30,
        env={**os.environ, "PYTHONIOENCODING": "latin-1", "PYTHONUTF8": "0"},
    )
    assert b"\r" not in done.stdout
    answers = [json.loads(line) for line in done.stdout.decode("utf-8").splitlines()]
    assert [project["folder"] for project in answers[1]["result"]["projects"]] == ["api"]


def test_builds_poetry_projects_with_poetry(repository: Repository) -> None:
    root = repository({"billing/pyproject.toml": POETRY, "billing/poetry.lock": POETRY_LOCK})
    plugin = started(root)
    answer = plugin.discover({"projects": []})
    assert answer["lockfiles"] == ["billing/poetry.lock"]
    tasks = plugin.tasks({"projects": [{"name": "billing", "folder": "billing"}]})["tasks"]
    assert [task["command"] for task in tasks] == [
        "poetry build --output dist",
        "poetry run pytest",
    ]
