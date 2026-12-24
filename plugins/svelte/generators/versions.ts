const VERSIONS = {
    '@sveltejs/adapter-auto': '10.0.0',
    '@sveltejs/kit': '3.5.2',
    '@sveltejs/package': '3.0.3',
    '@sveltejs/vite-plugin-svelte': '7.3.3',
    '@tailwindcss/vite': '4.3.5',
    '@testing-library/dom': '10.4.2',
    '@testing-library/svelte': '5.4.2',
    jsdom: '31.0.1',
    svelte: '5.60.2',
    'svelte-check': '4.7.9',
    tailwindcss: '4.3.5',
    typescript: '6.0.3',
    vite: '8.4.2',
    vitest: '5.1.2',
}

export const versions = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

export const json = (value: unknown) => ({ json: value })

export const TESTING = ['vitest', '@testing-library/svelte', '@testing-library/dom', 'jsdom']

export const vitestConfig = (plugin: string, from: string) => `import { ${plugin} } from '${from}'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [${plugin}()],
    resolve: { conditions: ['browser'] },
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`
