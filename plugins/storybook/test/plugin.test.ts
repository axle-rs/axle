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

describe('the Storybook plugin', () => {
    it('adds build-storybook and storybook to packages with a .storybook folder', async () => {
        const root = folder({ 'pnpm-lock.yaml': '', 'apps/web/.storybook/main.ts': '' })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/.storybook/main.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build-storybook',
                command: 'pnpm exec storybook build',
                settings: {
                    inputs: ['default', '.storybook/**'],
                    outputs: ['storybook-static/**'],
                },
            },
            {
                project: 'web',
                name: 'storybook',
                command: 'pnpm exec storybook dev',
                settings: { persistent: true, ready: { log: 'Local:' } },
            },
        ])
        await axle.stop()
    })

    it('keeps scripts that run something else', async () => {
        const found = await tasks({
            'apps/web/.storybook/main.js': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { storybook: 'storybook dev -p 7007' },
            }),
        })
        expect(found.map((task) => task.name)).toEqual(['build-storybook'])
    })

    it('takes over the script storybook init writes, keeping its port', async () => {
        const found = await tasks({
            'apps/web/.storybook/main.js': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { storybook: 'storybook dev -p 6006' },
            }),
        })
        expect(found.find((task) => task.name === 'storybook')).toEqual({
            project: 'web',
            name: 'storybook',
            command: 'npx --no -- storybook dev -p 6006',
            settings: { persistent: true, ready: { log: 'Local:' } },
        })
    })

    it('renames tasks and leaves them out as its settings say', async () => {
        const found = await tasks(
            { 'apps/web/.storybook/main.ts': '' },
            { build: 'stories', dev: false },
        )
        expect(found.map((task) => task.name)).toEqual(['stories'])
    })
})
