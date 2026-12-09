import { existsSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "build") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("build/index.js"), { recursive: true })
    writeFileSync("build/index.js", 'built')
    console.log('vite ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs SvelteKit through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('vite', TOOL),
        ...tool('kit', ''),
        'axle.toml': `[plugins.svelte]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: {
                vite: 'file:../../tools/vite',
                '@sveltejs/kit': 'file:../../tools/kit',
            },
        }),
        'packages/web/svelte.config.js': 'export default {}\n',
        'packages/web/.gitignore': 'build/\n.svelte-kit/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/build/index.js')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('writes a page with a server load through svelte:route', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.svelte]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'svelte:route',
        '--set',
        'app=@acme/web',
        '--set',
        'route=(app)/blog/[slug]',
        '--set',
        'load=server',
        '--set',
        'files=error',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const page = join(root, 'apps/web/src/routes/(app)/blog/[slug]')
    expect(readFileSync(join(page, '+page.svelte'), 'utf8')).toContain('<h1>/blog/[slug]</h1>')
    expect(readFileSync(join(page, '+page.server.ts'), 'utf8')).toContain(
        'export const load: PageServerLoad',
    )
    expect(readFileSync(join(page, '+error.svelte'), 'utf8')).toContain(
        "import { page } from '$app/state'",
    )
    expect(existsSync(join(page, '+layout.svelte'))).toBe(false)
}, 120_000)

it('creates a SvelteKit app in apps through svelte:app', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.svelte]\nsource = "${plugin}"\n`,
        'apps/site/package.json': JSON.stringify({ name: 'site' }),
    })
    const generated = axle(root, [
        'generate',
        'svelte:app',
        'web',
        '--set',
        'styling=tailwind',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const app = join(root, 'apps/web')
    expect(readFileSync(join(app, 'src/routes/+page.svelte'), 'utf8')).toContain(
        '<Greeting name="web" />',
    )
    expect(readFileSync(join(app, 'src/app.css'), 'utf8')).toBe("@import 'tailwindcss';\n")
    expect(readFileSync(join(app, 'package.json'), 'utf8')).toContain('"@sveltejs/kit"')
}, 120_000)
