import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { testing } from '../versions.ts'

const hook = (name: string) => `import { type Dispatch, type SetStateAction, useState } from 'react'

export function ${name}<T>(initial: T): readonly [T, Dispatch<SetStateAction<T>>] {
    const [value, setValue] = useState(initial)
    return [value, setValue] as const
}
`

const test = (
    name: string,
    environment: string,
) => `${environment}import { renderHook } from '@testing-library/react'
import { expect, it } from 'vitest'

import { ${name} } from './${name}'

it('starts with the value it was given', () => {
    const { result } = renderHook(() => ${name}(1))
    expect(result.current[0]).toBe(1)
})
`

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name, directory } = variables
    let files: GeneratedFiles = { [`${directory}/${name}.ts`]: hook(name) }
    if (variables.test === 'true') {
        const setup = testing(projects, variables.package)
        files[`${directory}/${name}.test.ts`] = test(name, setup.environment)
        files = { ...files, ...setup.files }
    }
    return files
}
