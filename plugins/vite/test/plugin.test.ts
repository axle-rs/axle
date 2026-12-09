import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'apps/web' }
const docs = { name: 'docs', folder: 'apps/docs' }
const ready = { persistent: true, ready: { log: 'Local' } }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

describe('the Vite plugin', () => {
    it('adds build, dev and preview to packages with a Vite config', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/vite.config.ts': 'export default {}',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toContain('**/vite.config.*')
        expect(axle.initialized.watch).toContain('**/package.json')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec vite build',
                settings: { outputs: ['dist/**'] },
            },
            { project: 'web', name: 'dev', command: 'pnpm exec vite', settings: ready },
            {
                project: 'web',
                name: 'preview',
                command: 'pnpm exec vite preview',
                settings: { ...ready, dependsOn: ['build'] },
            },
        ])
        await axle.stop()
    })

    it.each([
        ["export default { build: { outDir: 'build' } }", ['build/**']],
        ["export default { root: 'src', build: { outDir: '../out' } }", ['out/**']],
        ["export default { build: { outDir: '../../dist/web' } }", ['{root}/dist/web/**']],
        ["export default { root: 'site' }", ['site/dist/**']],
    ])('reads the output folder from %s', async (config, outputs) => {
        const [build] = await tasks({ 'apps/web/vite.config.mjs': config })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it.each([
        "export default { build: { outDir: resolve(here, 'out') } }",
        'export default { build: { outDir: process.env.OUT } }',
        "export default { root: here, build: { outDir: 'out' } }",
        "export default { build: { outDir: '/tmp/web' } }",
    ])('leaves the outputs to Axle when it cannot read the output folder of %s', async (config) => {
        const [build] = await tasks({ 'apps/web/vite.config.js': config })
        expect(build).toEqual({ project: 'web', name: 'build', command: 'npx --no -- vite build' })
    })

    it('keeps scripts that run something else and takes over those that run Vite', async () => {
        const found = await tasks({
            'apps/web/vite.config.ts': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { build: 'tsc && vite build', dev: 'vite dev', preview: 'vite preview' },
            }),
        })
        expect(found.map((task) => task.name)).toEqual(['dev', 'preview'])
    })

    it('renames tasks and leaves them out as its settings say', async () => {
        const found = await tasks(
            { 'apps/web/vite.config.ts': '' },
            { build: 'bundle', dev: false, preview: 'serve' },
        )
        expect(found.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['bundle', undefined],
            ['serve', ['bundle']],
        ])
        const unbuilt = await tasks({ 'apps/web/vite.config.ts': '' }, { build: false })
        expect(unbuilt.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['dev', undefined],
            ['preview', undefined],
        ])
    })

    it('refuses settings it cannot use', async () => {
        await expect(tasks({}, { dev: 5 })).rejects.toThrow(
            'the setting dev has to be a task name or false, not 5',
        )
    })

    it('leaves SvelteKit and React Router apps to their own plugins', async () => {
        const found = await tasks({
            'apps/web/vite.config.ts': '',
            'apps/web/svelte.config.js': '',
            'apps/web/package.json': JSON.stringify({
                devDependencies: { '@sveltejs/kit': '^2.0.0' },
            }),
            'apps/docs/vite.config.ts': '',
            'apps/docs/react-router.config.ts': '',
        })
        expect(found).toEqual([])
    })

    it('still serves a Svelte app that is not a SvelteKit app', async () => {
        const found = await tasks({
            'apps/web/vite.config.ts': '',
            'apps/web/svelte.config.js': '',
        })
        expect(found.map((task) => task.name)).toEqual(['build', 'dev', 'preview'])
    })

    it('only builds a library, which has nothing to serve', async () => {
        const found = await tasks({
            'pnpm-lock.yaml': '',
            'apps/web/vite.config.ts':
                "export default { build: { lib: { entry: 'src/index.ts', formats: ['es'] } } }",
        })
        expect(found).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec vite build',
                settings: { outputs: ['dist/**'] },
            },
        ])
    })
})
