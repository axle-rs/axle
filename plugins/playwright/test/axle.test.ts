import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool, write } from '../../testing.mts'

const PLAYWRIGHT = `const { mkdirSync, writeFileSync } = require('node:fs')
mkdirSync('playwright-report', { recursive: true })
writeFileSync('playwright-report/index.html', process.argv.slice(2).join(' '))
console.log('1 passed')
`

it('runs Playwright through Axle every time unless its settings cache it', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const settings = (extra: string) => `[plugins.playwright]\nsource = "${plugin}"\n${extra}`
    const root = repository({
        ...tool('playwright', PLAYWRIGHT),
        '.gitignore': 'node_modules/\n.axle/\nplaywright-report/\n',
        'axle.toml': settings(''),
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { playwright: 'file:../../tools/playwright' },
        }),
        'packages/web/playwright.config.ts': 'export default {}\n',
    })
    const first = axle(root, ['run', 'e2e', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#e2e', 'passed']])
    expect(existsSync(join(root, 'packages/web/playwright-report/index.html'))).toBe(true)
    expect(statuses(axle(root, ['run', 'e2e', '--json']))).toEqual([['web#e2e', 'passed']])
    write(root, { 'axle.toml': settings('cache = true\n') })
    expect(statuses(axle(root, ['run', 'e2e', '--json']))).toEqual([['web#e2e', 'passed']])
    expect(statuses(axle(root, ['run', 'e2e', '--json']))).toEqual([['web#e2e', 'cached']])
}, 120_000)

it('writes an end-to-end test through playwright:test', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.playwright]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({ name: '@acme/web' }),
    })
    const generated = axle(root, [
        'generate',
        'playwright:test',
        'signing in',
        '--set',
        'package=@acme/web',
        '--set',
        'page=/login',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const test = readFileSync(join(root, 'packages/web/e2e/signing-in.spec.ts'), 'utf8')
    expect(test).toContain("test('signing in'")
    expect(test).toContain("await page.goto('/login')")
}, 120_000)

it("starts the app with the repository's package manager through playwright:setup", () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true }),
        'pnpm-workspace.yaml': 'packages:\n  - packages/*\n',
        'axle.toml': `[plugins.playwright]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: '@acme/web',
            devDependencies: { vite: '^8.0.0' },
        }),
    })
    const generated = axle(root, [
        'generate',
        'playwright:setup',
        '--set',
        'package=@acme/web',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const config = readFileSync(join(root, 'packages/web/playwright.config.ts'), 'utf8')
    expect(config).toContain(
        "webServer: { command: 'pnpm run dev', url: 'http://localhost:5173', reuseExistingServer: true }",
    )
}, 120_000)
