# axle-plugin-python

Python support for [Axle](https://axlers.dev), written in Python and run with [uv](https://docs.astral.sh/uv/). It finds the projects of uv workspaces, standalone `pyproject.toml` projects and Poetry projects, the dependencies between them, and the versions each uses from `uv.lock` or `poetry.lock`, and gives each a `build` task, `uv build --out-dir dist` or `poetry build --output dist`, and `test`, `lint` and `format` tasks when it uses pytest or Ruff, or the tasks its settings list. It ships the `python:app` and `python:library` generators, in [generators](generators). The [Python page](https://axlers.dev/docs/official-plugins/python/) explains how to use it.

It needs nothing beyond Python 3.12's standard library. Its tests use pytest and ruff:

```sh
uv run pytest
uv run ruff check
uv run ruff format --check
```

`pnpm test` and `pnpm lint` at the repository's root run them too, and `cargo test -p axle-cli --test plugins` builds a repository of JavaScript and Python projects with it.

Licensed under MIT or Apache-2.0, at your option.
