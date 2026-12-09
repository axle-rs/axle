import { cpSync, existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { afterEach, describe, expect, it } from 'vitest'

import { Daemon } from '../src/daemon.ts'
import type { Rehearsal, Repository } from '../src/model.ts'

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

const started: Daemon[] = []
const folders: string[] = []

afterEach(() => {
    for (const daemon of started.splice(0)) daemon.dispose()
    for (const folder of folders.splice(0))
        rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 })
})

const copy = () => {
    const folder = mkdtempSync(join(tmpdir(), 'axle-daemon-'))
    folders.push(folder)
    cpSync(fixture, folder, { recursive: true })
    return folder
}

describe.runIf(existsSync(binary))('the real axle daemon', () => {
    it('lists, rehearses and tells of a change', async () => {
        const root = copy()
        let changes = 0
        const daemon = new Daemon(binary, root, () => {
            changes += 1
        })
        started.push(daemon)
        const repository = await daemon.list<Repository>()
        expect(repository.packageManager).toBe('npm')
        const rehearsal = await daemon.rehearse<Rehearsal>(['@fixture/web#build'])
        expect(rehearsal.tasks.map((task) => task.task)).toContain('@fixture/web#build')
        writeFileSync(join(root, 'packages/web/index.js'), 'changed\n')
        await expect.poll(() => changes, { timeout: 30_000 }).toBeGreaterThan(0)
    })

    it('turns an error into a message with its page', async () => {
        const daemon = new Daemon(binary, copy(), () => {})
        started.push(daemon)
        await expect(daemon.rehearse(['biuld'])).rejects.toMatchObject({
            page: 'https://axlers.dev/docs/messages/unknown-task/',
        })
        expect(daemon.isRunning()).toBe(true)
    })

    it('stops answering once it has stopped', async () => {
        const daemon = new Daemon(binary, copy(), () => {})
        daemon.dispose()
        expect(daemon.isRunning()).toBe(false)
        await expect(daemon.list()).rejects.toThrow('The Axle daemon stopped')
    })
})
