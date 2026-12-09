import { describe, expect, it } from 'vitest'

import { busyPercent, expectedTasks, platformName, sampleCount } from '../run.ts'
import { TOOLS } from '../tools.ts'

const cpu = (busy: number, idle: number) => ({
    model: '',
    speed: 0,
    times: { user: busy, nice: 0, sys: 0, idle, irq: 0 },
})

const nxRun = (cached: number) =>
    `\n NX   Successfully ran target build for 10 projects\n\n  Run duration:      118ms\n  Cache:             ${cached}/10 hit\n`

describe('busyPercent', () => {
    it('reports the share of time the processors were not idle between two readings', () => {
        expect(busyPercent([cpu(100, 100), cpu(0, 0)], [cpu(130, 170), cpu(70, 30)])).toBe(50)
    })

    it('reports an idle system as 0', () => {
        expect(busyPercent([cpu(0, 0)], [cpu(0, 0)])).toBe(0)
    })
})

const nxSummary = (text: string) =>
    `\u001B[7m\u001B[1m\u001B[32m NX \u001B[39m\u001B[22m\u001B[27m  \u001B[32m${text}\u001B[39m\n`

describe('reading how many tasks ran and came from the cache', () => {
    it('reads the summary Axle prints', () => {
        const { tasks } = TOOLS.axle
        expect(tasks('\n10 tasks passed in 4.3s\n')).toEqual({ ran: 10, cached: 0 })
        expect(tasks('\n10 tasks passed in 11ms, all 10 from the cache, saving 6.7s\n')).toEqual({
            ran: 0,
            cached: 10,
        })
        expect(tasks('\n10 tasks passed in 1.1s, 9 from the cache, saving 6s\n')).toEqual({
            ran: 1,
            cached: 9,
        })
        expect(tasks('Comparing with HEAD: nothing changed.\nNothing to run.\n')).toEqual({
            ran: 0,
            cached: 0,
        })
        expect(tasks('\n2 tasks passed, 1 failed in 1s\n')).toBeUndefined()
    })

    it('reads the summary Turborepo prints', () => {
        const { tasks } = TOOLS.turbo
        expect(
            tasks(' Tasks:    10 successful, 10 total\nCached:    0 cached, 10 total\n'),
        ).toEqual({
            ran: 10,
            cached: 0,
        })
        expect(
            tasks(' Tasks:    10 successful, 10 total\nCached:    10 cached, 10 total\n'),
        ).toEqual({
            ran: 0,
            cached: 10,
        })
        expect(tasks(' Tasks:    0 successful, 0 total\nCached:    0 cached, 0 total\n')).toEqual({
            ran: 0,
            cached: 0,
        })
        expect(
            tasks(' Tasks:    9 successful, 10 total\nCached:    0 cached, 10 total\n'),
        ).toBeUndefined()
    })

    it('reads the summary Nx prints, with its colours', () => {
        const { tasks } = TOOLS.nx
        expect(tasks(nxSummary('10 tasks: 10 succeeded'))).toEqual({ ran: 10, cached: 0 })
        expect(tasks(nxSummary('10 tasks: 10 succeeded, 10 cached'))).toEqual({
            ran: 0,
            cached: 10,
        })
        expect(tasks(nxSummary('0 tasks: 0 succeeded'))).toEqual({ ran: 0, cached: 0 })
        expect(tasks(nxSummary('10 tasks: 9 succeeded, 1 failed'))).toBeUndefined()
    })

    it('reads the summary Nx prints in its other layout', () => {
        const { tasks } = TOOLS.nx
        expect(tasks(nxRun(0))).toEqual({ ran: 10, cached: 0 })
        expect(tasks(nxRun(10))).toEqual({ ran: 0, cached: 10 })
        expect(tasks('\n NX   No tasks were run\n')).toEqual({ ran: 0, cached: 0 })
        expect(tasks('\n NX   Running target build for 10 projects failed\n')).toBeUndefined()
    })

    it('fails to read output that has no summary', () => {
        for (const tool of Object.values(TOOLS))
            expect(tool.tasks('error: something broke')).toBeUndefined()
    })
})

describe('reading versions', () => {
    it('takes the version from what --version prints', () => {
        expect(TOOLS.axle.version('axle 0.1.0\n')).toBe('0.1.0')
        expect(TOOLS.turbo.version('2.11.13\n')).toBe('2.11.13')
        expect(TOOLS.nx.version('Nx Version:\n- Local: v24.1.1\n- Global: Not found\n')).toBe(
            '24.1.1',
        )
    })
})

describe('expectedTasks', () => {
    it('expects every task to run cold, none after a full cache hit, and only what a change reaches', () => {
        expect(expectedTasks('cold', 100, 80)).toEqual({ ran: 100, cached: 0 })
        expect(expectedTasks('hit', 100, 80)).toEqual({ ran: 0, cached: 100 })
        expect(expectedTasks('leaf', 100, 80)).toEqual({ ran: 1, cached: 99 })
        expect(expectedTasks('root', 100, 80)).toEqual({ ran: 81, cached: 19 })
        expect(expectedTasks('affected', 100, 80)).toEqual({ ran: 0, cached: 0 })
        expect(expectedTasks('version', 100, 80)).toBeUndefined()
    })
})

describe('sampleCount', () => {
    it('takes more samples of quick scenarios and fewer of large repositories', () => {
        expect(sampleCount('version', 1000, undefined)).toBe(20)
        expect(sampleCount('cold', 100, undefined)).toBe(10)
        expect(sampleCount('cold', 1000, undefined)).toBe(5)
        expect(sampleCount('cold', 1000, 3)).toBe(3)
    })
})

describe('platformName', () => {
    it('names the results file after the system', () => {
        expect(platformName('win32')).toBe('windows')
        expect(platformName('darwin')).toBe('macos')
        expect(platformName('linux')).toBe('linux')
    })
})
