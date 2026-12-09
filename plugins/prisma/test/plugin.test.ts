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

describe('the Prisma plugin', () => {
    it('generates the client where the schema says', async () => {
        const found = await tasks({
            'apps/web/prisma/schema.prisma':
                'generator client {\n  provider = "prisma-client"\n  output = "../src/generated"\n}\n',
            'apps/docs/schema.prisma': 'generator client {\n  provider = "prisma-client-js"\n}\n',
        })
        expect(found).toEqual([
            {
                project: 'web',
                name: 'generate',
                command: 'pnpm exec prisma generate',
                settings: { outputs: ['src/generated/**'] },
            },
            {
                project: 'docs',
                name: 'generate',
                command: 'pnpm exec prisma generate',
                settings: { outputs: ['node_modules/.prisma/client/**'] },
            },
        ])
    })

    it('reads a schema folder and the schema package.json names', async () => {
        const found = await tasks({
            'apps/web/prisma/schema/client.prisma':
                'generator client {\n  output = "../../generated"\n}\n',
            'apps/docs/package.json': JSON.stringify({ prisma: { schema: 'db/main.prisma' } }),
            'apps/docs/db/main.prisma': '',
        })
        expect(found.map((task) => [task.project, task.settings?.outputs])).toEqual([
            ['web', ['generated/**']],
            ['docs', ['node_modules/.prisma/client/**']],
        ])
    })
})
