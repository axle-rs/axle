import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "build") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("dist/index.html"), { recursive: true })
    writeFileSync("dist/index.html", 'built')
    console.log('astro ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Astro through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('astro', TOOL),
        'axle.toml': `[plugins.astro]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { astro: 'file:../../tools/astro' },
        }),
        'packages/web/astro.config.mjs': 'export default {}\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/dist/index.html')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('writes a dynamic page in a layout through astro:page', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.astro]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'astro:page',
        '--set',
        'site=@acme/web',
        '--set',
        'route=blog/[slug]',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const page = readFileSync(join(root, 'apps/web/src/pages/blog/[slug].astro'), 'utf8')
    expect(page).toContain("import Layout from '../../layouts/Layout.astro'")
    expect(page).toContain('const { slug } = Astro.params')
    expect(page).toContain('<Layout>')
}, 120_000)
