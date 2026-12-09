import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; package: string; path: string; directory: string }>) {
    const { name, path } = variables
    return {
        [`${name}.cy.ts`]: `describe('${name.replaceAll('-', ' ')}', () => {
    it('opens ${path}', () => {
        cy.visit('${path}')
    })
})
`,
    }
}
