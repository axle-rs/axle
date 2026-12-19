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
}: GeneratorInput<{ package: string }>) {
    const folder = projects.find((project) => project.name === variables.package)?.path ?? '.'
    const lint = lintScript(root, folder)
    const script = lint === undefined || lint.startsWith('oxlint') ? 'lint' : 'lint:oxlint'
    return {
        '.oxlintrc.json': {
            json: {
                $schema: './node_modules/oxlint/configuration_schema.json',
                plugins: ['typescript', 'unicorn', 'oxc'],
                categories: { correctness: 'error', suspicious: 'warn' },
                ignorePatterns: ['dist'],
            },
        },
        'package.json': {
            json: { scripts: { [script]: 'oxlint' }, devDependencies: { oxlint: '^1.97.0' } },
        },
    }
}
