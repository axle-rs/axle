import { isAbsolute, normalize, sep } from 'node:path'

export type Run = { kind: 'run'; id: number; dryRun: boolean; args: string[] }
export type Open = { kind: 'open'; file: string }
export type Add = { kind: 'add'; id: number; plugin: string }
export type Request = Run | Open | Add

const PLUGIN = /^[a-z0-9][a-z0-9-]*$/u

const CSP = /<meta\s+http-equiv="Content-Security-Policy"[^>]*>/u

const isRecord = (value: unknown): value is Record<string, unknown> =>
    typeof value === 'object' && value !== null

export function request(message: unknown): Request | undefined {
    if (!isRecord(message)) return undefined
    if (message['kind'] === 'open' && typeof message['file'] === 'string') {
        return { kind: 'open', file: message['file'] }
    }
    if (
        message['kind'] === 'add' &&
        typeof message['id'] === 'number' &&
        typeof message['plugin'] === 'string' &&
        PLUGIN.test(message['plugin'])
    ) {
        return { kind: 'add', id: message['id'], plugin: message['plugin'] }
    }
    const { id, dryRun, args } = message
    if (
        message['kind'] !== 'run' ||
        typeof id !== 'number' ||
        typeof dryRun !== 'boolean' ||
        !Array.isArray(args) ||
        !args.every((arg) => typeof arg === 'string') ||
        args[0] !== 'generate'
    ) {
        return undefined
    }
    return { kind: 'run', id, dryRun, args }
}

export function runArguments(run: Run): string[] {
    return [...run.args, ...(run.dryRun ? ['--dry-run'] : []), '--json']
}

export function inside(file: string): string | undefined {
    const relative = normalize(file)
    return isAbsolute(relative) || relative === '..' || relative.startsWith(`..${sep}`)
        ? undefined
        : relative
}

export function hosted(page: string, nonce: string, source: string): string {
    const policy = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline' ${source}; script-src 'nonce-${nonce}';">`
    const bridge = `<script nonce="${nonce}">
const vscode = acquireVsCodeApi()
window.axleHost = { post: (message) => vscode.postMessage(message) }
window.addEventListener('message', (event) => window.axleForm?.receive(event.data))
</script>`
    return page
        .replace(CSP, policy)
        .replaceAll('<script', `<script nonce="${nonce}"`)
        .replace('<!-- HOST -->', bridge)
}

export function listed(json: unknown): { kind: 'generators'; generators: unknown[] } | undefined {
    if (!isRecord(json) || !Array.isArray(json['generators'])) return undefined
    return { kind: 'generators', generators: json['generators'] }
}

export const NEEDS_NEWER_AXLE =
    'The Generate form needs Axle 0.2.0 or later. Update @axle-rs/axle in this repository, then try again.'

export const tooOld = (message: string) => message.includes("'--html'")
