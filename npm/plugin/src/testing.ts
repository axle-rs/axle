import { createInterface } from 'node:readline'
import { PassThrough } from 'node:stream'

import type { Plugin } from './index.ts'
import {
    PROTOCOL,
    type Dependency,
    type DescribedProject,
    type Discovered,
    type Exited,
    type Initialized,
    type Job,
    type Migrated,
    type Printed,
    type Project,
    type Published,
    type Publishing,
    type Run,
    type RunEvent,
    type Settings,
    type SyncedFile,
    type Task,
    type Upgraded,
    type Violation,
} from './protocol.ts'

export interface Options<S extends Settings = Settings> {
    root?: string
    axle?: string
    settings?: S
}

export interface Started {
    initialized: Initialized
    discover(projects?: Project[]): Promise<Required<Discovered>>
    tasks(projects?: Project[]): Promise<Task[]>
    dependencies(projects?: Project[]): Promise<Dependency[]>
    before(tasks: string[]): Promise<void>
    event(event: RunEvent): void
    finish(): Promise<string[]>
    after(run: Run): Promise<void>
    run(jobs: Job[]): Promise<{ results: Exited[]; output: Printed[] }>
    migrate(settings?: Settings): Promise<Migrated>
    publish(packages: Publishing[], dryRun?: boolean): Promise<string[]>
    sync(projects?: DescribedProject[]): Promise<SyncedFile[]>
    check(projects?: DescribedProject[]): Promise<Violation[]>
    upgrade(projects?: DescribedProject[]): Promise<Upgraded>
    stop(): Promise<void>
}

interface Answer {
    id?: number | null
    method?: string
    params?: unknown
    result?: unknown
    error?: { code: number; message: string }
}

interface Waiting {
    resolve: (value: unknown) => void
    reject: (error: Error) => void
}

export async function start<S extends Settings = Settings>(
    plugin: Plugin,
    { root = process.cwd(), axle = '0.0.0', settings = {} as S }: Options<S> = {},
): Promise<Started> {
    const input = new PassThrough()
    const output = new PassThrough()
    const served = plugin.serve({ input, output })
    const waiting = new Map<number, Waiting>()
    let next = 0
    let printed: Printed[] = []
    createInterface({ input: output }).on('line', (line) => {
        const answer = JSON.parse(line) as Answer
        if (answer.method === 'output') printed.push(answer.params as Printed)
        if (answer.id === undefined || answer.id === null) return
        const pending = waiting.get(answer.id)
        waiting.delete(answer.id)
        if (answer.error) pending?.reject(new Error(answer.error.message))
        else pending?.resolve(answer.result)
    })
    const write = (message: object) => {
        input.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`)
    }
    const request = <T>(method: string, params: unknown) =>
        new Promise<T>((resolve, reject) => {
            next += 1
            waiting.set(next, { resolve: resolve as (value: unknown) => void, reject })
            write({ id: next, method, params })
        })
    const initialized = await request<Initialized>('initialize', {
        protocol: PROTOCOL,
        axle,
        root,
        settings,
    })
    return {
        initialized,
        discover: async (projects = []) => {
            const found = await request<Discovered>('discover', { projects })
            return { projects: found.projects, lockfiles: found.lockfiles ?? [] }
        },
        tasks: async (projects = []) =>
            (await request<{ tasks: Task[] }>('tasks', { projects })).tasks,
        dependencies: async (projects = []) =>
            (await request<{ dependencies: Dependency[] }>('dependencies', { projects }))
                .dependencies,
        before: async (tasks) => {
            await request('before', { tasks })
        },
        event: (event) => {
            write({ method: 'event', params: event })
        },
        finish: async () => (await request<{ files: string[] }>('finish', {})).files,
        after: async (run) => {
            await request('after', run)
        },
        run: async (jobs) => {
            printed = []
            const { results } = await request<{ results: Exited[] }>('run', { tasks: jobs })
            return { results, output: printed }
        },
        migrate: (migrated = settings) => request<Migrated>('migrate', { settings: migrated }),
        publish: async (packages, dryRun = false) =>
            (await request<Published>('publish', { packages, dryRun })).published,
        sync: async (projects = []) =>
            (await request<{ files: SyncedFile[] }>('sync', { projects })).files,
        check: async (projects = []) =>
            (await request<{ violations: Violation[] }>('check', { projects })).violations,
        upgrade: (projects = []) => request<Upgraded>('upgrade', { projects }),
        stop: async () => {
            await request('shutdown', null)
            write({ method: 'exit' })
            input.end()
            await served
        },
    }
}
