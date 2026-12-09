import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const web = { name: 'web', folder: 'packages/web' }
const docs = { name: 'docs', folder: 'packages/docs' }

const tasks = async (files: Record<string, string>, settings = {}) => {
    const axle = await start(plugin, { root: folder(files), settings })
    const found = await axle.tasks([web, docs])
    await axle.stop()
    return found
}

const script = (build: string) => JSON.stringify({ scripts: { build } })

describe('the esbuild plugin', () => {
    it('adds build to packages with an esbuild config, run with Node.js', async () => {
        const root = folder({
            'pnpm-lock.yaml': '',
            'packages/web/esbuild.config.mjs':
                "await build({ entryPoints: ['src/index.ts'], outdir: 'lib' })",
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.watch).toContain('**/esbuild.config.*')
        expect(await axle.tasks([web, docs])).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'node esbuild.config.mjs',
                settings: { outputs: ['lib/**'] },
            },
        ])
        await axle.stop()
    })

    it.each([
        ["build({ outfile: 'dist/index.js' })", ['dist/index.js']],
        [
            "build({ outdir: 'esm' }); build({ outfile: 'cjs/index.cjs' })",
            ['esm/**', 'cjs/index.cjs'],
        ],
        ['build({ outdir: here })', undefined],
        ["build({ entryPoints: ['src/index.ts'] })", undefined],
    ])('reads the outputs of a config from %s', async (config, outputs) => {
        const [build] = await tasks({ 'packages/web/esbuild.config.js': config })
        expect(build?.settings?.outputs).toEqual(outputs)
    })

    it.each([
        ['esbuild src/index.ts --bundle --outdir=dist', ['dist/**']],
        ['esbuild src/index.ts --bundle --outfile out/main.js', ['out/main.js']],
        ['esbuild src/index.ts --bundle', undefined],
        ['esbuild src/index.ts --outdir="$OUT"', null],
    ])('adds outputs to a build script that runs esbuild: %s', async (build, outputs) => {
        const found = await tasks({ 'packages/web/package.json': script(build) })
        expect(found).toHaveLength(1)
        expect(found[0]?.command).toBe(`npx --no -- ${build}`)
        expect(found[0]?.settings?.outputs).toEqual(outputs ?? undefined)
    })

    it('runs the config with Node.js through Yarn, and keeps a script that runs anything else', async () => {
        const [yarn] = await tasks({ 'yarn.lock': '', 'packages/web/esbuild.config.mjs': '' })
        expect(yarn?.command).toBe('yarn node esbuild.config.mjs')
        expect(
            await tasks({
                'packages/web/esbuild.config.mjs': '',
                'packages/web/package.json': script('node esbuild.config.mjs --watch'),
            }),
        ).toEqual([])
    })

    it('leaves alone a build script that runs more than esbuild', async () => {
        expect(
            await tasks({
                'packages/web/package.json': script('tsc && esbuild src/index.ts --outdir=dist'),
                'packages/docs/package.json': script('vite build'),
            }),
        ).toEqual([])
    })

    it('renames the task or leaves it out as its settings say', async () => {
        const files = { 'packages/web/esbuild.config.cjs': '' }
        expect((await tasks(files, { build: 'bundle' })).map((task) => task.name)).toEqual([
            'bundle',
        ])
        expect(await tasks(files, { build: false })).toEqual([])
    })
})
