import { existsSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    const { dirname } = require('node:path')
    mkdirSync(dirname('.next/server/page.js'), { recursive: true })
    writeFileSync('.next/server/page.js', 'built')
    console.log('next ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Next.js through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('next', TOOL),
        'axle.toml': `[plugins.next]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { next: 'file:../../tools/next' },
        }),
        'packages/web/next.config.mjs': 'export default {}\n',
        'packages/web/.gitignore': '.next/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/.next/server/page.js')
    rmSync(output)
    const second = axle(root, ['run', 'build', '--json'])
    expect(statuses(second)).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('moves an app to Next.js 16 with axle migrate --upgrade', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const manifest = 'packages/web/package.json'
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.next]\nsource = "${plugin}"\n`,
        [manifest]: `${JSON.stringify(
            {
                name: 'web',
                scripts: { lint: 'next lint' },
                dependencies: { next: '^15.5.0' },
                devDependencies: { eslint: '^9.0.0' },
            },
            null,
            2,
        )}\n`,
        'packages/web/next.config.mjs': 'export default {}\n',
    })
    const upgraded = axle(root, ['migrate', '--upgrade'])
    expect(upgraded.stderr).toBe('')
    expect(upgraded.status).toBe(0)
    expect(upgraded.stdout).toContain('plugin next: web: next ^15.5.0 is now ^16.0.0')
    expect(JSON.parse(readFileSync(join(root, manifest), 'utf8'))).toEqual({
        name: 'web',
        scripts: { lint: 'eslint .' },
        dependencies: { next: '^16.0.0' },
        devDependencies: { eslint: '^9.0.0' },
    })
    const again = axle(root, ['migrate', '--upgrade', '--check'])
    expect(again.status).toBe(0)
}, 120_000)

it('writes a page with the files beside it through next:page', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.next]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'next:page',
        '--set',
        'app=@acme/web',
        '--set',
        'route=(shop)/blog/[slug]',
        '--set',
        'files=loading,error',
        '--set',
        'client=false',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const page = join(root, 'apps/web/app/(shop)/blog/[slug]')
    expect(readFileSync(join(page, 'page.tsx'), 'utf8')).toBe(
        "import { Suspense } from 'react'\n\nexport default function Page({ params }: PageProps<'/blog/[slug]'>) {\n    return (\n        <Suspense fallback={<h1>/blog/[slug]</h1>}>\n            <Heading params={params} />\n        </Suspense>\n    )\n}\n\nasync function Heading({ params }: { params: PageProps<'/blog/[slug]'>['params'] }) {\n    const { slug } = await params\n    return <h1>/blog/[slug]: {slug}</h1>\n}\n",
    )
    expect(readFileSync(join(page, 'loading.tsx'), 'utf8')).toContain('Loading')
    expect(readFileSync(join(page, 'error.tsx'), 'utf8')).toMatch(/^'use client'/u)
    expect(existsSync(join(page, 'layout.tsx'))).toBe(false)
}, 120_000)
