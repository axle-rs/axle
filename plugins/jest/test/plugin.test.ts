import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const projects = ['web', 'docs', 'api', 'ui'].map((name) => ({ name, folder: `apps/${name}` }))

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks(projects)
    await axle.stop()
    return found
}

describe('the Jest plugin', () => {
    it('adds test to packages with a Jest config or a jest key in package.json', async () => {
        const root = folder({
            'yarn.lock': '',
            'apps/web/jest.config.ts': 'export default {}',
            'apps/docs/jest.config.json': '{}',
            'apps/api/package.json': JSON.stringify({ jest: { testEnvironment: 'node' } }),
            'apps/ui/package.json': JSON.stringify({ devDependencies: { jest: '30.0.0' } }),
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toContain('**/jest.config.*')
        expect(await axle.tasks(projects)).toEqual(
            ['web', 'docs', 'api'].map((project) => ({
                project,
                name: 'test',
                command: 'yarn jest',
                settings: {
                    outputs: ['coverage/**'],
                    arguments: ['--runTestsByPath', '{testFiles}'],
                    fallbackArguments: [],
                },
            })),
        )
        await axle.stop()
    })

    it.each([
        ['jest', 1],
        ['jest --runInBand', 0],
    ])(
        'takes over a test script only when it runs Jest as the plugin would: %s',
        async (test, count) => {
            const found = await tasks({
                'apps/web/jest.config.cjs': '',
                'apps/web/package.json': JSON.stringify({ scripts: { test } }),
            })
            expect(found).toHaveLength(count)
        },
    )

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'apps/ui/jest.config.js': '' }
        expect((await tasks(files, { test: 'unit' })).map((task) => task.name)).toEqual(['unit'])
        expect(await tasks(files, { test: false })).toEqual([])
    })
})
