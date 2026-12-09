import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    const { dirname } = require('node:path')
    mkdirSync(dirname('.output/server/index.mjs'), { recursive: true })
    writeFileSync('.output/server/index.mjs', 'built')
    console.log('nuxt ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Nuxt through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('nuxt', TOOL),
        'axle.toml': `[plugins.nuxt]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { nuxt: 'file:../../tools/nuxt' },
        }),
        'packages/web/nuxt.config.ts': 'export default {}\n',
        'packages/web/.gitignore': '.output/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/.output/server/index.mjs')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('writes a page that fetches through nuxt:page', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.nuxt]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'nuxt:page',
        '--set',
        'app=@acme/web',
        '--set',
        'route=blog/[slug]',
        '--set',
        'fetch=true',
        '--set',
        'url=/api/posts',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const page = readFileSync(join(root, 'apps/web/app/pages/blog/[slug].vue'), 'utf8')
    expect(page).toContain("const { data } = await useFetch('/api/posts')")
    expect(page).toContain('<h1>{{ route.path }}</h1>')
}, 120_000)
