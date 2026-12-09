import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

const BUTTON = `<script setup lang="ts">
withDefaults(defineProps<{ type?: 'button' | 'submit' | 'reset' }>(), { type: 'button' })
</script>

<template>
    <button :type="type"><slot /></button>
</template>
`

const TEST = `import { render, screen } from '@testing-library/vue'
import { expect, it } from 'vitest'

import AppButton from './AppButton.vue'

it('shows its label', () => {
    render(AppButton, { slots: { default: 'Save' } })
    expect(screen.getByRole('button', { name: 'Save' })).toBeDefined()
})
`

const VITEST = `import vue from '@vitejs/plugin-vue'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [vue()],
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

const VITE = `import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [vue()],
    build: {
        lib: { entry: 'src/index.ts', formats: ['es'], fileName: 'index' },
        rolldownOptions: { external: ['vue'] },
    },
})
`

const TSDOWN = `import { defineConfig } from 'tsdown'
import vue from 'unplugin-vue/rolldown'

export default defineConfig({
    entry: ['src/index.ts'],
    platform: 'neutral',
    plugins: [vue({ isProduction: true })],
    dts: { vue: true },
})
`

export default function generate({
    variables,
}: GeneratorInput<{ name: string; bundler: 'vite' | 'tsdown'; test: 'true' | 'false' }>) {
    const vite = variables.bundler === 'vite'
    const test = variables.test === 'true'
    const files: GeneratedFiles = {
        'src/index.ts': "export { default as AppButton } from './AppButton.vue'\n",
        'src/AppButton.vue': BUTTON,
        'src/env.d.ts':
            "declare module '*.vue' {\n    import type { DefineComponent } from 'vue'\n\n    const component: DefineComponent\n    export default component\n}\n",
    }
    const tools = ['typescript', 'vue', 'vue-tsc']
    const scripts: Record<string, string> = {}
    if (vite) {
        files['vite.config.ts'] = VITE
        files['tsconfig.build.json'] = json({
            extends: './tsconfig.json',
            compilerOptions: {
                noEmit: false,
                declaration: true,
                emitDeclarationOnly: true,
                rootDir: 'src',
                outDir: 'dist',
            },
            exclude: ['src/**/*.test.ts'],
        })
        tools.push('vite', '@vitejs/plugin-vue')
        scripts['build'] = 'vite build && vue-tsc -p tsconfig.build.json'
    } else {
        files['tsdown.config.ts'] = TSDOWN
        tools.push('tsdown', 'unplugin-vue', '@vue/language-core')
        scripts['build'] = 'tsdown'
    }
    scripts['typecheck'] = 'vue-tsc --noEmit'
    if (test) {
        files['src/AppButton.test.ts'] = TEST
        files['vitest.config.ts'] = VITEST
        tools.push(
            'vitest',
            'vite',
            '@vitejs/plugin-vue',
            '@testing-library/vue',
            '@testing-library/dom',
            'jsdom',
        )
        scripts['test'] = 'vitest run'
    }
    files['tsconfig.json'] = json({
        compilerOptions: {
            target: 'es2022',
            lib: ['es2022', 'dom'],
            module: 'esnext',
            moduleResolution: 'bundler',
            jsx: 'preserve',
            strict: true,
            noEmit: true,
            skipLibCheck: true,
        },
        include: ['src/**/*.ts', 'src/**/*.vue'],
    })
    files['package.json'] = json({
        name: variables.name,
        version: '0.0.0',
        type: 'module',
        exports: {
            '.': {
                types: './dist/index.d.ts',
                development: './src/index.ts',
                default: './dist/index.js',
            },
        },
        files: ['dist'],
        scripts,
        peerDependencies: { vue: versions(['vue'])['vue'] },
        devDependencies: versions([...new Set(tools)]),
    })
    files['.gitignore'] = 'node_modules/\ndist/\n'
    return files
}
