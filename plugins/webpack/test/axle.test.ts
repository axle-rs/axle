import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    const { dirname } = require('node:path')
    mkdirSync(dirname('dist/main.js'), { recursive: true })
    writeFileSync('dist/main.js', 'built')
    console.log('webpack ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs webpack through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('webpack', TOOL),
        'axle.toml': `[plugins.webpack]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { webpack: 'file:../../tools/webpack' },
        }),
        'packages/web/webpack.config.js': 'module.exports = {}\n',
        'packages/web/.gitignore': 'dist/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/dist/main.js')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)
