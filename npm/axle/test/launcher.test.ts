import { spawn, spawnSync } from 'node:child_process'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { constants } from 'node:os'
import { fileURLToPath } from 'node:url'

import { beforeAll, describe, expect, it } from 'vitest'

const root = fileURLToPath(new URL('../../..', import.meta.url))
const launcher = `${root}npm/axle/bin/axle.js`
const binary = `${root}target/debug/axle${process.platform === 'win32' ? '.exe' : ''}`

const run = (args: string[], env: Record<string, string> = { AXLE_BINARY: binary }) =>
    spawnSync(process.execPath, [launcher, ...args], {
        encoding: 'utf8',
        env: { ...process.env, ...env },
    })

describe('the npm launcher running the real binary', () => {
    beforeAll(() => {
        if (!existsSync(binary)) throw new Error(`${binary} is missing; run cargo build first`)
    })

    it('prints the axle version', () => {
        const result = run(['--version'])
        expect(result.status).toBe(0)
        expect(result.stdout.trim()).toMatch(/^axle \d+\.\d+\.\d+$/)
    })

    it('passes the exit code of a failing command through', () => {
        const result = run(['--not-an-option'])
        expect(result.status).not.toBe(0)
        expect(result.stderr).toContain('unknown argument')
    })

    it('reports a missing binary instead of crashing', () => {
        const result = run(['--version'], { AXLE_BINARY: `${root}target/missing-axle` })
        expect(result.status).toBe(1)
        expect(result.stderr).toContain("couldn't start")
    })
})

describe('the npm launcher when the binary is stopped by a signal', () => {
    it.skipIf(process.platform === 'win32')('stops with the same signal', () => {
        const result = spawnSync(
            process.execPath,
            [launcher, '-e', "process.kill(process.pid, 'SIGTERM')"],
            { encoding: 'utf8', env: { ...process.env, AXLE_BINARY: process.execPath } },
        )
        expect(result.signal).toBe('SIGTERM')
    })
})

describe.skipIf(process.platform === 'win32')('the npm launcher when it is stopped', () => {
    it.each(['SIGTERM', 'SIGHUP'] as const)(
        'passes %s on to axle and exits with its code',
        async (signal) => {
            const child = spawn(
                process.execPath,
                [
                    launcher,
                    '-e',
                    `process.on('${signal}', () => process.exit(42)); console.log('ready'); setInterval(() => {}, 1000)`,
                ],
                { env: { ...process.env, AXLE_BINARY: process.execPath } },
            )
            await once(child.stdout, 'data')
            child.kill(constants.signals[signal])
            const [code, stopped] = await once(child, 'exit')
            expect([code, stopped]).toEqual([42, null])
        },
    )

    it('stops with the signal that stopped axle', async () => {
        const child = spawn(
            process.execPath,
            [launcher, '-e', "console.log('ready'); setInterval(() => {}, 1000)"],
            { env: { ...process.env, AXLE_BINARY: process.execPath } },
        )
        await once(child.stdout, 'data')
        child.kill('SIGTERM')
        const [code, signal] = await once(child, 'exit')
        expect([code, signal]).toEqual([null, 'SIGTERM'])
    })
})

describe('the npm launcher on Ctrl+C', () => {
    it.skipIf(process.platform === 'win32')('waits for axle to finish stopping', async () => {
        const child = spawn(
            process.execPath,
            [launcher, '-e', "console.log('ready'); setTimeout(() => process.exit(130), 1000)"],
            { env: { ...process.env, AXLE_BINARY: process.execPath } },
        )
        await once(child.stdout, 'data')
        child.kill('SIGINT')
        const [code, signal] = await once(child, 'exit')
        expect([code, signal]).toEqual([130, null])
    })
})
