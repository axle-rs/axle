import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'packages/web' }
const docs = { name: 'docs', folder: 'packages/docs' }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

describe('the Rollup plugin', () => {
    it('adds build to packages with a Rollup config', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'packages/web/rollup.config.mjs': "export default { output: { dir: 'lib' } }",
            'packages/docs/rollup.config.ts': '',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/rollup.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec rollup --config',
                settings: { outputs: ['lib/**'] },
            },
        ])
        await axle.stop()
    })

    it.each([
        ["export default { output: { file: 'dist/index.js' } }", ['dist/index.js']],
        [
            "export default [{ output: { dir: 'esm' } }, { output: { file: 'cjs/index.cjs' } }]",
            ['esm/**', 'cjs/index.cjs'],
        ],
        ["export default [{ output: { dir: 'esm' } }, { output: { dir: 'cjs' } }]", undefined],
        ['export default { output: { dir: here } }', undefined],
        ['export default { input: "src/index.js" }', undefined],
    ])('reads the outputs from %s', async (config, outputs) => {
        const [build] = await tasks({ 'packages/web/rollup.config.js': config })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it('takes over rollup -c and renames the task as its settings say', async () => {
        const found = await tasks(
            {
                'packages/web/rollup.config.js': '',
                'packages/web/package.json': JSON.stringify({ scripts: { build: 'rollup -c' } }),
            },
            { build: 'bundle' },
        )
        expect(found.map((task) => task.name)).toEqual(['bundle'])
    })
})
