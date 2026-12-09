import type { GeneratorInput } from '@axle-rs/plugin/generators'
const VERSIONS = { vitest: '^5.1.2', jsdom: '^31.0.1', 'happy-dom': '^21.0.4' }

export default function generate({
    variables,
}: GeneratorInput<{ package: string; environment: 'node' | 'jsdom' | 'happy-dom' }>) {
    const { environment } = variables
    const tools: Record<string, string> = { vitest: VERSIONS.vitest }
    if (environment !== 'node') tools[environment] = VERSIONS[environment]
    return {
        'vitest.config.ts': `import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    test: { environment: '${environment}', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`,
        'package.json': {
            json: {
                scripts: { test: 'vitest run --passWithNoTests', 'test:watch': 'vitest' },
                devDependencies: tools,
            },
        },
    }
}
