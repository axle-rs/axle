import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === '--noEmit') {
    console.log('tsc ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs TypeScript through Axle and replays it from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('tsc', TOOL),
        'axle.toml': `[plugins.typescript]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { tsc: 'file:../../tools/tsc' },
        }),
        'packages/web/tsconfig.json': '{}\n',
    })
    const first = axle(root, ['run', 'typecheck', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#typecheck', 'passed']])
    const second = axle(root, ['run', 'typecheck', '--json'])
    expect(statuses(second)).toEqual([['web#typecheck', 'cached']])
}, 120_000)
