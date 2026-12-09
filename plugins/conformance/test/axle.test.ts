import { execSync, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { beforeAll, describe, expect, it } from 'vitest'

const folder = fileURLToPath(new URL('..', import.meta.url))
const binary =
    process.env['AXLE_BINARY'] ??
    join(folder, '../../target/debug', process.platform === 'win32' ? 'axle.exe' : 'axle')

const write = (root: string, files: Record<string, string>) => {
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
}

const axle = (root: string, args: string[]) =>
    spawnSync(binary, args, {
        cwd: root,
        encoding: 'utf8',
        env: { ...process.env, AXLE_CACHE: 'none' },
    })

beforeAll(() => {
    if (!existsSync(binary)) {
        throw new Error(`${binary} isn't built yet: run cargo build first, or set AXLE_BINARY`)
    }
    const { scripts } = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as {
        scripts: Record<string, string>
    }
    execSync(scripts['build'] ?? '', {
        cwd: folder,
        stdio: 'pipe',
        env: {
            ...process.env,
            PATH: [join(folder, 'node_modules/.bin'), process.env['PATH']].join(delimiter),
        },
    })
})

describe('axle with the conformance plugin', () => {
    it('reports broken rules with axle boundaries until they are fixed', () => {
        const source = folder.replaceAll('\\', '/').replace(/\/$/, '')
        const root = mkdtempSync(join(tmpdir(), 'axle-conformance-'))
        write(root, {
            'package.json': '{ "name": "shop", "private": true, "workspaces": ["packages/*"] }',
            'packages/web/package.json': '{ "name": "web", "license": "MIT" }',
            'packages/web/README.md': '# web\n',
            'packages/web/axle.toml': 'tags = ["type:app"]\n',
            'packages/ui/package.json': '{ "name": "ui" }',
            'packages/ui/README.md': '# ui\n',
            'axle.toml': `[plugins.conformance]\nsource = "${source}"\nreadme = true\nlicense = { tags = ["type:app"] }\nscripts = { scripts = ["build"], severity = "warning" }\n`,
        })
        const broken = axle(root, ['boundaries'])
        expect(broken.status).toBe(0)
        expect(broken.stderr).toContain(
            'warning: packages/ui/package.json: has no build script (conformance/scripts)',
        )
        expect(broken.stdout).toContain('No problems and 2 warnings in 2 projects')
        write(root, {
            'packages/web/package.json': '{ "name": "web", "scripts": { "build": "vite" } }',
        })
        const json = axle(root, ['boundaries', '--json'])
        expect(json.status).toBe(1)
        const { problems } = JSON.parse(json.stdout) as { problems: Record<string, unknown>[] }
        expect(
            problems.map((problem) => [problem['rule'], problem['project'], problem['severity']]),
        ).toEqual([
            ['scripts', 'ui', 'warning'],
            ['license', 'web', 'error'],
        ])
        const filtered = axle(root, ['boundaries', '--filter', 'ui'])
        expect(filtered.status).toBe(0)
    })
})
