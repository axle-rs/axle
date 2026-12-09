import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { testing } from '../versions.ts'

const component = (name: string) => `<script setup lang="ts">
defineProps<{ title: string }>()
</script>

<template>
    <section class="${name.replaceAll(/([a-z0-9])([A-Z])/gu, '$1-$2').toLowerCase()}">
        <h2>{{ title }}</h2>
    </section>
</template>
`

const test = (
    name: string,
    environment: string,
) => `${environment}import { render, screen } from '@testing-library/vue'
import { expect, it } from 'vitest'

import ${name} from './${name}.vue'

it('shows its title', () => {
    render(${name}, { props: { title: 'Hello' } })
    expect(screen.getByText('Hello')).toBeDefined()
})
`

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name, directory } = variables
    let files: GeneratedFiles = { [`${directory}/${name}.vue`]: component(name) }
    if (variables.test === 'true') {
        const setup = testing(projects, variables.package)
        files[`${directory}/${name}.test.ts`] = test(name, setup.environment)
        files = { ...files, ...setup.files }
    }
    return files
}
