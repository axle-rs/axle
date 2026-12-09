import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { module, pyproject } from '../shared.ts'

export default function generate({ variables }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    const code = module(name)
    return {
        'pyproject.toml': pyproject(
            name,
            `The ${name} app`,
            `\n[project.scripts]\n${name} = "${code}:main"\n`,
        ),
        'README.md': `# ${name}\n\nRun it with \`uv run ${name}\`, and test it with \`uv run pytest\`.\n`,
        [`src/${code}/__init__.py`]: `def greeting(name: str) -> str:
    return f"Hello from {name}"


def main() -> None:
    print(greeting("${name}"))
`,
        'tests/test_greeting.py': `from ${code} import greeting


def test_says_hello() -> None:
    assert greeting("Ada") == "Hello from Ada"
`,
        '.gitignore': '.venv/\n__pycache__/\ndist/\n',
    }
}
