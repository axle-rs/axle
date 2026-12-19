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

describe('the Stylelint plugin', () => {
    it('lints the CSS of packages with a Stylelint config', async () => {
        const found = await tasks({
            'apps/web/stylelint.config.mjs': '',
            'apps/docs/package.json': JSON.stringify({ stylelint: { extends: 'x' } }),
        })
        expect(names(found)).toEqual(['web#lint:css', 'docs#lint:css'])
        expect(found[0]?.command).toBe('pnpm exec stylelint "**/*.css" --allow-empty-input')
        expect(found[0]?.settings?.outputs).toEqual([])
    })

    it('keeps a script that lints other files', async () => {
        const found = await tasks({
            'apps/web/.stylelintrc.json': '{}',
            'apps/web/package.json': JSON.stringify({
                scripts: { 'lint:css': 'stylelint "**/*.scss"' },
            }),
        })
        expect(found).toEqual([])
    })
})
