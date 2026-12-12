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

describe('the webpack plugin', () => {
    it('adds build, and dev when the config has a dev server', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/webpack.config.js': 'module.exports = { devServer: { port: 8080 } }',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/webpack.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec webpack build',
                settings: { outputs: ['dist/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec webpack serve',
                settings: { persistent: true, ready: { log: 'compiled' } },
            },
        ])
        await axle.stop()
    })

    it.each([
        ["module.exports = { output: { path: 'build' } }", ['build/**']],
        ["module.exports = { output: { path: path.resolve(__dirname, 'out') } }", ['out/**']],
        ["export default { output: { path: resolve(import.meta.dirname, 'out') } }", ['out/**']],
        ['module.exports = { output: { path: somewhere } }', undefined],
    ])('reads the output folder from %s', async (config, outputs) => {
        const [build] = await tasks({ 'apps/web/webpack.config.js': config })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it('takes over a script that only runs webpack and renames tasks as its settings say', async () => {
        const found = await tasks(
            {
                'apps/web/webpack.config.js': '',
                'apps/web/package.json': JSON.stringify({ scripts: { build: 'webpack' } }),
            },
            { build: 'bundle' },
        )
        expect(found.map((task) => task.name)).toEqual(['bundle'])
    })
})
