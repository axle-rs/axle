import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool, write } from '../../testing.mts'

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
