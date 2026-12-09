import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { kebab, pascal } from '../versions.ts'

export default function generate({
    variables,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const name = kebab(variables.name)
    const type = pascal(name)
    const files: GeneratedFiles = {
        [`${name}.ts`]: `import { Injectable, signal } from '@angular/core'

@Injectable({ providedIn: 'root' })
export class ${type} {
    readonly items = signal<string[]>([])

    add(item: string): void {
        this.items.update((items) => [...items, item])
    }
}
`,
    }
    if (variables.test === 'true') {
        files[`${name}.spec.ts`] = `import { TestBed } from '@angular/core/testing'
import { expect, it } from 'vitest'

import { ${type} } from './${name}'

it('keeps what it was given', () => {
    const service = TestBed.inject(${type})
    service.add('first')
    expect(service.items()).toEqual(['first'])
})
`
    }
    return files
}
