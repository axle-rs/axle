import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `if (process.argv.slice(2).join(' ') === "--check . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore") {
    console.log('prettier ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Prettier through Axle and keeps the result in the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('prettier', TOOL),
        'axle.toml': `[plugins.prettier]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { prettier: 'file:../../tools/prettier' },
        }),
        'packages/web/.prettierrc': '{}\n',
    })
    const first = axle(root, ['run', 'format:check', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#format:check', 'passed']])
    const second = axle(root, ['run', 'format:check', '--json'])
    expect(statuses(second)).toEqual([['web#format:check', 'cached']])
}, 120_000)
