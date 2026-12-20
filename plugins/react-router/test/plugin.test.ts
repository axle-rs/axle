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

const names = (found: { project: string; name: string }[]) =>
    found.map((task) => `${task.project}#${task.name}`)

describe('the React Router plugin', () => {
    it('adds build, dev, start and typecheck to React Router apps', async () => {
        const found = await tasks({ 'apps/web/react-router.config.ts': '' })
        expect(found.map((task) => [task.name, task.command])).toEqual([
            ['build', 'pnpm exec react-router build'],
            ['dev', 'pnpm exec react-router dev'],
            ['start', 'pnpm exec react-router-serve ./build/server/index.js'],
            ['typecheck', 'pnpm exec react-router typegen && pnpm exec tsc'],
        ])
        expect(found[2]?.settings).toEqual({
            persistent: true,
            ready: { log: '[react-router-serve]' },
            dependsOn: ['build'],
        })
    })

    it('keeps an app server of its own', async () => {
        const found = await tasks({
            'apps/web/react-router.config.ts': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { start: 'node server.js', typecheck: 'react-router typegen && tsc' },
            }),
        })
        expect(names(found)).toEqual(['web#build', 'web#dev', 'web#typecheck'])
    })
})
