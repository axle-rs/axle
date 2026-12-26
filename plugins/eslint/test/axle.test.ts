import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool, write } from '../../testing.mts'

const ESLINT = `const { readFileSync } = require('node:fs')
const problems = readFileSync('index.js', 'utf8').includes('debugger')
console.log(problems ? 'index.js: no-debugger' : 'clean')
process.exitCode = problems ? 1 : 0
`

it('lints through Axle and lints again when the root config changes', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('eslint', ESLINT),
        'axle.toml': `[plugins.eslint]\nsource = "${plugin}"\n`,
        'eslint.config.js': 'export default []\n',
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { eslint: 'file:../../tools/eslint' },
        }),
        'packages/web/eslint.config.js': "export { default } from '../../eslint.config.js'\n",
        'packages/web/index.js': 'export const one = 1\n',
    })
    const first = axle(root, ['run', 'lint', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#lint', 'passed']])
    expect(statuses(axle(root, ['run', 'lint', '--json']))).toEqual([['web#lint', 'cached']])
    write(root, { 'eslint.config.js': 'export default [{ rules: {} }]\n' })
    expect(statuses(axle(root, ['run', 'lint', '--json']))).toEqual([['web#lint', 'passed']])
    write(root, { 'packages/web/index.js': 'debugger\n' })
    const broken = axle(root, ['run', 'lint', '--json'])
    expect(broken.status).toBe(1)
    expect(statuses(broken)).toEqual([['web#lint', 'failed']])
}, 120_000)

it('adds lint:eslint through eslint:setup when lint runs another linter', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.eslint]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({ name: 'web', scripts: { lint: 'oxlint' } }),
    })
    const generated = axle(root, [
        'generate',
        'eslint:setup',
        '--set',
        'package=web',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const manifest = JSON.parse(readFileSync(join(root, 'packages/web/package.json'), 'utf8'))
    expect(manifest.scripts).toEqual({ lint: 'oxlint', 'lint:eslint': 'eslint .' })
}, 120_000)
