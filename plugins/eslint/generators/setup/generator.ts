import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import type { GeneratorInput } from '@axle-rs/plugin/generators'

const lintScript = (root: string, folder: string) => {
    try {
        const manifest: unknown = JSON.parse(
            readFileSync(join(root, folder, 'package.json'), 'utf8'),
        )
        return (manifest as { scripts?: Record<string, string> }).scripts?.['lint']
    } catch {
        return undefined
    }
}

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ package: string; react: 'true' | 'false' }>) {
    const react = variables.react === 'true'
    const project = projects.find((found) => found.name === variables.package)
    const typescript = project?.dependencies.includes('typescript') ?? true
    const commonjs = project?.type === 'commonjs' && !typescript
    const imports = [
        "import js from '@eslint/js'",
        "import { defineConfig, globalIgnores } from 'eslint/config'",
        ...(react ? ["import hooks from 'eslint-plugin-react-hooks'"] : []),
        ...(typescript ? [] : ["import globals from 'globals'"]),
        ...(typescript ? ["import tseslint from 'typescript-eslint'"] : []),
    ]
    const rules = [
        "globalIgnores(['dist'])",
        'js.configs.recommended',
        ...(typescript ? ['tseslint.configs.recommended'] : []),
        ...(typescript
            ? []
            : [
                  `{ languageOptions: { ${commonjs ? "sourceType: 'commonjs', " : ''}globals: globals.node } }`,
                  "{ rules: { 'no-unused-vars': ['error', { argsIgnorePattern: '^_' }] } }",
              ]),
        ...(react ? ['hooks.configs.flat.recommended'] : []),
    ]
    const config = `${imports.join('\n')}

export default defineConfig([
${rules.map((rule) => `    ${rule},`).join('\n')}
])
`
    const tools: Record<string, string> = { '@eslint/js': '^10.0.1', eslint: '^10.16.0' }
    if (typescript) {
        tools['typescript'] = '~6.0.3'
        tools['typescript-eslint'] = '^8.75.0'
    } else {
        tools['globals'] = '^17.15.0'
    }
    if (react) tools['eslint-plugin-react-hooks'] = '^7.1.1'
    const lint = lintScript(root, project?.path ?? '.')
    const script = lint === undefined || lint.startsWith('eslint') ? 'lint' : 'lint:eslint'
    return {
        'eslint.config.mjs': config,
        'package.json': { json: { scripts: { [script]: 'eslint .' }, devDependencies: tools } },
    }
}
