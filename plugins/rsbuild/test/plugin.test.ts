import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'apps/web' }
const docs = { name: 'docs', folder: 'apps/docs' }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

const READY = { persistent: true, ready: { log: 'Local' } }

describe('the Rsbuild plugin', () => {
    it('adds build, dev and preview to packages with an Rsbuild config', async () => {
        const root = folder({
            'bun.lock': '',
            'apps/web/rsbuild.config.ts': 'export default defineConfig({ plugins: [] })',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/rsbuild.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'bunx rsbuild build',
                settings: { outputs: ['dist/**'] },
            },
            { project: 'web', name: 'dev', command: 'bunx rsbuild dev', settings: READY },
            {
                project: 'web',
                name: 'preview',
                command: 'bunx rsbuild preview',
                settings: { ...READY, dependsOn: ['build'] },
            },
        ])
        await axle.stop()
    })

    it.each([
        ["output: { distPath: { root: 'build' } }", ['build/**']],
        ["output: { distPath: { root: 'build', js: 'static/js' } }", ['build/**']],
        ["output: { distPath: { js: 'static/js' } }", undefined],
        ["root: 'site'", undefined],
        ['output: { distPath: { root: here } }', undefined],
    ])('reads the output folder from %s', async (config, outputs) => {
        const [build] = await tasks({
            'apps/web/rsbuild.config.mjs': `export default { ${config} }`,
        })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it('takes over rsbuild as dev, and renames or leaves out tasks as its settings say', async () => {
        const found = await tasks(
            {
                'apps/web/rsbuild.config.js': '',
                'apps/web/package.json': JSON.stringify({ scripts: { dev: 'rsbuild' } }),
            },
            { build: false, preview: 'serve' },
        )
        expect(found.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['dev', undefined],
            ['serve', undefined],
        ])
    })
})
