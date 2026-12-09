import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv.slice(2).join(' ') === "generate") {
    const { dirname } = require('node:path')
    mkdirSync(dirname("generated/client/index.js"), { recursive: true })
    writeFileSync("generated/client/index.js", 'built')
    console.log('prisma ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Prisma through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('prisma', TOOL),
        'axle.toml': `[plugins.prisma]
source = "${plugin}"
`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { prisma: 'file:../../tools/prisma' },
        }),
        'packages/web/prisma/schema.prisma':
            'generator client {\n  provider = "prisma-client"\n  output   = "../generated/client"\n}\n',
        'packages/web/.gitignore': 'generated/\n',
    })
    const first = axle(root, ['run', 'generate', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#generate', 'passed']])
    const output = join(root, 'packages/web/generated/client/index.js')
    rmSync(output)
    const second = axle(root, ['run', 'generate', '--json'])
    expect(statuses(second)).toEqual([['web#generate', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)
