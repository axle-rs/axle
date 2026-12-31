const VERSIONS = {
    '@babel/core': '7.29.17',
    '@playwright/test': '1.66.1',
    '@react-router/dev': '8.5.5',
    '@react-router/fs-routes': '8.5.5',
    '@react-router/node': '8.5.5',
    '@react-router/serve': '8.5.5',
    '@rsbuild/core': '2.3.10',
    '@rsbuild/plugin-react': '2.1.1',
    '@rspack/cli': '2.3.7',
    '@rspack/core': '2.3.7',
    '@rspack/dev-server': '2.2.3',
    '@rspack/plugin-react-refresh': '2.0.4',
    '@swc/core': '1.16.32',
    '@tailwindcss/postcss': '4.3.5',
    '@tailwindcss/vite': '4.3.5',
    '@tanstack/react-router': '1.171.0',
    '@testing-library/dom': '10.4.2',
    '@testing-library/react': '16.3.3',
    '@testing-library/react-native': '14.1.1',
    '@types/jest': '30.0.0',
    '@types/node': '26.6.12',
    '@types/react': '19.3.4',
    '@types/react-dom': '19.3.0',
    '@vitejs/plugin-react': '6.3.1',
    'css-loader': '7.1.5',
    esbuild: '0.28.2',
    expo: '58.1.4',
    'expo-router': '58.0.35',
    'expo-status-bar': '58.0.6',
    'html-webpack-plugin': '5.6.8',
    isbot: '5.2.6',
    'jest-expo': '58.0.17',
    jest: '30.5.2',
    jsdom: '31.3.0',
    next: '16.5.3',
    postcss: '8.5.35',
    'postcss-loader': '8.2.2',
    react: '19.3.1',
    'react-dom': '19.3.1',
    'react-native': '0.88.2',
    'react-native-safe-area-context': '5.11.1',
    'react-native-screens': '4.31.0',
    'react-native-web': '0.21.4',
    'react-router': '8.5.5',
    rollup: '4.70.1',
    'rollup-plugin-esbuild': '6.2.1',
    'style-loader': '4.0.0',
    'swc-loader': '0.2.7',
    tailwindcss: '4.3.5',
    tsdown: '0.23.11',
    typescript: '6.0.3',
    vite: '8.4.4',
    vitest: '5.1.2',
    webpack: '5.114.1',
    'webpack-cli': '7.3.3',
    'webpack-dev-server': '6.4.1',
}

const EXPO: Record<string, string> = {
    react: '19.3.0',
    'react-dom': '19.3.0',
    'react-native': '0.88.2',
    'react-native-screens': '~4.31.0',
    typescript: '~6.0.3',
}

export const versions = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

export const expo = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        Object.entries(versions(names)).map(([name, range]) => [name, EXPO[name] ?? range]),
    )

export const json = (value: unknown) => ({ json: value })

export const VITEST = `import react from '@vitejs/plugin-react'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [react()],
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

const VITEST_CONFIG = `import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

const TESTING = ['vitest', '@testing-library/react', '@testing-library/dom', 'jsdom']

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
            ...(used.has('vitest') ? {} : { 'vitest.config.ts': { missing: VITEST_CONFIG } }),
        },
    }
}
