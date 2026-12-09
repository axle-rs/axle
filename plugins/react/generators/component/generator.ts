import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { testing } from '../versions.ts'

const component = (name: string, styled: boolean) => `import type { ReactNode } from 'react'
${styled ? `\nimport styles from './${name}.module.css'\n` : ''}
export interface ${name}Props {
    children?: ReactNode
}

export function ${name}({ children }: ${name}Props): ReactNode {
    return <div${styled ? ' className={styles.root}' : ''}>{children}</div>
}
`

const test = (
    name: string,
    environment: string,
) => `${environment}import { render, screen } from '@testing-library/react'
import { expect, it } from 'vitest'

import { ${name} } from './${name}'

it('shows its children', () => {
    render(<${name}>Hello</${name}>)
    expect(screen.getByText('Hello')).toBeDefined()
})
`

export default function generate({
    variables,
    projects,
}: GeneratorInput<{
    name: string
    package: string
    styles: 'none' | 'css-modules'
    test: 'true' | 'false'
    nested: 'true' | 'false'
    directory: string
}>) {
    const { name } = variables
    const styled = variables.styles === 'css-modules'
    const inside = `${variables.directory}/${variables.nested === 'true' ? `${name}/` : ''}`
    let files: GeneratedFiles = { [`${inside}${name}.tsx`]: component(name, styled) }
    if (styled) files[`${inside}${name}.module.css`] = '.root {\n    display: block;\n}\n'
    if (variables.test === 'true') {
        const setup = testing(projects, variables.package)
        files[`${inside}${name}.test.tsx`] = test(name, setup.environment)
        files = { ...files, ...setup.files }
    }
    if (variables.nested === 'true') files[`${inside}index.ts`] = `export * from './${name}'\n`
    return files
}
