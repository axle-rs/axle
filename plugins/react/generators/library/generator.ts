import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

const BUTTON = `import type { ButtonHTMLAttributes, ReactElement } from 'react'

export type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement>

export function Button({ type = 'button', ...props }: ButtonProps): ReactElement {
    return <button type={type} {...props} />
}
`

const TEST = `import { render, screen } from '@testing-library/react'
import { expect, it } from 'vitest'

import { Button } from './Button'

it('shows its label', () => {
    render(<Button>Save</Button>)
    expect(screen.getByRole('button', { name: 'Save' })).toBeDefined()
})
`

const VITEST = `import react from '@vitejs/plugin-react'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [react()],
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

const TSDOWN = `import { defineConfig } from 'tsdown'

export default defineConfig({
    entry: ['src/index.ts'],
    platform: 'neutral',
    dts: true,
})
`

const VITE = `import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [react()],
    build: {
        lib: { entry: 'src/index.ts', formats: ['es'], fileName: 'index' },
        rolldownOptions: { external: [/^react(\\/|$)/, /^react-dom(\\/|$)/] },
    },
})
`

const ROLLUP = `import esbuild from 'rollup-plugin-esbuild'

export default {
    input: 'src/index.ts',
    output: { dir: 'dist', format: 'es' },
    external: [/^react(\\/|$)/, /^react-dom(\\/|$)/],
    plugins: [esbuild({ jsx: 'automatic' })],
}
`

export default function generate({
    variables,
}: GeneratorInput<{
    name: string
    bundler: 'tsdown' | 'vite' | 'rollup'
    test: 'true' | 'false'
}>) {
    const { bundler } = variables
    const test = variables.test === 'true'
    const files: GeneratedFiles = {
        'src/index.ts': "export { Button, type ButtonProps } from './components/Button'\n",
        'src/components/Button.tsx': BUTTON,
    }
    const tools = ['@types/react', 'react', 'typescript']
    const scripts: Record<string, string> = {}
    if (bundler === 'tsdown') {
        files['tsdown.config.ts'] = TSDOWN
        tools.push('tsdown')
        scripts['build'] = 'tsdown'
    }
    if (bundler === 'vite') {
        files['vite.config.ts'] = VITE
        tools.push('vite', '@vitejs/plugin-react')
        scripts['build'] = 'vite build && tsc -p tsconfig.build.json'
    }
    if (bundler === 'rollup') {
        files['rollup.config.mjs'] = ROLLUP
        tools.push('rollup', 'rollup-plugin-esbuild', 'esbuild')
        scripts['build'] = 'rollup -c && tsc -p tsconfig.build.json'
    }
    if (bundler !== 'tsdown') {
        files['tsconfig.build.json'] = json({
            extends: './tsconfig.json',
            compilerOptions: {
                noEmit: false,
                declaration: true,
                emitDeclarationOnly: true,
                rootDir: 'src',
                outDir: 'dist',
            },
            exclude: ['src/**/*.test.tsx'],
        })
    }
    scripts['typecheck'] = 'tsc --noEmit'
    if (test) {
        files['src/components/Button.test.tsx'] = TEST
        files['vitest.config.ts'] = VITEST
        tools.push(
            'vitest',
            'vite',
            '@vitejs/plugin-react',
            '@testing-library/react',
            '@testing-library/dom',
            'jsdom',
            'react-dom',
        )
        scripts['test'] = 'vitest run'
    }
    files['tsconfig.json'] = json({
        compilerOptions: {
            target: 'es2022',
            lib: ['es2022', 'dom'],
            module: 'esnext',
            moduleResolution: 'bundler',
            jsx: 'react-jsx',
            strict: true,
            noEmit: true,
            skipLibCheck: true,
            isolatedDeclarations: true,
            declaration: true,
        },
        include: ['src'],
    })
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
        peerDependencies: { react: versions(['react'])['react'] },
        devDependencies: versions([...new Set(tools)]),
    })
    files['.gitignore'] = 'node_modules/\ndist/\n'
    return files
}
