import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `if (process.argv.slice(2).join(' ') === "**/*.css --allow-empty-input") {
    console.log('stylelint ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Stylelint through Axle and keeps the result in the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('stylelint', TOOL),
        'axle.toml': `[plugins.stylelint]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { stylelint: 'file:../../tools/stylelint' },
        }),
        'packages/web/stylelint.config.mjs': 'export default {}\n',
        'packages/web/src/app.css': 'a {}\n',
    })
    const first = axle(root, ['run', 'lint:css', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#lint:css', 'passed']])
    const second = axle(root, ['run', 'lint:css', '--json'])
    expect(statuses(second)).toEqual([['web#lint:css', 'cached']])
}, 120_000)
