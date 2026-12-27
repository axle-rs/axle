import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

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

it('leaves build folders out of the config stylelint:setup writes', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true }),
        'pnpm-workspace.yaml': 'packages:\n    - apps/*\n',
        'axle.toml': `[plugins.stylelint]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: 'web' }),
    })
    const generated = axle(root, [
        'generate',
        'stylelint:setup',
        '--set',
        'package=web',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const config = readFileSync(join(root, 'apps/web/stylelint.config.mjs'), 'utf8')
    for (const built of ['dist', 'storybook-static', '.next']) {
        expect(config).toContain(`'${built}/**'`)
    }
}, 120_000)
