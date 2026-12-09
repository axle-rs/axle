import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("dist/index.mjs"), { recursive: true })
    writeFileSync("dist/index.mjs", 'built')
    console.log('tsdown ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs tsdown through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('tsdown', TOOL),
        'axle.toml': `[plugins.tsdown]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { tsdown: 'file:../../tools/tsdown' },
        }),
        'packages/web/tsdown.config.ts': 'export default {}\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/dist/index.mjs')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)
