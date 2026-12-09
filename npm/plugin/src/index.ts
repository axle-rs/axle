import { createInterface } from 'node:readline'
import type { Readable, Writable } from 'node:stream'

import {
    PROTOCOL,
    type Capability,
    type Dependency,
    type DescribedProject,
    type Discovered,
    type Exited,
    type FoundProject,
    type Initialize,
    type Initialized,
    type Job,
    type Migrated,
    type Project,
    type Publish,
    type Published,
    type Publishing,
    type Run,
    type RunEvent,
    type Settings,
    type Stream,
    type SyncedFile,
    type Task,
    type Upgraded,
    type Violation,
} from './protocol.ts'

export * from './protocol.ts'

type Awaitable<T> = T | Promise<T>

export interface Context<S extends Settings = Settings> {
    root: string
    axle: string
    settings: S
}

export type Print = (task: string, line: string, stream?: Stream) => void

export interface Definition<S extends Settings = Settings> {
    watch?: string[] | ((context: Context<S>) => Awaitable<string[]>)
    discover?: (projects: Project[], context: Context<S>) => Awaitable<FoundProject[] | Discovered>
    tasks?: (projects: Project[], context: Context<S>) => Awaitable<Task[]>
    dependencies?: (projects: Project[], context: Context<S>) => Awaitable<Dependency[]>
    report?: {
        event: (event: RunEvent, context: Context<S>) => void
        finish: (context: Context<S>) => Awaitable<string[]>
    }
    hooks?: {
        before?: (tasks: string[], context: Context<S>) => Awaitable<void>
        after?: (run: Run, context: Context<S>) => Awaitable<void>
    }
    batch?: (jobs: Job[], print: Print, context: Context<S>) => Awaitable<Exited[]>
    migrate?: (settings: Settings, context: Context<S>) => Awaitable<Migrated>
    publish?: (packages: Publishing[], dryRun: boolean, context: Context<S>) => Awaitable<string[]>
    sync?: (projects: DescribedProject[], context: Context<S>) => Awaitable<SyncedFile[]>
    check?: (projects: DescribedProject[], context: Context<S>) => Awaitable<Violation[]>
    upgrade?: (projects: DescribedProject[], context: Context<S>) => Awaitable<Upgraded>
}

export interface Streams {
    input: Readable
    output: Writable
}

export interface Plugin {
    readonly capabilities: Capability[]
    serve(streams?: Streams): Promise<void>
}

interface Message {
    id?: number | string | null
    method?: unknown
    params?: unknown
}

type Notify = (method: string, params: unknown) => void

type Handler = (params: unknown, notify: Notify) => Awaitable<unknown>

const PARSE_ERROR = -32_700
const INVALID_REQUEST = -32_600
const METHOD_NOT_FOUND = -32_601
const FAILED = -32_000

const CAPABILITIES: Capability[] = [
    'discover',
    'tasks',
    'dependencies',
    'report',
    'hooks',
    'batch',
    'migrate',
    'publish',
    'sync',
    'check',
    'upgrade',
]

class Failure extends Error {
    code: number

    constructor(code: number, message: string) {
        super(message)
        this.code = code
    }
}

const quiet = () => {
    console.log = console.error
    console.info = console.error
    console.debug = console.error
}

type On = (method: string, handler: (params: never, notify: Notify) => Awaitable<unknown>) => void

export function definePlugin<S extends Settings = Settings>(definition: Definition<S>): Plugin {
    const capabilities = CAPABILITIES.filter((capability) => definition[capability] !== undefined)
    let context: Context<S> | undefined
    const known = () => {
        if (!context) throw new Failure(INVALID_REQUEST, 'Axle has to send initialize first')
        return context
    }
    const methods = new Map<string, Handler>()
    const on: On = (method, handler) => {
        methods.set(method, handler as Handler)
    }
    on('initialize', async ({ root, axle, settings }: Initialize<S>): Promise<Initialized> => {
        context = { root, axle, settings }
        const watch =
            typeof definition.watch === 'function'
                ? await definition.watch(context)
                : (definition.watch ?? [])
        return { protocol: PROTOCOL, capabilities, watch }
    })
    on('shutdown', () => null)
    answer(definition, known, on)
    return {
        capabilities,
        serve: (streams) => serve(methods, streams),
    }
}

