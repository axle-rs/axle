import { readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, tool } from '../../testing.mts'

const TOOL = `const { mkdirSync, writeFileSync } = require('node:fs')
if (process.argv[2] === 'build') {
    const { dirname } = require('node:path')
    mkdirSync(dirname('storybook-static/index.html'), { recursive: true })
    writeFileSync('storybook-static/index.html', 'built')
    console.log('storybook ran')
} else {
    console.error('unexpected arguments: ' + process.argv.slice(2).join(' '))
    process.exitCode = 1
}
`

it('runs Storybook through Axle and restores the output from the cache', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = repository({
        ...tool('storybook', TOOL),
        'axle.toml': `[plugins.storybook]\nsource = "${plugin}"\n`,
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            devDependencies: { storybook: 'file:../../tools/storybook' },
        }),
        'packages/web/.storybook/main.ts': 'export default {}\n',
        'packages/web/.gitignore': 'storybook-static/\n',
    })
    const first = axle(root, ['run', 'build-storybook', '--json'])
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([['web#build-storybook', 'passed']])
    const output = join(root, 'packages/web/storybook-static/index.html')
    rmSync(output)
    const second = axle(root, ['run', 'build-storybook', '--json'])
    expect(statuses(second)).toEqual([['web#build-storybook', 'cached']])
    expect(readFileSync(output, 'utf8')).toBe('built')
}, 120_000)

it('writes stories beside a component through storybook:story', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.storybook]\nsource = "${plugin}"\n`,
        'packages/ui/package.json': JSON.stringify({ name: '@acme/ui' }),
    })
    const generated = axle(root, [
        'generate',
        'storybook:story',
        'DatePicker',
        '--set',
        'package=@acme/ui',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const story = readFileSync(
        join(root, 'packages/ui/src/components/DatePicker.stories.tsx'),
        'utf8',
    )
    expect(story).toContain("from '@storybook/react-vite'")
    expect(story).toContain("import { DatePicker } from './DatePicker'")
    expect(readFileSync(join(root, 'packages/ui/src/components/DatePicker.tsx'), 'utf8')).toContain(
        'export function DatePicker(',
    )
    writeFileSync(join(root, 'packages/ui/src/components/Card.tsx'), 'export const Card = 1\n')
    const kept = axle(root, [
        'generate',
        'storybook:story',
        'Card',
        '--set',
        'package=@acme/ui',
        '--no-install',
    ])
    expect(kept.stderr).toBe('')
    expect(readFileSync(join(root, 'packages/ui/src/components/Card.tsx'), 'utf8')).toBe(
        'export const Card = 1\n',
    )
}, 120_000)
