import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    mkdirSync('build', { recursive: true })
    writeFileSync('build/index.html', '<p>built</p>')
    console.log('rsbuild ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Rsbuild through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('rsbuild', TOOL),
        'axle.toml': `[plugins.rsbuild]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { rsbuild: 'file:../../tools/rsbuild' },
        }),
        'packages/web/rsbuild.config.mjs':
            "export default { output: { distPath: { root: 'build' } } }\n",
        'packages/web/.gitignore': 'build/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/build/index.html')
    rmSync(output)
    expect(statuses(axle(root, ['run', 'build', '--json']))).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('<p>built</p>')
}, 120_000)
