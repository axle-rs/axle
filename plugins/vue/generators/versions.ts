const VERSIONS = {
    '@rsbuild/core': '2.3.10',
    '@rsbuild/plugin-vue': '2.0.1',
    '@tailwindcss/postcss': '4.3.5',
    '@tailwindcss/vite': '4.3.5',
    '@testing-library/dom': '10.4.2',
    '@testing-library/vue': '8.1.0',
    '@vitejs/plugin-vue': '6.1.2',
    '@vue/language-core': '3.4.4',
    jsdom: '31.3.0',
    nuxt: '4.7.1',
    postcss: '8.5.35',
    tailwindcss: '4.3.5',
    tsdown: '0.23.11',
    typescript: '6.0.3',
    'unplugin-vue': '8.0.1',
    vite: '8.4.4',
    vitest: '5.1.2',
    vue: '3.5.48',
    'vue-router': '5.7.6',
    'vue-tsc': '3.4.4',
}

export const VITEST = `import vue from '@vitejs/plugin-vue'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [vue()],
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

export const versions = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

export const json = (value: unknown) => ({ json: value })

const TESTING = ['vitest', '@testing-library/vue', '@testing-library/dom', 'jsdom']

export const testing = (projects: { name: string; dependencies: string[] }[], name: string) => {
    const used = new Set(projects.find((project) => project.name === name)?.dependencies ?? [])
    const missing = TESTING.filter((tool) => !used.has(tool))
    const environment = used.has('vitest') ? '' : '/** @vitest-environment jsdom */\n\n'
    if (missing.length === 0) return { environment, files: {} }
    return {
        environment,
        files: {
            'package.json': json({
                scripts: { test: 'vitest run' },
                devDependencies: versions(missing),
            }),
        },
    }
}
