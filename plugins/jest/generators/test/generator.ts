import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; package: string; directory: string }>) {
    const { name } = variables
    const module = name.slice(name.lastIndexOf('/') + 1)
    return {
        [`${name}.test.ts`]: `describe('${module}', () => {
    it.todo('does what it says')
})
`,
    }
}
