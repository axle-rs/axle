import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import plugin from '../src/plugin.ts'

const repository = (files: Record<string, string>) => {
    const root = mkdtempSync(join(tmpdir(), 'axle-plugin-'))
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
    return root
}

describe('the plugin', () => {
    it('finds a project in each folder with a Makefile and a task for each target', async () => {
        const root = repository({
            'apps/web/Makefile': 'lint:\n\techo lint\n',
            'tools/docs/Makefile': 'build:\n\techo build\n',
        })
        const web = { name: 'web', folder: 'apps/web' }
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['discover', 'tasks'])
        const { projects: found } = await axle.discover([web])
        expect(found).toEqual([{ name: 'docs', folder: 'tools/docs' }])
        expect(await axle.tasks([web, ...found])).toEqual([
            { project: 'web', name: 'lint', command: 'make lint' },
            { project: 'docs', name: 'build', command: 'make build' },
        ])
        await axle.stop()
    })
})
