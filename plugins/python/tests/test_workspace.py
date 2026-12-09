import subprocess
from pathlib import Path

import pytest

from axle_plugin_python.workspace import Project, locked, normalize, projects
from tests.samples import LOCK, POETRY, POETRY_LOCK, WORKSPACE, Repository, manifest


def test_names_compare_the_way_python_packages_do() -> None:
    assert normalize("Typing_Extensions") == normalize("typing.extensions") == "typing-extensions"


def test_finds_workspace_members_and_standalone_projects(repository: Repository) -> None:
    root = repository(
        {
            "python/pyproject.toml": WORKSPACE,
            "python/packages/api/pyproject.toml": manifest("api", "core>=0.1", "FastAPI[all]"),
            "python/packages/core/pyproject.toml": manifest("Core"),
            "python/packages/draft/pyproject.toml": manifest("draft"),
            "tools/lint/pyproject.toml": manifest("lint")
            + '\n[dependency-groups]\ndev = ["pytest", { include-group = "x" }]\n',
            "tools/lint/.venv/lib/pyproject.toml": manifest("hidden"),
            "web/node_modules/thing/pyproject.toml": manifest("hidden"),
        }
    )
    assert sorted(projects(root), key=lambda project: project.folder) == [
        Project("api", "python/packages/api", frozenset({"core", "fastapi"}), "python", "uv"),
        Project("Core", "python/packages/core", frozenset(), "python", "uv"),
        Project("draft", "python/packages/draft", frozenset(), "python/packages/draft", "uv"),
        Project("lint", "tools/lint", frozenset({"pytest"}), "tools/lint", "uv"),
    ]


def test_reads_every_version_a_project_uses_from_uv_lock(repository: Repository) -> None:
    root = repository({"python/uv.lock": LOCK})
    api = Project("api", "python/packages/api", frozenset(), "python", "uv")
    assert locked(root, api) == [
        {"name": "fastapi", "version": "0.135.1"},
        {"name": "pydantic", "version": "2.13.0"},
        {"name": "pytest", "version": "9.1.0"},
    ]
    core = Project("core", "python/packages/core", frozenset(), "python", "uv")
    assert locked(root, core) == [{"name": "pydantic", "version": "2.13.0"}]


def test_a_project_without_a_lockfile_has_no_versions(tmp_path: Path) -> None:
    assert locked(tmp_path, Project("lint", "tools/lint", frozenset(), "tools/lint", "uv")) == []


def test_names_the_file_with_a_mistake(repository: Repository) -> None:
    root = repository({"python/pyproject.toml": "[project\n"})
    with pytest.raises(ValueError, match=r"python/pyproject.toml has a mistake"):
        projects(root)


def test_leaves_out_what_git_ignores(repository: Repository) -> None:
    root = repository(
        {
            ".gitignore": "venv/\nbuild/\n",
            "api/pyproject.toml": manifest("api"),
            "venv/lib/thing/pyproject.toml": manifest("thing"),
            "build/sdist/pyproject.toml": manifest("api"),
        }
    )
    subprocess.run(["git", "init", "--quiet"], cwd=root, check=True)
    assert [project.folder for project in projects(root)] == ["api"]


def test_keeps_the_dot_of_a_folder_that_starts_with_one(repository: Repository) -> None:
    root = repository({".tools/pyproject.toml": manifest("tools")})
    subprocess.run(["git", "init", "--quiet"], cwd=root, check=True)
    assert [project.folder for project in projects(root)] == [".tools"]


def test_reads_poetry_projects_and_their_lockfile(repository: Repository) -> None:
    root = repository(
        {
            "services/billing/pyproject.toml": POETRY,
            "services/billing/poetry.lock": POETRY_LOCK,
            "services/shared/pyproject.toml": manifest("shared"),
        }
    )
    billing = next(project for project in projects(root) if project.name == "billing")
    assert billing == Project(
        "billing",
        "services/billing",
        frozenset({"shared", "requests", "pytest"}),
        "services/billing",
        "poetry",
    )
    assert billing.lockfile == "services/billing/poetry.lock"
    assert locked(root, billing) == [
        {"name": "pytest", "version": "9.0.1"},
        {"name": "requests", "version": "2.32.5"},
    ]
