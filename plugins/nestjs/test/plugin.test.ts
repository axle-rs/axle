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

describe('the NestJS plugin', () => {
    it('adds build, dev and start to packages with a Nest CLI config', async () => {
        const found = await tasks({ 'apps/web/nest-cli.json': '{}' })
        const ready = { persistent: true, ready: { log: 'successfully started' } }
        expect(found).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec nest build',
                settings: { outputs: ['dist/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec nest start --watch',
                settings: ready,
            },
            { project: 'web', name: 'start', command: 'pnpm exec nest start', settings: ready },
        ])
    })

    it('renames tasks and leaves them out as its settings say', async () => {
        const found = await tasks(
            { 'apps/web/nest-cli.json': '{}' },
            { dev: 'serve', start: false },
        )
        expect(names(found)).toEqual(['web#build', 'web#serve'])
    })
})
