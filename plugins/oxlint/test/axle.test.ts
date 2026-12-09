import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool, write } from '../../testing.mts'

const OXLINT = `const { readFileSync } = require('node:fs')
const problems = readFileSync('index.js', 'utf8').includes('debugger')
console.log(problems ? 'index.js: no-debugger' : 'Found 0 warnings and 0 errors.')
process.exitCode = problems ? 1 : 0
`

it('lints through Axle and lints again when the root config changes', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('oxlint', OXLINT),
        'axle.toml': `[plugins.oxlint]\nsource = "${plugin}"\n`,
        '.oxlintrc.json': '{}\n',
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { oxlint: 'file:../../tools/oxlint' },
        }),
        'packages/web/.oxlintrc.json': '{ "extends": ["../../.oxlintrc.json"] }\n',
        'packages/web/index.js': 'export const one = 1\n',
    })
    const first = axle(root, ['run', 'lint', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#lint', 'passed']])
    expect(statuses(axle(root, ['run', 'lint', '--json']))).toEqual([['web#lint', 'cached']])
    write(root, { '.oxlintrc.json': '{ "rules": {} }\n' })
    expect(statuses(axle(root, ['run', 'lint', '--json']))).toEqual([['web#lint', 'passed']])
    write(root, { 'packages/web/index.js': 'debugger\n' })
    const broken = axle(root, ['run', 'lint', '--json'])
    expect(broken.status).toBe(1)
    expect(statuses(broken)).toEqual([['web#lint', 'failed']])
}, 120_000)
