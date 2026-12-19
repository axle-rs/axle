import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, tsconfig, versions } from '../versions.ts'

const INDEX = `export function greet(name: string): string {
    return \`Hello, \${name}\`
}
`

const TEST = `import { expect, it } from 'vitest'

import { greet } from './index.ts'

it('greets by name', () => {
    expect(greet('Ada')).toBe('Hello, Ada')
})
`

type Bundler = 'tsdown' | 'tsc' | 'rollup' | 'esbuild' | 'vite'

const BUILDS: Record<Bundler, { tools: string[]; build: string; config: [string, string] | null }> =
    {
        tsdown: {
            tools: ['tsdown'],
            build: 'tsdown',
            config: [
                'tsdown.config.ts',
                "import { defineConfig } from 'tsdown'\n\nexport default defineConfig({\n    entry: ['src/index.ts'],\n    dts: true,\n    fixedExtension: false,\n})\n",
            ],
        },
        tsc: { tools: [], build: 'tsc -p tsconfig.build.json', config: null },
        rollup: {
            tools: ['rollup', 'rollup-plugin-esbuild', 'esbuild'],
            build: 'rollup -c && tsc -p tsconfig.build.json --emitDeclarationOnly',
            config: [
                'rollup.config.mjs',
                "import esbuild from 'rollup-plugin-esbuild'\n\nexport default {\n    input: 'src/index.ts',\n    output: { dir: 'dist', format: 'es' },\n    plugins: [esbuild()],\n}\n",
            ],
        },
        esbuild: {
            tools: ['esbuild'],
            build: 'esbuild src/index.ts --bundle --platform=neutral --format=esm --outdir=dist && tsc -p tsconfig.build.json --emitDeclarationOnly',
            config: null,
        },
        vite: {
            tools: ['vite'],
            build: 'vite build && tsc -p tsconfig.build.json --emitDeclarationOnly',
            config: [
                'vite.config.ts',
                "import { defineConfig } from 'vite'\n\nexport default defineConfig({\n    build: { lib: { entry: 'src/index.ts', formats: ['es'], fileName: 'index' } },\n})\n",
            ],
        },
    }

export default function generate({
    variables,
}: GeneratorInput<{ name: string; bundler: Bundler; test: 'true' | 'false' }>) {
    const chosen = BUILDS[variables.bundler]
    const test = variables.test === 'true'
    const files: GeneratedFiles = {
        'src/index.ts': INDEX,
        'tsconfig.json': tsconfig(['es2022'], true),
    }
    const tools = ['typescript', ...chosen.tools]
    const scripts: Record<string, string> = { build: chosen.build, typecheck: 'tsc --noEmit' }
    if (chosen.config) files[chosen.config[0]] = chosen.config[1]
    if (variables.bundler !== 'tsdown') {
        files['tsconfig.build.json'] = json({
            extends: './tsconfig.json',
            compilerOptions: { noEmit: false, rootDir: 'src', outDir: 'dist' },
            exclude: ['src/**/*.test.ts'],
        })
    }
    if (test) {
        files['src/index.test.ts'] = TEST
        tools.push('vitest')
        scripts['test'] = 'vitest run'
    }
    files['package.json'] = json({
        name: variables.name,
        version: '0.0.0',
        type: 'module',
        exports: {
            '.': {
                types: './src/index.ts',
                development: './src/index.ts',
                default: './dist/index.js',
            },
        },
        files: ['dist'],
        scripts,
        devDependencies: versions([...new Set(tools)]),
    })
    files['.gitignore'] = 'node_modules/\ndist/\n'
    return files
}
