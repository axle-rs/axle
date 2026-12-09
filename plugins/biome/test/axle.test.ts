import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool, write } from '../../testing.mts'

const BIOME = `const { readFileSync } = require('node:fs')
const [command, folder] = process.argv.slice(2)
if (!['lint', 'check'].includes(command) || folder !== '.') {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exit(1)
}
const problems = readFileSync('index.js', 'utf8').includes('debugger')
console.log(problems ? 'index.js lint/suspicious/noDebugger' : 'Checked 1 file.')
process.exitCode = problems ? 1 : 0
`

it('checks through Axle and checks again when the root config changes', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('biome', BIOME),
        'axle.toml': `[plugins.biome]\nsource = "${plugin}"\n`,
        'biome.json': '{}\n',
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { biome: 'file:../../tools/biome' },
        }),
        'packages/web/biome.json': '{ "root": false, "extends": "//" }\n',
        'packages/web/index.js': 'export const one = 1\n',
    })
    const first = axle(root, ['run', 'lint', 'check', '--json'])
    expect(first.status).toBe(0)
    expect(
        statuses(first).toSorted(([left], [right]) => String(left).localeCompare(String(right))),
    ).toEqual([
        ['web#check', 'passed'],
        ['web#lint', 'passed'],
    ])
    expect(statuses(axle(root, ['run', 'check', '--json']))).toEqual([['web#check', 'cached']])
    write(root, { 'biome.json': '{ "linter": { "enabled": true } }\n' })
    expect(statuses(axle(root, ['run', 'check', '--json']))).toEqual([['web#check', 'passed']])
    write(root, { 'packages/web/index.js': 'debugger\n' })
    const broken = axle(root, ['run', 'lint', '--json'])
    expect(broken.status).toBe(1)
    expect(statuses(broken)).toEqual([['web#lint', 'failed']])
}, 120_000)
