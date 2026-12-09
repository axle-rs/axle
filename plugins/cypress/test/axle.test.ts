import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'run') {
    console.log('cypress ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Cypress through Axle and runs it again, since it is not cached', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('cypress', TOOL),
        'axle.toml': `[plugins.cypress]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { cypress: 'file:../../tools/cypress' },
        }),
        'packages/web/cypress.config.ts': 'export default { e2e: {} }\n',
    })
    const first = axle(root, ['run', 'e2e', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#e2e', 'passed']])
    const second = axle(root, ['run', 'e2e', '--json'])
    expect(statuses(second)).toEqual([['web#e2e', 'passed']])
}, 120_000)
