import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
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
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name } = variables
    const files: GeneratedFiles = { [`${name}.svelte`]: component(name) }
    if (variables.test === 'true') files[`${name}.test.ts`] = test(name)
    return files
}
