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

describe('the Vitest plugin', () => {
    it('adds test to packages with a Vitest config or Vitest set up in the Vite config', async () => {
        const root = folder({
            'bun.lock': '',
            'apps/web/vitest.config.ts': 'export default {}',
            'apps/docs/vite.config.ts': "export default { test: { environment: 'jsdom' } }",
            'apps/api/vite.config.ts': "export default { build: { outDir: 'out' } }",
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toEqual(
            expect.arrayContaining(['**/vitest.config.*', '**/vite.config.*']),
        )
        expect(await axle.tasks(projects)).toEqual(
            ['web', 'docs'].map((project) => ({
                project,
                name: 'test',
                command: 'bunx vitest run',
                settings: { outputs: ['coverage/**'], arguments: ['{testFiles}'] },
            })),
        )
        await axle.stop()
    })

    it.each([
        ['vitest', 1],
        ['vitest run', 1],
        ['vitest run --coverage', 0],
    ])(
        'takes over a test script only when it runs Vitest as the plugin would: %s',
        async (test, count) => {
            const found = await tasks({
                'apps/web/vitest.config.mts': '',
                'apps/web/package.json': JSON.stringify({ scripts: { test } }),
            })
            expect(found).toHaveLength(count)
        },
    )

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'apps/ui/vitest.config.js': '' }
        expect((await tasks(files, { test: 'unit' })).map((task) => task.name)).toEqual(['unit'])
        expect(await tasks(files, { test: false })).toEqual([])
        await expect(tasks(files, { test: ['unit'] })).rejects.toThrow(
            'the setting test has to be a task name or false',
        )
    })
})
