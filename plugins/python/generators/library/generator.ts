import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { module, pyproject } from '../shared.ts'

export default function generate({ variables }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    const code = module(name)
    return {
        'pyproject.toml': pyproject(name, `The ${name} library`, ''),
        'README.md': `# ${name}\n\nTest it with \`uv run pytest\`.\n`,
        [`src/${code}/__init__.py`]: `def greet(name: str) -> str:
    return f"Hello, {name}"
`,
        [`src/${code}/py.typed`]: '',
        'tests/test_greet.py': `from ${code} import greet


def test_greets_by_name() -> None:
    assert greet("Ada") == "Hello, Ada"
`,
        '.gitignore': '.venv/\n__pycache__/\ndist/\n',
    }
}
