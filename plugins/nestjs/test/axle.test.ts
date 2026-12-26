import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "build") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("dist/main.js"), { recursive: true })
    writeFileSync("dist/main.js", 'built')
    console.log('nest ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs NestJS through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('nest', TOOL),
        'axle.toml': `[plugins.nestjs]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { nest: 'file:../../tools/nest' },
        }),
        'packages/web/nest-cli.json': '{}\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/dist/main.js')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it("writes a resource whose imports end as the app's own do through nestjs:resource", () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const app = (ending: string) => {
        const root = folder({
            'package.json': JSON.stringify({ name: 'root', private: true }),
            'pnpm-workspace.yaml': 'packages:\n    - apps/*\n',
            'axle.toml': `[plugins.nestjs]\nsource = "${plugin}"\n`,
            'apps/api/package.json': JSON.stringify({ name: 'api' }),
            'apps/api/src/app.module.ts': `import { Module } from '@nestjs/common'\n\nimport { AppController } from './app.controller${ending}'\n\n@Module({ controllers: [AppController] })\nexport class AppModule {}\n`,
        })
        const generated = axle(root, [
            'generate',
            'nestjs:resource',
            'cats',
            '--set',
            'app=api',
            '--no-install',
        ])
        expect(generated.stderr).toBe('')
        const read = (file: string) => readFileSync(join(root, 'apps/api/src', file), 'utf8')
        return [
            read('app.module.ts'),
            read('cats/cats.module.ts'),
            read('cats/cats.service.test.ts'),
        ]
    }
    for (const ending of ['', '.js']) {
        const [module, resource, test] = app(ending)
        expect(module).toContain(`from './cats/cats.module${ending}'`)
        expect(resource).toContain(`from './cats.controller${ending}'`)
        expect(test).toContain(`from './cats.service${ending}'`)
    }
}, 120_000)
