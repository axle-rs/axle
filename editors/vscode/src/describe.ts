import type { Rehearsed, Report, Task } from './model.ts'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

export function seconds(ms: number): string {
    const whole = Math.floor(ms / 1000)
    return whole >= 60 ? `${Math.floor(whole / 60)}m ${whole % 60}s` : `${(ms / 1000).toFixed(1)}s`
}

export function ago(at: number, now: number): string {
    const passed = Math.max(0, now - at)
    if (passed < MINUTE) return 'just now'
    if (passed < HOUR) return `${Math.floor(passed / MINUTE)} min ago`
    if (passed < DAY) return `${Math.floor(passed / HOUR)} h ago`
    const days = Math.floor(passed / DAY)
    return days === 1 ? 'yesterday' : `${days} days ago`
}

export type CacheState = 'cached' | 'changed' | 'waiting' | 'uncached' | 'unknown'

export function cacheState(rehearsed: Rehearsed | undefined): CacheState {
    switch (rehearsed?.cache) {
        case 'hit':
            return 'cached'
        case 'miss':
            return 'changed'
        case 'after-dependencies':
            return 'waiting'
        case 'off':
            return 'uncached'
        case undefined:
        default:
            return 'unknown'
    }
}

export function lastRun(rehearsed: Rehearsed | undefined, now: number): string {
    const last = rehearsed?.lastRun
    if (!last) return ''
    return `${seconds(last.durationMs)}, ${ago(last.at, now)}`
}

export function description(rehearsed: Rehearsed | undefined, now: number): string {
    const ran = lastRun(rehearsed, now)
    return cacheState(rehearsed) === 'cached' ? ['cached', ran].filter(Boolean).join(' · ') : ran
}

export function summary(report: Report): string {
    const ran = report.tasks.filter((task) => task.status !== null)
    const cached = ran.filter((task) => task.status === 'cached')
    const failed = ran.find((task) => task.status === 'failed')?.task
    const saved = cached.reduce((total, task) => total + (task.savedMs ?? 0), 0)
    if (failed) return `$(error) ${failed} failed`
    if (ran.some((task) => task.status === 'stopped')) {
        return '$(debug-stop) run stopped'
    }
    const parts = [`${ran.length} ${ran.length === 1 ? 'task' : 'tasks'}`]
    if (cached.length > 0) parts.push(`${cached.length} cached`, `saved ${seconds(saved)}`)
    return `$(check) ${parts.join(', ')}`
}

export const escapeMarkdown = (text: string): string => text.replaceAll(/[!-/:-@[-`{-~]/g, '\\$&')

export function tooltip(
    name: string,
    task: Pick<Task, 'command' | 'description'>,
    note: string,
): string {
    const parts = [`**${escapeMarkdown(name)}**`]
    if (task.description) parts.push(escapeMarkdown(task.description))
    if (task.command) parts.push(`\`\`\`sh\n${task.command}\n\`\`\``)
    if (note) parts.push(note)
    return parts.join('\n\n')
}
