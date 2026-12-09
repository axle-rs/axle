export const PROTOCOL = 1

export type Capability =
    | 'discover'
    | 'tasks'
    | 'dependencies'
    | 'report'
    | 'hooks'
    | 'batch'
    | 'migrate'
    | 'publish'
    | 'sync'
    | 'check'
    | 'upgrade'

export type Settings = Record<string, unknown>

export interface Project {
    name: string
    folder: string
}

export interface Resolved {
    name: string
    version: string
}

export interface FoundProject {
    name: string
    folder: string
    dependencies?: string[]
    lockfile?: Resolved[]
}

export interface Discovered {
    projects: FoundProject[]
    lockfiles?: string[]
}

export interface Ready {
    port?: number
    url?: string
    log?: string
    timeout?: number
}

export interface Variant {
    arguments?: string[]
    batch?: boolean
    cache?: boolean
    command?: string
    dependsOn?: string[]
    env?: string[]
    exclusive?: boolean
    fallbackArguments?: string[]
    inputs?: string[]
    interactive?: boolean
    outputs?: string[]
    passThroughEnv?: string[]
    persistent?: boolean
    ready?: Ready
    setEnv?: Record<string, string>
    testFiles?: string[]
    with?: string[]
}

export interface TaskSettings extends Omit<Variant, 'command'> {
    description?: string
    variants?: Record<string, Variant>
}

export interface Task {
    project: string
    name: string
    command: string
    settings?: TaskSettings
}

export interface Dependency {
    from: string
    to: string
}

export type TaskStatus = 'passed' | 'cached' | 'failed' | 'stopped'

export type RunStatus = 'passed' | 'failed' | 'stopped'

export type RunEvent = { run: number } & (
    | { event: 'watch-change'; files: string[] }
    | { event: 'run-started'; protocol: number; tasks: number; concurrency: number }
    | { event: 'task-started'; task: string; hash?: string }
    | { event: 'task-ready'; task: string }
    | { event: 'task-restarted'; task: string }
    | {
          event: 'cache-hit'
          task: string
          hash: string
          savedMs: number
          source: 'local' | 'remote'
      }
    | { event: 'cache-stored'; task: string; hash: string; remote: boolean }
    | { event: 'warning'; task?: string; code: string; message: string; hint: string }
    | {
          event: 'input-warning'
          task: string
          reason: 'read' | 'failed' | 'differs'
          file?: string
      }
    | { event: 'output'; task: string; stream: Stream; line: string }
    | {
          event: 'task-finished'
          task: string
          status: TaskStatus
          exitCode: number | null
          durationMs: number
      }
    | { event: 'task-skipped'; task: string; reason: 'dependency-failed' | 'stopped' }
    | { event: 'error'; code: string; message: string; hint: string }
    | {
          event: 'run-finished'
          passed: number
          cached: number
          failed: number
          skipped: number
          durationMs: number
      }
)

export interface Outcome {
    task: string
    status: TaskStatus
    durationMs: number
}

export interface Run {
    tasks: string[]
    status: RunStatus
    results: Outcome[]
}

export interface Job {
    task: string
    project: string
    folder: string
    command: string
    arguments: string[]
    env: Record<string, string>
}

export type Stream = 'stdout' | 'stderr'

export interface Printed {
    task: string
    stream: Stream
    line: string
}

export interface Exited {
    task: string
    exitCode: number
}

export interface Migrated {
    settings: Settings
    changes: string[]
}

export type ProjectKind = 'package' | 'project' | 'plugin'

export interface DescribedProject {
    name: string
    folder: string
    kind: ProjectKind
    tags: string[]
    dependencies: string[]
}

export interface SyncedFile {
    path: string
    contents: string
}

export interface Upgraded {
    files: SyncedFile[]
    changes: string[]
}

export type Severity = 'error' | 'warning'

export interface Violation {
    rule: string
    message: string
    project?: string
    file?: string
    line?: number
    severity?: Severity
    hint?: string
}

export interface Publishing {
    name: string
    version: string
    folder: string
    private: boolean
}

export interface Publish {
    packages: Publishing[]
    dryRun: boolean
}

export interface Published {
    published: string[]
}

export interface Initialize<S extends Settings = Settings> {
    protocol: number
    axle: string
    root: string
    settings: S
}

export interface Initialized {
    protocol: number
    capabilities: Capability[]
    watch: string[]
}
