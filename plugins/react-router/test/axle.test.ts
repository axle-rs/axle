import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "build") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("build/server/index.js"), { recursive: true })
    writeFileSync("build/server/index.js", 'built')
    console.log('react-router ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs React Router through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('react-router', TOOL),
        'axle.toml': `[plugins.react-router]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { 'react-router': 'file:../../tools/react-router' },
        }),
        'packages/web/react-router.config.ts': 'export default {}\n',
        'packages/web/.gitignore': 'build/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/build/server/index.js')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('writes a route module with a loader through react-router:route', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.react-router]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'react-router:route',
        'blog.$slug',
        '--set',
        'app=@acme/web',
        '--set',
        'data=loader',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const route = readFileSync(join(root, 'apps/web/app/routes/blog.$slug.tsx'), 'utf8')
    expect(route).toContain("import type { Route } from './+types/blog.$slug'")
    expect(route).toContain('export async function loader({ params }: Route.LoaderArgs)')
    expect(route).toContain(
        'export default function BlogSlug({ loaderData }: Route.ComponentProps)',
    )
    expect(route).not.toContain('action')
}, 120_000)
