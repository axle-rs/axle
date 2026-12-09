import { existsSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, listed, repository, statuses, tool } from '../../testing.mts'

const VITE = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    mkdirSync('dist', { recursive: true })
    writeFileSync('dist/index.html', 'built')
    console.log('built in 1ms')
}
`

it('builds a Vite package through Axle and restores the build from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('vite', VITE),
        'axle.toml': `[plugins.vite]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { vite: 'file:../../tools/vite' },
        }),
        'packages/web/vite.config.mjs': 'export default {}\n',
    })
    const tasks = listed(axle(root, ['list', '--json']))
    expect(tasks['web#preview']).toMatchObject({
        command: 'npx --no -- vite preview',
        persistent: true,
    })
    expect(tasks['web#dev']).toMatchObject({ command: 'npx --no -- vite', persistent: true })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const dist = join(root, 'packages/web/dist')
    rmSync(dist, { recursive: true })
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(
        existsSync(join(dist, 'index.html')) && readFileSync(join(dist, 'index.html'), 'utf8'),
    ).toBe('built')
}, 120_000)
