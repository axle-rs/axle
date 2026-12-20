import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { ANGULAR, COMPILER, json, versions } from '../versions.ts'

export default function generate({ variables }: GeneratorInput<{ name: string }>) {
    const name = variables.name.split('/').at(-1) ?? variables.name
    const built = variables.name.replace(/^@/u, '').replace('/', '-')
    const peers = versions(['@angular/common', '@angular/core'])
    return {
        'ng-package.json': json({
            $schema: './node_modules/ng-packagr/ng-package.schema.json',
            dest: 'dist',
            lib: { entryFile: 'src/public-api.ts' },
        }),
        'src/public-api.ts': "export { Card } from './lib/card'\n",
        'src/lib/card.ts': `import { Component, input } from '@angular/core'

@Component({
    selector: 'lib-card',
    template: \`
        <section>
            <h2>{{ title() }}</h2>
            <ng-content />
        </section>
    \`,
})
export class Card {
    readonly title = input.required<string>()
}
`,
        'tsconfig.json': json({
            compilerOptions: {
                ...COMPILER,
                declaration: true,
                declarationMap: true,
                sourceMap: true,
                inlineSources: true,
                types: [],
            },
            angularCompilerOptions: { ...ANGULAR, compilationMode: 'partial' },
            include: ['src/**/*.ts'],
        }),
        'package.json': json({
            name: variables.name,
            version: '0.0.0',
            type: 'module',
            module: `./dist/fesm2022/${built}.mjs`,
            typings: `./dist/types/${built}.d.ts`,
            scripts: { build: 'ng-packagr -p ng-package.json -c tsconfig.json' },
            peerDependencies: peers,
            dependencies: versions(['tslib']),
            devDependencies: versions([
                '@angular/common',
                '@angular/compiler',
                '@angular/compiler-cli',
                '@angular/core',
                'ng-packagr',
                'typescript',
            ]),
        }),
        '.gitignore': `node_modules/\ndist/\n`,
        'README.md': `# ${name}\n\nAn Angular library, built with \`ng-packagr\` into \`dist\`, which the repository's apps import.\n`,
    }
}
