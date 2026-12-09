export const module = (name: string) => name.replaceAll('-', '_')

export const pyproject = (name: string, description: string, scripts: string) => `[project]
name = "${name}"
version = "0.1.0"
description = "${description}"
readme = "README.md"
requires-python = ">=3.14"
dependencies = []
${scripts}
[dependency-groups]
dev = ["pytest>=9.2.0", "ruff>=0.17.6"]

[build-system]
requires = ["uv_build>=0.13.13,<0.14"]
build-backend = "uv_build"
`
