from collections.abc import Callable
from pathlib import Path

type Repository = Callable[[dict[str, str]], Path]

WORKSPACE = """
[tool.uv.workspace]
members = ["packages/*"]
exclude = ["packages/draft"]
"""

LOCK = """
version = 1
requires-python = ">=3.12"

[manifest]
members = ["api", "core"]

[[package]]
name = "api"
version = "0.1.0"
source = { virtual = "packages/api" }
dependencies = [{ name = "core" }, { name = "FastAPI" }]

[package.dev-dependencies]
dev = [{ name = "pytest" }]

[[package]]
name = "core"
version = "0.1.0"
source = { editable = "packages/core" }
dependencies = [{ name = "pydantic" }]

[[package]]
name = "fastapi"
version = "0.135.1"
source = { registry = "https://pypi.org/simple" }
dependencies = [{ name = "pydantic" }]

[[package]]
name = "pydantic"
version = "2.13.0"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "pytest"
version = "9.1.0"
source = { registry = "https://pypi.org/simple" }

[[package]]
name = "requests"
version = "2.33.0"
source = { registry = "https://pypi.org/simple" }
"""


def manifest(name: str, *dependencies: str) -> str:
    listed = ", ".join(f'"{dependency}"' for dependency in dependencies)
    return f'[project]\nname = "{name}"\nversion = "0.1.0"\ndependencies = [{listed}]\n'


POETRY = """
[tool.poetry]
name = "billing"
version = "0.1.0"

[tool.poetry.dependencies]
python = "^3.12"
shared = { path = "../shared", develop = true }
requests = "^2.32"

[tool.poetry.group.dev.dependencies]
pytest = "^9.0"

[build-system]
requires = ["poetry-core"]
build-backend = "poetry.core.masonry.api"
"""

POETRY_LOCK = """
[[package]]
name = "requests"
version = "2.32.5"

[[package]]
name = "shared"
version = "0.1.0"

[package.source]
type = "directory"
url = "../shared"

[[package]]
name = "pytest"
version = "9.0.1"
"""
