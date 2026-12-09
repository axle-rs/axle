import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ package: string; environment: 'node' | 'browser' }>) {
    const node = variables.environment === 'node'
    const project = projects.find((found) => found.name === variables.package)
    const javascript = project !== undefined && !project.dependencies.includes('typescript')
    return {
        'tsconfig.json': json({
            compilerOptions: {
                target: 'es2022',
                lib: node ? ['es2024'] : ['es2022', 'dom', 'dom.iterable'],
                module: node ? 'nodenext' : 'esnext',
                ...(node ? {} : { moduleResolution: 'bundler' }),
                ...(javascript ? { allowJs: true, checkJs: true } : { strict: true }),
                noEmit: true,
                skipLibCheck: true,
                ...(javascript ? {} : { verbatimModuleSyntax: true }),
            },
            include: javascript ? ['**/*.js', '**/*.cjs', '**/*.mjs', '**/*.ts'] : ['src'],
            ...(javascript ? { exclude: ['node_modules', 'dist'] } : {}),
        }),
        'package.json': {
            json: {
                scripts: { typecheck: 'tsc --noEmit' },
                devDependencies: versions(node ? ['@types/node', 'typescript'] : ['typescript']),
            },
        },
    }
}
