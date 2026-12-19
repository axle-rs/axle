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

describe('the TypeScript plugin', () => {
    it('adds typecheck to packages with a tsconfig.json', async () => {
        const root = folder({ 'pnpm-lock.yaml': '', 'apps/web/tsconfig.json': '{}' })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/tsconfig.json')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'typecheck',
                command: 'pnpm exec tsc --noEmit',
                settings: { inputs: ['default', '{root}/tsconfig*.json'], outputs: [] },
            },
        ])
        await axle.stop()
    })

    it('checks every referenced project of a tsconfig that only lists references', async () => {
        const found = await tasks({
            'pnpm-lock.yaml': '',
            'apps/web/tsconfig.json': JSON.stringify({
                files: [],
                references: [{ path: './tsconfig.app.json' }],
            }),
        })
        expect(found.map((task) => task.command)).toEqual(['pnpm exec tsc -b --noEmit'])
    })

    it('keeps a typecheck script that runs something else', async () => {
        const found = await tasks({
            'apps/web/tsconfig.json': '{}',
            'apps/web/package.json': JSON.stringify({ scripts: { typecheck: 'vue-tsc' } }),
            'apps/docs/tsconfig.json': '{}',
            'apps/docs/package.json': JSON.stringify({
                scripts: { typecheck: 'tsc -p . --noEmit' },
            }),
        })
        expect(found.map((task) => task.project)).toEqual(['docs'])
    })

    it('leaves out packages that check their types with their framework tool', async () => {
        const found = await tasks({
            'apps/web/tsconfig.json': '{}',
            'apps/web/package.json': JSON.stringify({
                scripts: { check: 'svelte-kit sync && svelte-check --tsconfig ./tsconfig.json' },
            }),
            'apps/docs/tsconfig.json': '{}',
            'apps/docs/package.json': JSON.stringify({ scripts: { check: 'astro check' } }),
        })
        expect(found).toEqual([])
    })

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'apps/web/tsconfig.json': '{}' }
        expect((await tasks(files, { typecheck: 'types' })).map((task) => task.name)).toEqual([
            'types',
        ])
        expect(await tasks(files, { typecheck: false })).toEqual([])
        await expect(tasks(files, { typecheck: '' })).rejects.toThrow(
            'the setting typecheck has to be a task name or false, not ""',
        )
    })

    it('takes over a build script that runs tsc and caches its outDir', async () => {
        const found = await tasks({
            'apps/web/tsconfig.json': '{ "compilerOptions": { "outDir": "lib" } }',
            'apps/web/package.json': JSON.stringify({ scripts: { build: 'tsc -p .' } }),
            'apps/docs/tsconfig.json': '{ "extends": "../../tsconfig.base.json" }',
            'apps/docs/package.json': JSON.stringify({ scripts: { build: 'tsc' } }),
        })
        expect(found.filter((task) => task.name === 'build')).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'npx --no -- tsc',
                settings: {
                    inputs: ['default', '{root}/tsconfig*.json'],
                    outputs: ['lib/**', '*.tsbuildinfo'],
                },
            },
        ])
    })

    it('builds with tsconfig.build.json when the script does', async () => {
        const found = await tasks({
            'apps/web/tsconfig.json': '{ "compilerOptions": { "outDir": "dist" } }',
            'apps/web/tsconfig.build.json': '{ "extends": "./tsconfig.json" }',
            'apps/web/package.json': JSON.stringify({
                scripts: { build: 'tsc -p tsconfig.build.json' },
            }),
        })
        expect(found.find((task) => task.name === 'build')).toEqual({
            project: 'web',
            name: 'build',
            command: 'npx --no -- tsc -p tsconfig.build.json',
            settings: {
                inputs: ['default', '{root}/tsconfig*.json'],
                outputs: ['dist/**', '*.tsbuildinfo'],
            },
        })
    })

    it('adds no build to a package whose build script runs something else', async () => {
        const found = await tasks({
            'apps/web/tsconfig.json': '{ "compilerOptions": { "outDir": "dist" } }',
            'apps/web/package.json': JSON.stringify({ scripts: { build: 'tsc && vite build' } }),
        })
        expect(found.map((task) => task.name)).toEqual(['typecheck'])
    })
})
