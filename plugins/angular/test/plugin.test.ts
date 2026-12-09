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

const workspace = (projects: Record<string, unknown>) => JSON.stringify({ projects })

describe('the Angular plugin', () => {
    it('adds build, dev and test to packages with an angular.json', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/angular.json': workspace({ shop: { architect: { build: {}, test: {} } } }),
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/angular.json')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec ng build',
                settings: { outputs: ['dist/shop/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec ng serve',
                settings: { persistent: true, ready: { log: 'Local:' } },
            },
            {
                project: 'web',
                name: 'test',
                command: 'pnpm exec ng test --watch=false',
                settings: { outputs: ['coverage/**'] },
            },
        ])
        await axle.stop()
    })

    it("skips an angular.json that isn't an Angular workspace, such as a shared config's", async () => {
        expect(
            await tasks({
                'pnpm-lock.yaml': '',
                'apps/web/angular.json': JSON.stringify({ extends: ['./biome.json'] }),
            }),
        ).toEqual([])
    })

    it.each([
        [{ shop: { architect: { build: { options: { outputPath: 'out' } } } } }, ['out/**']],
        [
            { shop: { targets: { build: { options: { outputPath: { base: 'www' } } } } } },
            ['www/**'],
        ],
        [
            {
                shop: { architect: { build: { options: { outputPath: 'dist/app' } } } },
                admin: { architect: { build: { options: { outputPath: '../../dist/admin' } } } },
            },
            ['dist/app/**', '{root}/dist/admin/**'],
        ],
    ])('reads the output folders from %j', async (projects, outputs) => {
        const [build] = await tasks({ 'apps/web/angular.json': workspace(projects) })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it.each([
        ['not JSON', '{'],
        ['no projects', workspace({})],
        [
            'an outputPath that is not a folder',
            workspace({ shop: { architect: { build: { options: { outputPath: 5 } } } } }),
        ],
    ])('leaves the outputs to Axle for %s', async (_, text) => {
        const [build] = await tasks({ 'apps/web/angular.json': text })
        expect(build).toEqual({ project: 'web', name: 'build', command: 'npx --no -- ng build' })
    })

    it('leaves test out when no project has a test target', async () => {
        const found = await tasks({
            'apps/web/angular.json': workspace({ shop: { architect: { build: {} } } }),
        })
        expect(found.map((task) => task.name)).toEqual(['build', 'dev'])
    })

    it('renames tasks and leaves them out as its settings say', async () => {
        const found = await tasks(
            { 'apps/web/angular.json': workspace({ shop: { architect: { test: {} } } }) },
            { dev: 'start', test: false },
        )
        expect(found.map((task) => task.name)).toEqual(['build', 'start'])
    })
})
