import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions, vitestConfig } from '../versions.ts'

const TESTING = ['vitest', '@testing-library/svelte', '@testing-library/dom', 'jsdom']
const component = (name: string) => `<script lang="ts">
    let { title }: { title: string } = $props()
</script>

<section class="${name.replaceAll(/([a-z0-9])([A-Z])/gu, '$1-$2').toLowerCase()}">
    <h2>{title}</h2>
</section>
`

const test = (name: string) => `import { render, screen } from '@testing-library/svelte'
import { expect, it } from 'vitest'

import ${name} from './${name}.svelte'

it('shows its title', () => {
    render(${name}, { title: 'Hello' })
    expect(screen.getByText('Hello')).toBeDefined()
})
`

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name, directory } = variables
    const files: GeneratedFiles = { [`${directory}/${name}.svelte`]: component(name) }
    if (variables.test !== 'true') return files
    files[`${directory}/${name}.test.ts`] = test(name)
    const used = new Set(
        projects.find((project) => project.name === variables.package)?.dependencies ?? [],
    )
    const missing = TESTING.filter((tool) => !used.has(tool))
    if (missing.length > 0) {
        files['package.json'] = json({
            ...(used.has('vitest') ? {} : { scripts: { test: 'vitest run' } }),
            devDependencies: versions(missing),
        })
    }
    if (!used.has('vitest')) {
        files['vitest.config.ts'] = {
            missing: used.has('@sveltejs/kit')
                ? vitestConfig('sveltekit', '@sveltejs/kit/vite')
                : vitestConfig('svelte', '@sveltejs/vite-plugin-svelte'),
        }
    }
    return files
}