function answer<S extends Settings>(definition: Definition<S>, known: () => Context<S>, on: On) {
    const {
        discover,
        tasks,
        dependencies,
        report,
        hooks,
        batch,
        migrate,
        publish,
        sync,
        check,
        upgrade,
    } = definition
    if (discover) {
        on('discover', async ({ projects }: { projects: Project[] }): Promise<Discovered> => {
            const found = await discover(projects, known())
            return Array.isArray(found) ? { projects: found } : found
        })
    }
    if (tasks) {
        on('tasks', async ({ projects }: { projects: Project[] }) => ({
            tasks: await tasks(projects, known()),
        }))
    }
    if (dependencies) {
        on('dependencies', async ({ projects }: { projects: Project[] }) => ({
            dependencies: await dependencies(projects, known()),
        }))
    }
    if (report) {
        on('event', (event: RunEvent) => report.event(event, known()))
        on('finish', async () => ({ files: await report.finish(known()) }))
    }
    if (hooks) {
        on('before', async ({ tasks: names }: { tasks: string[] }) => {
            await hooks.before?.(names, known())
            return null
        })
        on('after', async (run: Run) => {
            await hooks.after?.(run, known())
            return null
        })
    }
    if (batch) {
        on('run', async ({ tasks: jobs }: { tasks: Job[] }, notify) => {
            const print: Print = (task, line, stream = 'stdout') => {
                notify('output', { task, stream, line })
            }
            return { results: await batch(jobs, print, known()) }
        })
    }
    if (migrate) {
        on('migrate', ({ settings }: { settings: Settings }) => migrate(settings, known()))
    }
    if (publish) {
        on('publish', async ({ packages, dryRun }: Publish): Promise<Published> => ({
            published: await publish(packages, dryRun, known()),
        }))
    }
    if (sync) {
        on('sync', async ({ projects }: { projects: DescribedProject[] }) => ({
            files: await sync(projects, known()),
        }))
    }
    if (check) {
        on('check', async ({ projects }: { projects: DescribedProject[] }) => ({
            violations: await check(projects, known()),
        }))
    }
    if (upgrade) {
        on('upgrade', async ({ projects }: { projects: DescribedProject[] }) => {
            const { files, changes } = await upgrade(projects, known())
            return { files, changes }
        })
    }
}

async function serve(
    methods: Map<string, Handler>,
    { input, output }: Streams = { input: process.stdin, output: process.stdout },
) {
    if (output === process.stdout) quiet()
    const send = (message: object) => {
        output.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`)
    }
    const notify: Notify = (method, params) => {
        send({ method, params })
    }
    const lines = createInterface({ input, crlfDelay: Infinity })
    for await (const line of lines) {
        if (line.trim() === '') continue
        let message: Message
        try {
            message = JSON.parse(line) as Message
        } catch {
            send({ id: null, error: { code: PARSE_ERROR, message: 'the line is not JSON' } })
            continue
        }
        if (message.method === 'exit') break
        await handle(methods, message, send, notify)
    }
    lines.close()
}

async function handle(
    methods: Map<string, Handler>,
    { id, method, params }: Message,
    send: (message: object) => void,
    notify: Notify,
) {
    const handler = typeof method === 'string' ? methods.get(method) : undefined
    if (id === undefined) {
        try {
            await handler?.(params, notify)
        } catch (error) {
            console.error(error)
        }
        return
    }
    try {
        if (!handler) {
            throw new Failure(METHOD_NOT_FOUND, `the plugin can't answer ${String(method)}`)
        }
        send({ id, result: (await handler(params, notify)) ?? null })
    } catch (error) {
        send({
            id,
            error: {
                code: error instanceof Failure ? error.code : FAILED,
                message: error instanceof Error ? error.message : String(error),
            },
        })
    }
}
