import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
const composable = (name: string) => `import { ref } from 'vue'

export function ${name}<T>(initial: T) {
    const value = ref(initial)
    const set = (next: T) => {
        value.value = next
    }
    return { value, set }
}
`

const test = (name: string) => `import { expect, it } from 'vitest'

import { ${name} } from './${name}'

it('starts with the value it was given and changes', () => {
    const { value, set } = ${name}(1)
    expect(value.value).toBe(1)
    set(2)
    expect(value.value).toBe(2)
})
`

export default function generate({
    variables,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name } = variables
    const files: GeneratedFiles = { [`${name}.ts`]: composable(name) }
    if (variables.test === 'true') files[`${name}.test.ts`] = test(name)
    return files
}
