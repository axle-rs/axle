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
    inputs: ['default', '{root}/biome.json', '{root}/biome.jsonc'],
    outputs: [],
}

describe('the Biome plugin', () => {
    it('adds lint and check to packages with a Biome config', async () => {
        const root = folder({
            'package-lock.json': '',
            'biome.json': '{}',
            'apps/web/biome.json': '{ "root": false, "extends": "//" }',
            'apps/docs/biome.jsonc': '{ "root": false }',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/biome.json')
        expect(axle.initialized.watch).toContain('**/biome.jsonc')
        const found = await axle.tasks(projects)
        expect(found).toEqual(
            ['web', 'docs'].flatMap((project) => [
                {
                    project,
                    name: 'lint',
                    command: 'npx --no -- biome lint .',
                    settings: SETTINGS,
                },
                {
                    project,
                    name: 'check',
                    command: 'npx --no -- biome check .',
                    settings: SETTINGS,
                },
            ]),
        )
        await axle.stop()
    })

    it.each([
        ['biome check', 1],
        ['biome check .', 1],
        ['biome check --write .', 0],
    ])(
        'takes over a check script only when it runs Biome as the plugin would: %s',
        async (check, count) => {
            const found = await tasks({
                'apps/web/biome.json': '{}',
                'apps/web/package.json': JSON.stringify({ scripts: { check } }),
            })
            expect(found.filter((task) => task.name === 'check')).toHaveLength(count)
        },
    )

    it('renames the tasks or leaves them out as its settings say', async () => {
        const files = { 'apps/web/biome.json': '{}' }
        expect(
            (await tasks(files, { lint: 'biome-lint', check: false })).map((task) => task.name),
        ).toEqual(['biome-lint'])
    })
})
