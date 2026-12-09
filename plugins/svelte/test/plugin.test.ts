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

const kit = JSON.stringify({ devDependencies: { '@sveltejs/kit': '^2.0.0' } })

describe('the Svelte plugin', () => {
    it('adds build, dev, preview and typecheck to SvelteKit apps', async () => {
        const found = await tasks({ 'apps/web/svelte.config.js': '', 'apps/web/package.json': kit })
        expect(found).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec vite build',
                settings: { outputs: ['.svelte-kit/output/**', 'build/**'] },
            },
            {
                project: 'web',
                name: 'dev',
                command: 'pnpm exec vite dev',
                settings: { persistent: true, ready: { log: 'Local' } },
            },
            {
                project: 'web',
                name: 'preview',
                command: 'pnpm exec vite preview',
                settings: { persistent: true, ready: { log: 'Local' }, dependsOn: ['build'] },
            },
            {
                project: 'web',
                name: 'typecheck',
                command:
                    'pnpm exec svelte-kit sync && pnpm exec svelte-check --tsconfig ./tsconfig.json',
                settings: { outputs: [] },
            },
        ])
    })

    it('finds SvelteKit 3 apps, which keep their settings in vite.config', async () => {
        const found = await tasks({ 'apps/web/vite.config.ts': '', 'apps/web/package.json': kit })
        expect(names(found)).toEqual(['web#build', 'web#dev', 'web#preview', 'web#typecheck'])
    })

    it('takes over a typecheck script that runs the same steps', async () => {
        const found = await tasks({
            'apps/web/svelte.config.js': '',
            'apps/web/package.json': JSON.stringify({
                devDependencies: { '@sveltejs/kit': '^2.0.0' },
                scripts: {
                    typecheck: 'svelte-kit sync && svelte-check --tsconfig ./tsconfig.json',
                    build: 'vite build && node scripts/sitemap.js',
                },
            }),
        })
        expect(names(found)).toEqual(['web#dev', 'web#preview', 'web#typecheck'])
    })

    it('leaves out Svelte packages that are not SvelteKit apps', async () => {
        expect(await tasks({ 'apps/web/svelte.config.js': '' })).toEqual([])
    })
})
