import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { kebab, pascal } from '../versions.ts'

export default function generate({
    variables,
}: GeneratorInput<{
    name: string
    package: string
    test: 'true' | 'false'
    prefix: string
    directory: string
}>) {
    const { prefix } = variables
    const name = kebab(variables.name)
    const type = pascal(name)
    const files: GeneratedFiles = {
        [`${name}.ts`]: `import { Component, input } from '@angular/core'

@Component({
    selector: '${prefix}-${name}',
    templateUrl: './${name}.html',
    styleUrl: './${name}.css',
})
export class ${type} {
    readonly title = input('${name}')
}
`,
        [`${name}.html`]: '<h2>{{ title() }}</h2>\n',
        [`${name}.css`]: ':host {\n    display: block;\n}\n',
    }
    if (variables.test === 'true') {
        files[`${name}.spec.ts`] = `import { TestBed } from '@angular/core/testing'
import { expect, it } from 'vitest'

import { ${type} } from './${name}'

it('shows its title', async () => {
    const fixture = TestBed.createComponent(${type})
    fixture.componentRef.setInput('title', 'Hello')
    await fixture.whenStable()
    const element = fixture.nativeElement as HTMLElement
    expect(element.textContent).toContain('Hello')
})
`
    }
    return files
}
