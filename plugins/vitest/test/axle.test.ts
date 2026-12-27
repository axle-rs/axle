import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool, write } from '../../testing.mts'

const VITEST = `const { existsSync } = require('node:fs')
console.log(process.argv.slice(2).join(' '))
process.exitCode = existsSync('broken.test.ts') ? 1 : 0
`

it('runs Vitest through Axle and caches the result until a file changes', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('vitest', VITEST),
        'axle.toml': `[plugins.vitest]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { vitest: 'file:../../tools/vitest' },
        }),
        'packages/web/vitest.config.ts': 'export default {}\n',
        'packages/web/sum.test.ts': '',
    })
    const first = axle(root, ['run', 'test', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#test', 'passed']])
    expect(first.stdout).toContain('"line":"run"')
    expect(statuses(axle(root, ['run', 'test', '--json']))).toEqual([['web#test', 'cached']])
    write(root, { 'packages/web/broken.test.ts': '' })
    const broken = axle(root, ['run', 'test', '--json'])
    expect(broken.status).toBe(1)
    expect(statuses(broken)).toEqual([['web#test', 'failed']])
}, 120_000)

it('writes a test beside a module through vitest:test', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.vitest]\nsource = "${plugin}"\n`,
        'packages/ui/package.json': JSON.stringify({ name: '@acme/ui' }),
    })
    const generated = axle(root, [
        'generate',
        'vitest:test',
        'lib/format-date',
        '--set',
        'package=@acme/ui',
        '--set',
        'environment=jsdom',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const [header, ...rest] = readFileSync(
        join(root, 'packages/ui/src/lib/format-date.test.ts'),
        'utf8',
    ).split('\n')
    expect(header?.split(/\s+/u)).toEqual([
        '/**',
        ['@vitest', 'environment'].join('-'),
        'jsdom',
        '*/',
    ])
    expect(rest.join('\n')).toBe(
        "\nimport { describe, it } from 'vitest'\n\ndescribe('format-date', () => {\n    it.todo('does what it says')\n})\n",
    )
}, 120_000)

it('stops vitest:setup in a package that already tests with Jest', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.vitest]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { jest: '*' },
        }),
    })
    const generated = axle(root, [
        'generate',
        'vitest:setup',
        '--set',
        'package=web',
        '--no-install',
    ])
    expect(generated.status).toBe(1)
    expect(generated.stderr).toContain(
        'packages/web already uses jest, so generator vitest:setup would clash with it',
    )
    expect(existsSync(join(root, 'packages/web/vitest.config.ts'))).toBe(false)
}, 120_000)
