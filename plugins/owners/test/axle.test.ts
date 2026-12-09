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

const repository = (files: Record<string, string>) => {
    const root = mkdtempSync(join(tmpdir(), 'axle-owners-'))
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
    return root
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

describe('axle with the owners plugin', () => {
    it('keeps CODEOWNERS in step through axle sync', () => {
        const source = folder.replaceAll('\\', '/').replace(/\/$/, '')
        const root = repository({
            'package.json': '{ "name": "shop", "private": true, "workspaces": ["packages/*"] }',
            'packages/web/package.json': '{ "name": "web" }',
            'packages/web/axle.toml': 'tags = ["team:web"]\n',
            'packages/ui/package.json': '{ "name": "ui" }',
            'packages/ui/axle.toml': 'tags = ["owner:@acme/design"]\n',
            'axle.toml': `[plugins.owners]\nsource = "${source}"\nformat = ["github", "gitlab"]\ndefault = ["@acme/maintainers"]\ntags = { "team:web" = ["@acme/web"] }\n`,
        })
        const stale = axle(root, ['sync', '--check'])
        expect(stale.status).toBe(1)
        expect(stale.stderr).toContain(
            'these files are out of date: .github/CODEOWNERS, CODEOWNERS',
        )
        const synced = axle(root, ['sync'])
        expect(synced.status).toBe(0)
        const written = readFileSync(join(root, '.github/CODEOWNERS'), 'utf8')
        expect(written).toBe(
            [
                "# Written by Axle's owners plugin from [plugins.owners] in axle.toml.",
                "# Don't edit it: change the settings, then run axle sync.",
                '',
                '*               @acme/maintainers',
                '/packages/ui/   @acme/design',
                '/packages/web/  @acme/web',
                '',
            ].join('\n'),
        )
        expect(readFileSync(join(root, 'CODEOWNERS'), 'utf8')).toBe(written)
        const current = axle(root, ['sync', '--check'])
        expect(current.status).toBe(0)
        expect(current.stdout.trim()).toBe('Nothing to change.')
    })
})
