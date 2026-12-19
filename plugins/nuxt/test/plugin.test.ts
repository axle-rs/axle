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

describe('the Nuxt plugin', () => {
    it('adds build, dev and preview to packages with a Nuxt config', async () => {
        const root = folder({ 'pnpm-lock.yaml': '', 'apps/web/nuxt.config.ts': '' })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/nuxt.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec nuxt build',
                settings: { outputs: ['.output/**', '.nuxt/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec nuxt dev',
                settings: { persistent: true, ready: { log: 'Ready in' } },
            },
            {
                project: 'web',
                name: 'preview',
                command: 'pnpm exec nuxt preview',
                settings: { persistent: true, dependsOn: ['build'] },
            },
        ])
        await axle.stop()
    })

    it('takes over nuxi scripts and keeps those that run something else', async () => {
        const found = await tasks({
            'apps/web/nuxt.config.ts': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { build: 'nuxi build', dev: 'nuxi dev --tunnel' },
            }),
        })
        expect(found.map((task) => task.name)).toEqual(['build', 'preview'])
    })

    it('renames tasks and leaves them out as its settings say', async () => {
        const found = await tasks(
            { 'apps/web/nuxt.config.ts': '' },
            { build: false, preview: 'serve' },
        )
        expect(found.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['dev', undefined],
            ['serve', undefined],
        ])
    })
})
