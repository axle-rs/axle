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

describe('the ESLint plugin', () => {
    it('adds lint to packages with a flat config, reading the root config too', async () => {
        const root = folder({
            'package-lock.json': '',
            'eslint.config.js': 'export default []',
            'apps/web/eslint.config.mjs': "export { default } from '../../eslint.config.js'",
            'apps/docs/.eslintrc.json': '{}',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toContain('**/eslint.config.*')
        expect(await axle.tasks(projects)).toEqual([
            {
                project: 'web',
                name: 'lint',
                command: 'npx --no -- eslint .',
                settings: { inputs: ['default', '{root}/eslint.config.*'], outputs: [] },
            },
        ])
        await axle.stop()
    })

    it.each([
        ['eslint', 1],
        ['eslint .', 1],
        ['eslint . --fix', 0],
    ])(
        'takes over a lint script only when it runs ESLint as the plugin would: %s',
        async (lint, count) => {
            const found = await tasks({
                'apps/web/eslint.config.ts': '',
                'apps/web/package.json': JSON.stringify({ scripts: { lint } }),
            })
            expect(found).toHaveLength(count)
        },
    )

    it('adds lint:eslint beside a lint script that runs another linter', async () => {
        const found = await tasks({
            'apps/web/eslint.config.mjs': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { lint: 'oxlint', 'lint:eslint': 'eslint .' },
            }),
            'apps/docs/eslint.config.mjs': '',
            'apps/docs/package.json': JSON.stringify({
                scripts: { lint: 'oxlint && eslint .' },
            }),
        })
        expect(found.map((task) => [task.project, task.name])).toEqual([['web', 'lint:eslint']])
    })

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'apps/docs/eslint.config.cjs': '' }
        expect((await tasks(files, { lint: 'eslint' })).map((task) => task.name)).toEqual([
            'eslint',
        ])
        expect(await tasks(files, { lint: false })).toEqual([])
    })
})
