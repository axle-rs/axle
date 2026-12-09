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

describe('the Prettier plugin', () => {
    it('checks and writes every package when the root has a config', async () => {
        const found = await tasks({ '.prettierrc': '{}', 'apps/web/package.json': '{}' })
        expect(found.filter((task) => task.project === 'web')).toEqual([
            {
                project: 'web',
                name: 'format',
                command: 'pnpm exec prettier --write .',
                settings: { cache: false },
            },
            {
                project: 'web',
                name: 'format:check',
                command: 'pnpm exec prettier --check .',
                settings: expect.objectContaining({ outputs: [] }) as unknown,
            },
        ])
        expect(names(found)).toEqual([
            'web#format',
            'web#format:check',
            'docs#format',
            'docs#format:check',
        ])
    })

    it("skips what the root .gitignore and the package's own ignore, such as build output", async () => {
        const found = await tasks({
            '.gitignore': 'dist/\n',
            '.prettierrc': '{}',
            'apps/web/package.json': JSON.stringify({
                scripts: {
                    format: 'prettier --write . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore',
                },
            }),
        })
        expect(found.filter((task) => task.project === 'web')).toEqual([
            {
                project: 'web',
                name: 'format',
                command:
                    'pnpm exec prettier --write . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore',
                settings: { cache: false },
            },
            {
                project: 'web',
                name: 'format:check',
                command:
                    'pnpm exec prettier --check . --ignore-path ../../.gitignore --ignore-path .gitignore --ignore-path .prettierignore',
                settings: expect.objectContaining({
                    inputs: expect.arrayContaining(['{root}/.gitignore']) as unknown,
                }) as unknown,
            },
        ])
    })

    it('gives the tasks only to packages with their own config when the root has none', async () => {
        const found = await tasks({
            'apps/web/package.json': JSON.stringify({ prettier: '@acme/prettier-config' }),
        })
        expect(names(found)).toEqual(['web#format', 'web#format:check'])
    })

    it('leaves out the root package, whose check would cover every package', async () => {
        const axle = await start(plugin, { root: folder({ 'prettier.config.mjs': '' }) })
        expect(await axle.tasks([{ name: 'root', folder: '.' }])).toEqual([])
        await axle.stop()
    })

    it('keeps scripts that run something else and follows its settings', async () => {
        const found = await tasks(
            {
                '.prettierrc.json': '{}',
                'apps/web/package.json': JSON.stringify({
                    scripts: { format: 'prettier --write src' },
                }),
            },
            { check: 'fmt' },
        )
        expect(names(found)).toEqual(['web#fmt', 'docs#format', 'docs#fmt'])
    })
})
