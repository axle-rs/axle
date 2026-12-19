import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const projects = [
    { name: 'web', folder: 'apps/web' },
    { name: 'docs', folder: 'apps/docs' },
    { name: 'api', folder: 'apps/api' },
]

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks(projects)
    await axle.stop()
    return found
}

const SETTINGS = {
    inputs: ['default', '{root}/.oxlintrc.json', '{root}/oxlint.config.*'],
    outputs: [],
}

describe('the Oxlint plugin', () => {
    it('adds lint to packages with an Oxlint config, reading the root config too', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            '.oxlintrc.json': '{}',
            'apps/web/.oxlintrc.json': '{ "extends": ["../../.oxlintrc.json"] }',
            'apps/docs/oxlint.config.ts': 'export default {}',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/.oxlintrc.json')
        expect(axle.initialized.watch).toContain('**/oxlint.config.*')
        expect(await axle.tasks(projects)).toEqual([
            { project: 'web', name: 'lint', command: 'pnpm exec oxlint', settings: SETTINGS },
            { project: 'docs', name: 'lint', command: 'pnpm exec oxlint', settings: SETTINGS },
        ])
        await axle.stop()
    })

    it.each([
        ['oxlint', 1],
        ['oxlint .', 1],
        ['oxlint --fix', 0],
    ])(
        'takes over a lint script only when it runs Oxlint as the plugin would: %s',
        async (lint, count) => {
            const found = await tasks({
                'apps/web/.oxlintrc.json': '{}',
                'apps/web/package.json': JSON.stringify({ scripts: { lint } }),
            })
            expect(found).toHaveLength(count)
        },
    )

    it('adds lint:oxlint beside a lint script that runs another linter', async () => {
        const found = await tasks({
            'apps/web/.oxlintrc.json': '{}',
            'apps/web/package.json': JSON.stringify({
                scripts: { lint: 'eslint .', 'lint:oxlint': 'oxlint' },
            }),
        })
        expect(found.map((task) => task.name)).toEqual(['lint:oxlint'])
    })

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'apps/web/.oxlintrc.json': '{}' }
        expect((await tasks(files, { lint: 'oxlint' })).map((task) => task.name)).toEqual([
            'oxlint',
        ])
        expect(await tasks(files, { lint: false })).toEqual([])
    })
})
