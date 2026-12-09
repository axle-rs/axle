import fnmatch
import os
import re
import subprocess
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any

MANIFEST = "pyproject.toml"
LOCKFILES = {"uv": "uv.lock", "poetry": "poetry.lock"}
SKIPPED = frozenset({".git", ".venv", "__pycache__", "node_modules"})
REQUIREMENT = re.compile(r"\s*([A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?)")


@dataclass(frozen=True)
class Project:
    name: str
    folder: str
    requires: frozenset[str]
    workspace: str
    manager: str

    @property
    def lockfile(self) -> str:
        return join(self.workspace, LOCKFILES[self.manager])


def normalize(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def read(root: Path, path: str) -> dict[str, Any]:
    try:
        return tomllib.loads((root / path).read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError as error:
        raise ValueError(f"{path} has a mistake: {error}") from error


def join(folder: str, name: str) -> str:
    return str(PurePosixPath(folder, name)) if folder else name


def tracked(root: Path) -> list[str] | None:
    try:
        listed = subprocess.run(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
            cwd=root,
            capture_output=True,
            check=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    files = {name for name in listed.decode("utf-8", errors="surrogateescape").split("\0") if name}
    return sorted(
        folder_of(PurePosixPath(name).parent)
        for name in files
        if PurePosixPath(name).name == MANIFEST
        and not SKIPPED.intersection(PurePosixPath(name).parts)
        and (root / name).is_file()
    )


def manifests(root: Path) -> list[str]:
    listed = tracked(root)
    if listed is not None:
        return listed
    found = []
    for current, folders, files in os.walk(root):
        folders[:] = sorted(name for name in folders if name not in SKIPPED)
        if MANIFEST in files:
            found.append(folder_of(PurePosixPath(Path(current).relative_to(root).as_posix())))
    return found


def folder_of(path: PurePosixPath) -> str:
    return "" if str(path) == "." else str(path)


def poetry_requirements(poetry: dict[str, Any]) -> list[str]:
    tables = [
        poetry.get("dependencies", {}),
        poetry.get("dev-dependencies", {}),
        *(group.get("dependencies", {}) for group in poetry.get("group", {}).values()),
    ]
    return [name for table in tables for name in table if normalize(name) != "python"]


def requirements(data: dict[str, Any]) -> frozenset[str]:
    project = data.get("project", {})
    listed = [
        *project.get("dependencies", []),
        *(entry for group in project.get("optional-dependencies", {}).values() for entry in group),
        *(entry for group in data.get("dependency-groups", {}).values() for entry in group),
        *poetry_requirements(data.get("tool", {}).get("poetry", {})),
    ]
    return frozenset(
        normalize(match.group(1))
        for entry in listed
        if isinstance(entry, str) and (match := REQUIREMENT.match(entry))
    )


def name_of(data: dict[str, Any]) -> Any:
    return data.get("project", {}).get("name", data.get("tool", {}).get("poetry", {}).get("name"))


def manager_of(root: Path, folder: str, data: dict[str, Any], owned: bool) -> str:
    if owned:
        return "uv"
    backend = data.get("build-system", {}).get("build-backend", "")
    poetry = (
        "poetry" in data.get("tool", {})
        or str(backend).startswith("poetry")
        or (root / join(folder, LOCKFILES["poetry"])).is_file()
    )
    return "poetry" if poetry and not (root / join(folder, LOCKFILES["uv"])).is_file() else "uv"


def members(root: Path, folder: str, workspace: dict[str, Any], folders: set[str]) -> list[str]:
    base = root / folder
    excluded = workspace.get("exclude", [])
    found = [folder] if folder in folders else []
    for pattern in workspace.get("members", []):
        for path in sorted(base.glob(pattern)):
            inside = path.relative_to(base).as_posix()
            member = join(folder, inside)
            if member in folders and not any(fnmatch.fnmatch(inside, skip) for skip in excluded):
                found.append(member)
    return found


def projects(root: Path) -> list[Project]:
    data = {folder: read(root, join(folder, MANIFEST)) for folder in manifests(root)}
    owners: dict[str, str] = {}
    for folder, manifest in data.items():
        workspace = manifest.get("tool", {}).get("uv", {}).get("workspace")
        if workspace is not None:
            for member in members(root, folder, workspace, set(data)):
                owners.setdefault(member, folder)
    return [
        Project(
            name=name_of(manifest),
            folder=folder,
            requires=requirements(manifest),
            workspace=owners.get(folder, folder),
            manager=manager_of(root, folder, manifest, owners.get(folder, folder) != folder),
        )
        for folder, manifest in data.items()
        if isinstance(name_of(manifest), str)
    ]


def locked(root: Path, project: Project) -> list[dict[str, str]]:
    path = root / project.lockfile
    if not path.is_file():
        return []
    try:
        lock = tomllib.loads(path.read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError as error:
        raise ValueError(f"{project.lockfile} has a mistake: {error}") from error
    if project.manager == "poetry":
        return poetry_locked(lock)
    packages: dict[str, list[dict[str, Any]]] = {}
    for package in lock.get("package", []):
        packages.setdefault(normalize(package["name"]), []).append(package)
    members = {normalize(name) for name in lock.get("manifest", {}).get("members", [])}
    seen = {normalize(project.name)}
    waiting = [normalize(project.name)]
    used = set()
    while waiting:
        for package in packages.get(waiting.pop(), []):
            if normalize(package["name"]) not in members and "version" in package:
                used.add((package["name"], package["version"]))
            needed = [
                *package.get("dependencies", []),
                *(
                    entry
                    for group in package.get("optional-dependencies", {}).values()
                    for entry in group
                ),
                *(
                    entry
                    for group in package.get("dev-dependencies", {}).values()
                    for entry in group
                ),
            ]
            for entry in needed:
                name = normalize(entry["name"])
                if name not in seen:
                    seen.add(name)
                    waiting.append(name)
    return [{"name": name, "version": version} for name, version in sorted(used)]


def poetry_locked(lock: dict[str, Any]) -> list[dict[str, str]]:
    return [
        {"name": package["name"], "version": package["version"]}
        for package in sorted(
            lock.get("package", []), key=lambda found: (found["name"], found["version"])
        )
        if package.get("source", {}).get("type") not in {"directory", "file"}
        and "version" in package
    ]
