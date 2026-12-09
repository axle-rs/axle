import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const projects = [
    { name: 'web', folder: 'apps/web' },
    { name: 'docs', folder: 'apps/docs' },
]

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks(projects)
    await axle.stop()
    return found
}

describe('the Playwright plugin', () => {
    it('adds e2e, not cached, to packages with a Playwright config', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/playwright.config.ts': "export default defineConfig({ reporter: 'html' })",
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toContain('**/playwright.config.*')
        expect(await axle.tasks(projects)).toEqual([
            {
                project: 'web',
                name: 'e2e',
                command: 'pnpm exec playwright test',
                settings: {
                    cache: false,
                    passThroughEnv: ['PLAYWRIGHT_*'],
                    outputs: ['playwright-report/**', 'test-results/**'],
                },
            },
        ])
        await axle.stop()
    })

    it('reads the report and results folders from the config', async () => {
        const [e2e] = await tasks({
            'apps/docs/playwright.config.mjs': `export default defineConfig({
                outputDir: 'out/results',
                reporter: [['html', { outputFolder: '../../reports/docs' }]],
            })`,
        })
        expect(e2e?.settings?.outputs).toEqual(['{root}/reports/docs/**', 'out/results/**'])
    })

    it('leaves the outputs to Axle when it cannot read a folder', async () => {
        const [e2e] = await tasks({
            'apps/web/playwright.config.ts': 'export default { outputDir: join(here, "out") }',
        })
        expect(e2e?.settings).toEqual({ cache: false, passThroughEnv: ['PLAYWRIGHT_*'] })
    })

    it('caches, renames or leaves out the task as its settings say', async () => {
        const files = { 'apps/web/playwright.config.ts': '' }
        const [cached] = await tasks(files, { cache: true, e2e: 'test:e2e' })
        expect([cached?.name, cached?.settings?.cache]).toEqual(['test:e2e', true])
        expect(await tasks(files, { e2e: false })).toEqual([])
        await expect(tasks(files, { cache: 'yes' })).rejects.toThrow(
            'the setting cache has to be true or false, not "yes"',
        )
    })

    it('keeps an e2e script that runs something else', async () => {
        const found = await tasks({
            'apps/web/playwright.config.ts': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { e2e: 'playwright test --project chromium' },
            }),
        })
        expect(found).toEqual([])
    })
})
