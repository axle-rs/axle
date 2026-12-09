import type { DescribedProject } from '@axle-rs/plugin'
import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'apps/web' }
const docs = { name: 'docs', folder: 'apps/docs' }
const ready = { persistent: true, ready: { log: 'Ready' } }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

describe('the Next.js plugin', () => {
    it('adds build, dev and start to packages with a Next.js config', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/web/next.config.ts': 'export default {}',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/next.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec next build',
                settings: { outputs: ['.next/**', '!.next/cache/**'] },
            },
            { project: 'web', name: 'dev', command: 'pnpm exec next dev', settings: ready },
            {
                project: 'web',
                name: 'start',
                command: 'pnpm exec next start',
                settings: { ...ready, dependsOn: ['build'] },
            },
        ])
        await axle.stop()
    })

    it('reads distDir from the config, and leaves the outputs to Axle when it cannot', async () => {
        const [built] = await tasks({
            'apps/web/next.config.mjs': "export default { distDir: 'out' }",
        })
        expect(built?.settings?.outputs).toEqual(['out/**', '!out/cache/**'])
        const [unread] = await tasks({
            'apps/web/next.config.js': 'module.exports = { distDir: process.env.DIST }',
        })
        expect(unread?.settings).toBeUndefined()
    })

    it('keeps scripts that run something else and renames tasks as its settings say', async () => {
        const found = await tasks(
            {
                'apps/web/next.config.js': '',
                'apps/web/package.json': JSON.stringify({
                    scripts: { build: 'prisma generate && next build', dev: 'next dev' },
                }),
            },
            { start: 'serve' },
        )
        expect(found.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['dev', undefined],
            ['serve', ['build']],
        ])
        const unbuilt = await tasks({ 'apps/web/next.config.js': '' }, { build: false })
        expect(unbuilt.map((task) => [task.name, task.settings?.dependsOn])).toEqual([
            ['dev', undefined],
            ['start', undefined],
        ])
    })
})

const described = (name: string, at: string): DescribedProject => ({
    name,
    folder: at,
    kind: 'package',
    tags: [],
    dependencies: [],
})

describe('upgrading to Next.js 16', () => {
    it('raises next and eslint-config-next, and replaces next lint in scripts', async () => {
        const root = folder({
            'apps/web/package.json': `${JSON.stringify(
                {
                    name: 'web',
                    scripts: { lint: 'next lint --fix', build: 'next build' },
                    dependencies: { next: '^15.3.0' },
                    devDependencies: { 'eslint-config-next': '15.3.0', eslint: '^9.0.0' },
                },
                null,
                2,
            )}\n`,
            'apps/docs/package.json': JSON.stringify({
                name: 'docs',
                dependencies: { next: '^16.1.0' },
            }),
            'packages/ui/package.json': JSON.stringify({ name: 'ui' }),
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toContain('upgrade')
        const { files, changes } = await axle.upgrade([
            described('web', 'apps/web'),
            described('docs', 'apps/docs'),
            described('ui', 'packages/ui'),
        ])
        await axle.stop()
        expect(files.map((file) => file.path)).toEqual(['apps/web/package.json'])
        expect(JSON.parse(files[0]?.contents ?? '')).toEqual({
            name: 'web',
            scripts: { lint: 'eslint . --fix', build: 'next build' },
            dependencies: { next: '^16.0.0' },
            devDependencies: { 'eslint-config-next': '^16.0.0', eslint: '^9.0.0' },
        })
        expect(changes).toEqual([
            'web: next ^15.3.0 is now ^16.0.0',
            'web: the lint script runs eslint . instead of next lint, which Next.js 16 removed',
        ])
    })

    it('says to add ESLint when a lint script needs it', async () => {
        const root = folder({
            'package.json': JSON.stringify({
                name: 'site',
                scripts: { lint: 'next lint' },
                devDependencies: { next: '14.2.0' },
            }),
        })
        const axle = await start(plugin, { root })
        const { changes } = await axle.upgrade([described('site', '')])
        await axle.stop()
        expect(changes[1]).toMatch(/; add eslint to devDependencies$/)
    })
})
