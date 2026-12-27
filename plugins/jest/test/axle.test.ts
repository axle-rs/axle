import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool, write } from '../../testing.mts'

const JEST = `const { existsSync } = require('node:fs')
console.log('Tests: 1 passed')
process.exitCode = existsSync('broken.test.js') ? 1 : 0
`

it('runs Jest through Axle for a jest key in package.json and caches the result', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('jest', JEST),
        'axle.toml': `[plugins.jest]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { jest: 'file:../../tools/jest' },
            jest: { testEnvironment: 'node' },
        }),
        'packages/web/sum.test.js': '',
        'packages/docs/package.json': JSON.stringify({ name: 'docs' }),
    })
    const first = axle(root, ['run', 'test', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#test', 'passed']])
    expect(statuses(axle(root, ['run', 'test', '--json']))).toEqual([['web#test', 'cached']])
    write(root, { 'packages/web/broken.test.js': '' })
    const broken = axle(root, ['run', 'test', '--json'])
    expect(broken.status).toBe(1)
    expect(statuses(broken)).toEqual([['web#test', 'failed']])
}, 120_000)

it('stops jest:setup in a package that already tests with Vitest', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.jest]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { vitest: '*' },
        }),
    })
    const generated = axle(root, ['generate', 'jest:setup', '--set', 'package=web', '--no-install'])
    expect(generated.status).toBe(1)
    expect(generated.stderr).toContain(
        'packages/web already uses vitest, so generator jest:setup would clash with it',
    )
    expect(existsSync(join(root, 'packages/web/jest.config.mjs'))).toBe(false)
}, 120_000)
