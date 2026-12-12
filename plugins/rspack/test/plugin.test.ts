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

describe('the Rspack plugin', () => {
    it('adds build, and dev when the config has a dev server', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/rspack.config.mjs': 'export default { devServer: {} }',
            'apps/docs/rspack.config.ts': "export default { output: { path: 'site' } }",
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/rspack.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec rspack build',
                settings: { outputs: ['dist/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec rspack serve',
                settings: { persistent: true, ready: { log: 'compiled' } },
            },
            {
                project: 'docs',
                name: 'build',
                command: 'pnpm exec rspack build',
                settings: { outputs: ['site/**'] },
            },
        ])
        await axle.stop()
    })

    it('keeps scripts that run something else and leaves tasks out as its settings say', async () => {
        const found = await tasks(
            {
                'apps/web/rspack.config.js': 'module.exports = { devServer: {} }',
                'apps/web/package.json': JSON.stringify({ scripts: { dev: 'rspack serve --hot' } }),
            },
            { build: false },
        )
        expect(found).toEqual([])
    })
})
