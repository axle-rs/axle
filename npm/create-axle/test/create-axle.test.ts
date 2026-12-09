import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { afterAll, beforeAll, describe, expect, it } from 'vitest'

const packageRoot = fileURLToPath(new URL('../', import.meta.url))
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8'))
const bin = join(packageRoot, manifest.bin['create-axle'])
const created = join(packageRoot, '.created')
const binary =
    process.env['AXLE_BINARY'] ??
    join(packageRoot, '../../target/debug', process.platform === 'win32' ? 'axle.exe' : 'axle')
const templates = join(packageRoot, '../../tests/fixtures/templates')

const create = (args: string[]) =>
    spawnSync(process.execPath, [bin, ...args], {
        cwd: created,
        encoding: 'utf8',
        env: {
            ...Object.fromEntries(
                Object.entries(process.env).filter(
                    ([key]) => key.toLowerCase() !== 'npm_config_user_agent',
                ),
            ),
            AXLE_BINARY: binary,
            AXLE_TEMPLATES: templates,
            npm_config_user_agent: 'pnpm/10.30.1 npm/? node/v26.0.0',
        },
    })

describe('create-axle', () => {
    beforeAll(() => {
        rmSync(created, { recursive: true, force: true })
        mkdirSync(created, { recursive: true })
    })

    afterAll(() => {
        rmSync(created, { recursive: true, force: true })
    })

    it('prints its version', () => {
        const version = create(['--version'])
        expect(version.status).toBe(0)
        expect(version.stdout.trim()).toBe(`create-axle ${manifest.version}`)
    })

    it.skipIf(!existsSync(binary))('hands its arguments to axle create', () => {
        const result = create(['shop', '--template', 'web', '--no-install', '--no-git'])
        expect(result.status).toBe(0)
        expect(result.stdout).toContain('pnpm build')
        const root = JSON.parse(readFileSync(join(created, 'shop', 'package.json'), 'utf8'))
        expect(root.name).toBe('shop')
        expect(root.packageManager).toBe('pnpm@10.30.1')
        expect(existsSync(join(created, 'shop', 'apps', 'web', 'build.js'))).toBe(true)
    })

    it.skipIf(!existsSync(binary))('passes axle create’s exit code on', () => {
        const result = create(['taken', '--template', 'cobol', '--yes'])
        expect(result.status).toBe(1)
        expect(result.stderr).toContain("there's no template named cobol")
    })
})
