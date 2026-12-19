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

describe('the tsdown plugin', () => {
    it('builds libraries with a tsdown or tsup config', async () => {
        const found = await tasks({
            'apps/web/tsdown.config.ts': "export default { outDir: 'lib' }",
            'apps/docs/tsup.config.ts': 'export default {}',
        })
        expect(found.filter((task) => task.name === 'build')).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec tsdown',
                settings: { outputs: ['lib/**'] },
            },
            {
                project: 'docs',
                name: 'build',
                command: 'pnpm exec tsup',
                settings: { outputs: ['dist/**'] },
            },
        ])
    })

    it('prefers tsdown when a package has both configs', async () => {
        const found = await tasks({
            'apps/web/tsdown.config.ts': '',
            'apps/web/tsup.config.ts': '',
        })
        expect(found.map((task) => task.command)).toEqual([
            'pnpm exec tsdown',
            'pnpm exec tsdown --watch',
        ])
    })

    it('watches with a dev task that is ready after each build', async () => {
        const found = await tasks({
            'apps/web/tsdown.config.ts': '',
            'apps/docs/tsup.config.ts': '',
        })
        expect(found.filter((task) => task.name === 'dev')).toEqual([
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec tsdown --watch',
                settings: { persistent: true, ready: { log: 'Rebuilt in' } },
            },
            {
                project: 'docs',
                name: 'dev',
                command: 'pnpm exec tsup --watch',
                settings: { persistent: true, ready: { log: 'Build success in' } },
            },
        ])
    })
})
