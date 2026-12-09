import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'export') {
    const { dirname } = require('node:path')
    mkdirSync(dirname('dist/index.html'), { recursive: true })
    writeFileSync('dist/index.html', 'built')
    console.log('expo ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Expo through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('expo', TOOL),
        'axle.toml': `[plugins.react-native]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { expo: 'file:../../tools/expo' },
        }),
        'packages/web/app.json': '{ "expo": {} }\n',
        'packages/web/.gitignore': 'dist/\n',
    })
    const first = axle(root, ['run', 'export', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#export', 'passed']])
    const output = join(root, 'packages/web/dist/index.html')
    rmSync(output)
    const second = axle(root, ['run', 'export', '--json'])
    expect(statuses(second)).toEqual([['web#export', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)
