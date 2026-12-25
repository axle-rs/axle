import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'apps/web' }
const docs = { name: 'docs', folder: 'apps/docs' }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder({ 'pnpm-lock.yaml': '', ...files }), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

describe('the Astro plugin', () => {
    it('adds build, dev, preview and typecheck to packages with an Astro config', async () => {
        const found = await tasks({ 'apps/web/astro.config.mjs': 'export default {}' })
        expect(found.map((task) => [task.name, task.command, task.settings])).toEqual([
            ['build', 'pnpm exec astro build', { outputs: ['dist/**'] }],
            ['dev', 'pnpm exec astro dev', { persistent: true, ready: { log: 'Local' } }],
            [
                'preview',
                'pnpm exec astro preview',
                { persistent: true, ready: { log: 'Local' }, dependsOn: ['build'] },
            ],
            ['typecheck', 'pnpm exec astro check', { outputs: [], dependsOn: ['build'] }],
        ])
    })

    it('runs typecheck after the build under the name the settings give it, or alone without one', async () => {
        const files = { 'apps/web/astro.config.mjs': 'export default {}' }
        const settings = async (build: string | false) =>
            (await tasks(files, { build })).find((task) => task.name === 'typecheck')?.settings
        expect(await settings('compile')).toEqual({ outputs: [], dependsOn: ['compile'] })
        expect(await settings(false)).toEqual({ outputs: [] })
    })

    it('reads the output folder from the config', async () => {
        const found = await tasks({
            'apps/web/astro.config.ts': "export default defineConfig({ outDir: './public-site' })",
            'apps/docs/astro.config.ts': 'export default defineConfig({ outDir: resolve("x") })',
        })
        expect(found.filter((task) => task.name === 'build').map((task) => task.settings)).toEqual([
            { outputs: ['public-site/**'] },
            undefined,
        ])
    })
})
