import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'apps/web' }
const docs = { name: 'docs', folder: 'apps/docs' }
const settings = {
    cache: false,
    passThroughEnv: ['CYPRESS_*'],
    outputs: ['cypress/screenshots/**', 'cypress/videos/**'],
}

const tasks = async (files: Record<string, string>, chosen = {}) => {
    const axle = await start(plugin, { root: folder(files), settings: chosen })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

describe('the Cypress plugin', () => {
    const open = { interactive: true, cache: false }

    it('adds e2e, e2e:open and component for the sections the config has', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/cypress.config.ts': 'export default defineConfig({ e2e: {}, component: {} })',
            'apps/docs/cypress.config.js': 'module.exports = { e2e: { baseUrl } }',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/cypress.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            { project: 'web', name: 'e2e', command: 'pnpm exec cypress run', settings },
            { project: 'web', name: 'e2e:open', command: 'pnpm exec cypress open', settings: open },
            {
                project: 'web',
                name: 'component',
                command: 'pnpm exec cypress run --component',
                settings,
            },
            { project: 'docs', name: 'e2e', command: 'pnpm exec cypress run', settings },
            {
                project: 'docs',
                name: 'e2e:open',
                command: 'pnpm exec cypress open',
                settings: open,
            },
        ])
        await axle.stop()
    })

    it('caches the tests when its settings say so, and renames tasks', async () => {
        const found = await tasks(
            { 'apps/web/cypress.config.ts': 'export default { component: {} }' },
            { cache: true, component: 'ct' },
        )
        expect(found.map((task) => [task.name, task.settings?.cache])).toEqual([['ct', true]])
    })

    it('refuses settings it cannot use', async () => {
        await expect(tasks({}, { cache: 'yes' })).rejects.toThrow(
            'the setting cache has to be true or false, not "yes"',
        )
    })
})
