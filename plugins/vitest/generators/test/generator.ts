import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

const VERSIONS = { vitest: '^5.1.2', jsdom: '^31.0.1', 'happy-dom': '^21.0.4' }

export default function generate({
    variables,
    projects,
}: GeneratorInput<{
    name: string
    package: string
    environment: 'node' | 'jsdom' | 'happy-dom'
    directory: string
}>) {
    const { name, environment, directory } = variables
    const module = name.slice(name.lastIndexOf('/') + 1)
    const header = environment === 'node' ? '' : `/** @vitest-environment ${environment} */\n\n`
    const files: GeneratedFiles = {
        [`${directory}/${name}.test.ts`]: `${header}import { describe, it } from 'vitest'

describe('${module}', () => {
    it.todo('does what it says')
})
`,
    }
    const used = new Set(
        projects.find((project) => project.name === variables.package)?.dependencies ?? [],
    )
    const missing = (['vitest', ...(environment === 'node' ? [] : [environment])] as const).filter(
        (tool) => !used.has(tool),
    )
    if (missing.length > 0) {
        files['package.json'] = {
            json: {
                scripts: { test: 'vitest run' },
                devDependencies: Object.fromEntries(missing.map((tool) => [tool, VERSIONS[tool]])),
            },
        }
    }
    return files
}
