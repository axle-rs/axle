import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import { afterEach, describe, expect, it } from 'vitest'

import { Axle, locate } from '../src/axle.ts'
import type { Graph, Rehearsal, Repository } from '../src/model.ts'
import { lenses, owner } from '../src/places.ts'

const folders: string[] = []

const folder = (files: Record<string, string>) => {
    const root = mkdtempSync(join(tmpdir(), 'axle-vscode-'))
    folders.push(root)
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
    return root
}

afterEach(() => {
    for (const root of folders.splice(0)) rmSync(root, { recursive: true, force: true })
})

describe('locate', () => {
    const platform = 'linux'
    const installed = {
        'package.json': '{}',
        'node_modules/@axle-rs/axle/package.json': '{ "name": "@axle-rs/axle" }',
        [`node_modules/@axle-rs/axle-linux-${process.arch}/bin/axle`]: '',
    }

    it('takes the setting first, relative to the repository', () => {
        const root = folder(installed)
        expect(locate({ setting: 'tools/axle', root, env: {}, platform })).toBe(
            join(root, 'tools/axle'),
        )
    })

    it('uses the binary the repository installs', () => {
        const root = folder(installed)
        expect(locate({ setting: '', root, env: {}, platform })).toBe(
            join(root, `node_modules/@axle-rs/axle-linux-${process.arch}/bin/axle`),
        )
    })

    it('then AXLE_BINARY, then axle on the PATH', () => {
        const root = folder({ 'package.json': '{}', 'bin/axle': '' })
        expect(locate({ setting: '', root, env: { AXLE_BINARY: '/dev/axle' }, platform })).toBe(
            '/dev/axle',
        )
        expect(locate({ setting: '', root, env: { PATH: join(root, 'bin') }, platform })).toBe(
            join(root, 'bin/axle'),
        )
        expect(
            locate({ setting: '', root, env: { PATH: join(root, 'missing') }, platform }),
        ).toBeUndefined()
    })
})

const binary =
    process.env['AXLE_BINARY'] ??
    new URL(
        `../../../target/debug/${process.platform === 'win32' ? 'axle.exe' : 'axle'}`,
        import.meta.url,
    ).pathname.replace(/^\/(\w:)/, '$1')
const fixture = new URL('../../../tests/fixtures/tasks', import.meta.url).pathname.replace(
    /^\/(\w:)/,
    '$1',
)

describe.runIf(existsSync(binary))('reading the real axle', () => {
    const axle = new Axle(binary, fixture)

    it('lists the packages with their tasks', async () => {
        const repository = await axle.json<Repository>(['list', '--json'])
        expect(repository.packageManager).toBe('npm')
        expect(owner(repository, 'packages/web/index.js')?.name).toBe('@fixture/web')
        expect(lenses(repository, 'packages/web/package.json').map((lens) => lens.task)).toEqual([
            '@fixture/web#build',
            '@fixture/web#test',
            '@fixture/web#broken',
        ])
    })

    it('reads the graph and a dry run of the same tasks', async () => {
        const graph = await axle.json<Graph>(['graph', 'test', '--format', 'json'])
        const rehearsal = await axle.json<Rehearsal>(['run', 'test', '--dry=json'])
        expect(graph.tasks.map((task) => task.waitsFor)).toEqual([[], ['@fixture/core#test']])
        expect(rehearsal.tasks.map(({ task, waitsFor }) => ({ task, waitsFor }))).toEqual(
            graph.tasks.map(({ task, waitsFor }) => ({ task, waitsFor })),
        )
        for (const task of rehearsal.tasks)
            expect(['hit', 'miss', 'off', 'after-dependencies']).toContain(task.cache)
    })

    it('turns an error into a message with its page', async () => {
        await expect(axle.json(['graph', 'biuld', '--format', 'json'])).rejects.toMatchObject({
            page: 'https://axlers.dev/docs/messages/unknown-task/',
        })
    })
})
