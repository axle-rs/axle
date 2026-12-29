type Status = 'passed' | 'cached' | 'failed' | 'stopped'

export interface Inputs {
    command: string | null
    variant: string | null
    files: Record<string, unknown>
    env: string[]
    dependencies: Record<string, string>
    arguments: string[]
}

export interface Task {
    task: string
    folder: string
    hash: string | null
    status: Status | null
    durationMs: number | null
    savedMs: number | null
    startMs: number | null
    endMs: number | null
    inputs: Inputs | null
}

export interface Report {
    title: string
    version: string
    startedAt: number
    finishedAt: number
    tasks: Task[]
}

export interface Row {
    task: Task
    status: Status | 'skipped'
    left: number
    width: number
}

export function duration(milliseconds: number | null): string {
    if (milliseconds === null) return ''
    if (milliseconds < 1000) return `${milliseconds} ms`
    const seconds = milliseconds / 1000
    if (seconds < 60) return `${seconds.toFixed(1)} s`
    const minutes = Math.floor(seconds / 60)
    return `${minutes} min ${Math.round(seconds - minutes * 60)} s`
}

export function rows(report: Report): Row[] {
    const end = Math.max(1, ...report.tasks.map((task) => task.endMs ?? 0))
    return report.tasks
        .map((task) => ({
            task,
            status: task.status ?? ('skipped' as const),
            left: ((task.startMs ?? 0) / end) * 100,
            width: (((task.endMs ?? 0) - (task.startMs ?? 0)) / end) * 100,
        }))
        .toSorted(
            (a, b) =>
                (a.task.startMs ?? Infinity) - (b.task.startMs ?? Infinity) ||
                a.task.task.localeCompare(b.task.task),
        )
}

export function totals(report: Report): string {
    const counts: Map<string, number> = new Map()
    for (const task of report.tasks) {
        const status = task.status ?? 'skipped'
        counts.set(status, (counts.get(status) ?? 0) + 1)
    }
    const parts = ['passed', 'cached', 'failed', 'stopped', 'skipped']
        .filter((status) => counts.has(status))
        .map((status) => `${counts.get(status)} ${status}`)
    const saved = report.tasks.reduce((sum, task) => sum + (task.savedMs ?? 0), 0)
    const took = duration(report.finishedAt - report.startedAt)
    return [...parts, `took ${took}`, ...(saved > 0 ? [`saved ${duration(saved)}`] : [])].join(
        ' · ',
    )
}

export function shown(row: Row, query: string, status: string): boolean {
    const found = row.task.task.toLowerCase().includes(query.trim().toLowerCase())
    return found && (status === '' || row.status === status)
}

export function details(task: Task): [string, string][] {
    const lines: [string, string][] = [
        ['Folder', task.folder],
        ['Hash', task.hash ?? 'none'],
    ]
    const inputs = task.inputs
    if (!inputs) return lines
    const files = Object.keys(inputs.files)
    return [
        ...lines,
        [
            'Command',
            [inputs.command ?? '', ...inputs.arguments].join(' ').trim() || "the package's script",
        ],
        ...(inputs.variant ? [['Variant', inputs.variant] as [string, string]] : []),
        [
            'Input files',
            files.length === 0
                ? 'none'
                : `${files.length} ${files.length === 1 ? 'file' : 'files'}: ${files.slice(0, 50).join(', ')}${files.length > 50 ? ', …' : ''}`,
        ],
        ['Environment variables', inputs.env.length === 0 ? 'none' : inputs.env.join(', ')],
        ['Waits for', Object.keys(inputs.dependencies).join(', ') || 'nothing'],
    ]
}
