import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const app = { name: 'app', folder: 'apps/app' }
const bare = { name: 'bare', folder: 'apps/bare' }
const web = { name: 'web', folder: 'apps/web' }

const manifest = (dependencies: Record<string, string>, scripts = {}) =>
    JSON.stringify({ dependencies, scripts })

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([app, bare, web])
    await axle.stop()
    return found
}

describe('the React Native plugin', () => {
    it('adds dev and export to Expo apps, and dev to bare React Native apps', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'apps/app/package.json': manifest({ expo: '^55.0.0', 'react-native': '0.83.0' }),
            'apps/bare/package.json': manifest({ 'react-native': '0.83.0' }),
            'apps/web/package.json': manifest({ react: '^19.2.0' }),
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/app.json')
        expect(await axle.tasks([app, bare, web])).toEqual([
            {
                project: 'app',
                name: 'dev',
                command: 'pnpm exec expo start',
                settings: {
                    persistent: true,
                    ready: { port: 8081 },
                    passThroughEnv: ['EXPO_*'],
                },
            },
            {
                project: 'app',
                name: 'export',
                command: 'pnpm exec expo export',
                settings: { outputs: ['dist/**'] },
            },
            {
                project: 'bare',
                name: 'dev',
                command: 'pnpm exec react-native start',
                settings: { persistent: true, ready: { port: 8081 } },
            },
        ])
        await axle.stop()
    })

    it('keeps scripts that run something else and renames tasks as its settings say', async () => {
        const found = await tasks(
            {
                'apps/app/package.json': manifest(
                    { expo: '^55.0.0' },
                    { dev: 'expo start --dev-client' },
                ),
            },
            { export: 'bundle' },
        )
        expect(found.map((task) => task.name)).toEqual(['bundle'])
        expect(
            await tasks(
                { 'apps/bare/package.json': manifest({ 'react-native': '0.83.0' }) },
                {
                    dev: false,
                },
            ),
        ).toEqual([])
    })
})
