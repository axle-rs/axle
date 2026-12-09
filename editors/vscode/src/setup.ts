export type Manager = 'pnpm' | 'npm' | 'yarn' | 'bun'

export type Step = { command: string; args: string[] }

const LOCKFILES: [string, Manager][] = [
    ['pnpm-lock.yaml', 'pnpm'],
    ['bun.lock', 'bun'],
    ['bun.lockb', 'bun'],
    ['yarn.lock', 'yarn'],
    ['package-lock.json', 'npm'],
]

const FIELDS = ['dependencies', 'devDependencies', 'optionalDependencies'] as const

export type Manifest = Partial<Record<(typeof FIELDS)[number], Record<string, unknown>>> & {
    packageManager?: string
}

const isObject = (value: unknown): value is Record<string, unknown> =>
    typeof value === 'object' && value !== null && !Array.isArray(value)

export function readManifest(text: string): Manifest | undefined {
    const parsed: unknown = JSON.parse(text)
    if (!isObject(parsed)) return undefined
    const manifest: Manifest = {}
    if (typeof parsed['packageManager'] === 'string')
        manifest.packageManager = parsed['packageManager']
    for (const field of FIELDS) {
        const listed = parsed[field]
        if (isObject(listed)) manifest[field] = listed
    }
    return manifest
}

export function packageManager(manifest: Manifest, files: string[]): Manager {
    const named = manifest.packageManager?.split('@')[0]
    if (named === 'pnpm' || named === 'npm' || named === 'yarn' || named === 'bun') return named
    return LOCKFILES.find(([file]) => files.includes(file))?.[1] ?? 'npm'
}

export function needsSetup(manifest: Manifest | undefined, files: string[]): boolean {
    if (!manifest || files.includes('axle.toml')) return false
    return !FIELDS.some((field) => manifest[field]?.['@axle-rs/axle'])
}

const ONE_OFF: Record<Manager, Step> = {
    pnpm: { command: 'pnpm', args: ['dlx', '@axle-rs/axle', 'init'] },
    npm: { command: 'npx', args: ['--yes', '@axle-rs/axle', 'init'] },
    yarn: { command: 'yarn', args: ['dlx', '@axle-rs/axle', 'init'] },
    bun: { command: 'bunx', args: ['@axle-rs/axle', 'init'] },
}

export function steps(manager: Manager, binary: string | undefined): [Step, Step] {
    const init = binary ? { command: binary, args: ['init'] } : ONE_OFF[manager]
    return [init, { command: manager, args: ['install'] }]
}
