import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { testing } from '../versions.ts'

const provider = (name: string) => {
    const line = `export function ${name}Provider({ initial = '', children }: { initial?: string; children: ReactNode }): ReactNode {`
    if (line.length <= 100) return line
    return `export function ${name}Provider({
    initial = '',
    children,
}: {
    initial?: string
    children: ReactNode
}): ReactNode {`
}

const context = (
    name: string,
) => `import { createContext, type ReactNode, use, useState } from 'react'

export interface ${name}Value {
    value: string
    setValue: (value: string) => void
}

const ${name}Context = createContext<${name}Value | null>(null)

${provider(name)}
    const [value, setValue] = useState(initial)
    return <${name}Context value={{ value, setValue }}>{children}</${name}Context>
}

export function use${name}(): ${name}Value {
    const found = use(${name}Context)
    if (!found) throw new Error('use${name} must be called inside a ${name}Provider')
    return found
}
`

const test = (
    name: string,
    environment: string,
) => `${environment}import { renderHook } from '@testing-library/react'
import type { ReactNode } from 'react'
import { expect, it } from 'vitest'

import { ${name}Provider, use${name} } from './${name}'

it('reads the value its provider holds', () => {
    const { result } = renderHook(() => use${name}(), {
        wrapper: ({ children }: { children: ReactNode }) => (
            <${name}Provider initial="first">{children}</${name}Provider>
        ),
    })
    expect(result.current.value).toBe('first')
})
`

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name, directory } = variables
    let files: GeneratedFiles = { [`${directory}/${name}.tsx`]: context(name) }
    if (variables.test === 'true') {
        const setup = testing(projects, variables.package)
        files[`${directory}/${name}.test.tsx`] = test(name, setup.environment)
        files = { ...files, ...setup.files }
    }
    return files
}
