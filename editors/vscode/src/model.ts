const FORMAT_VERSION = 1
export const NO_MESSAGE = 'Axle failed without a message'

export type Location = { file: string; line: number }

export type Task = {
    name: string
    command: string | null
    description: string | null
    persistent: boolean
    cache: boolean
    definedAt: Location | null
}

export type Project = {
    name: string
    path: string
    kind: 'package' | 'project' | 'plugin'
    scripts: string[]
    dependencies: string[]
    tasks: Task[]
}

export type Repository = { packageManager: string; packages: Project[] }

export type Planned = {
    task: string
    package: string
    script: string
    folder: string
    persistent: boolean
    waitsFor: string[]
}

export type Graph = { tasks: Planned[] }

export type Cache = 'hit' | 'miss' | 'off' | 'after-dependencies'

type LastRun = { at: number; durationMs: number; hash: string }

export type Rehearsed = Planned & {
    command: string[]
    hash: string | null
    cache: Cache
    lastRun: LastRun | null
}

export type Rehearsal = { packageManager: string; concurrency: number; tasks: Rehearsed[] }

type Status = 'passed' | 'cached' | 'failed' | 'stopped'

type Reported = {
    task: string
    status: Status | null
    durationMs: number | null
    savedMs: number | null
}

export type Report = { finishedAt: number; tasks: Reported[] }

export function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error)
}

export class AxleError extends Error {
    readonly page: string | undefined
    readonly hint: string | undefined

    constructor(message: string, page?: string, hint?: string) {
        super(message)
        this.name = 'AxleError'
        this.page = page
        this.hint = hint
    }
}

export function hintOf(error: unknown): string | undefined {
    return error instanceof AxleError ? error.hint : undefined
}

export const messagePage = (code: string) => `https://axlers.dev/docs/messages/${code}/`

type Failure = { code?: unknown; message?: unknown; hint?: unknown }

const failure = (found: Failure) =>
    new AxleError(
        typeof found.message === 'string' ? found.message : NO_MESSAGE,
        typeof found.code === 'string' ? messagePage(found.code) : undefined,
        typeof found.hint === 'string' && found.hint ? found.hint : undefined,
    )

export function parse(text: string): unknown {
    let parsed: unknown
    try {
        parsed = JSON.parse(text)
    } catch {
        const first = text.trim().split('\n')[0] ?? ''
        try {
            parsed = JSON.parse(first)
        } catch {
            throw new AxleError(`Axle printed something that isn't JSON: ${first}`)
        }
    }
    if (typeof parsed !== 'object' || parsed === null) {
        throw new AxleError('Axle printed JSON without an object')
    }
    const found = parsed as { formatVersion?: unknown; error?: Failure; event?: unknown }
    if (found.event === 'error') throw failure(found as Failure)
    if (found.error) throw failure(found.error)
    if (found.formatVersion !== FORMAT_VERSION) {
        throw new AxleError(
            `This version of Axle prints format ${String(found.formatVersion)}, but the extension reads format ${FORMAT_VERSION}. Update the Axle extension.`,
        )
    }
    return parsed
}
