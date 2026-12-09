import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, write } from '../../testing.mts'

const CONFIG = `import { mkdirSync, writeFileSync } from 'node:fs'
const options = { entryPoints: ['src/index.js'], outdir: 'lib' }
mkdirSync(options.outdir, { recursive: true })
writeFileSync('lib/index.js', 'built')
console.log('esbuild ran')
`

it('runs an esbuild config through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        'axle.toml': `[plugins.esbuild]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({ name: 'web' }),
        'packages/web/esbuild.config.mjs': CONFIG,
        'packages/web/src/index.js': 'export {}\n',
        'packages/web/.gitignore': 'lib/\n',
    })
    const first = axle(root, ['run', 'build', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build', 'passed']])
    const output = join(root, 'packages/web/lib/index.js')
    rmSync(output)
    expect(statuses(axle(root, ['run', 'build', '--json']))).toEqual([['web#build', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
    write(root, { 'packages/web/src/index.js': 'export const one = 1\n' })
    expect(statuses(axle(root, ['run', 'build', '--json']))).toEqual([['web#build', 'passed']])
}, 120_000)
