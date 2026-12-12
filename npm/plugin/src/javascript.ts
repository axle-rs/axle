import { existsSync, readFileSync } from 'node:fs'
import { join, posix, win32 } from 'node:path'

import type { Project, Settings, Task, TaskSettings } from './protocol.ts'

export type PackageManager = 'npm' | 'pnpm' | 'yarn' | 'bun' | 'nub' | 'aube'

export interface PackageJson {
    name?: string
    version?: string
    scripts?: Record<string, string>
    [key: string]: unknown
}

export interface Tool {
    name: string | false
    command: string | string[]
    scripts?: string[]
    settings?: TaskSettings
}

const MANAGERS: PackageManager[] = ['npm', 'pnpm', 'yarn', 'bun', 'nub', 'aube']

const LOCKFILES: [string, PackageManager][] = [
    ['aube-lock.yaml', 'aube'],
    ['nub.lock', 'nub'],
    ['pnpm-lock.yaml', 'pnpm'],
    ['bun.lock', 'bun'],
    ['bun.lockb', 'bun'],
    ['yarn.lock', 'yarn'],
    ['package-lock.json', 'npm'],
]

const EXEC: Record<PackageManager, string> = {
    pnpm: 'pnpm exec',
    npm: 'npx --no --',
    yarn: 'yarn',
    bun: 'bunx',
    nub: 'nubx',
    aube: 'aube exec',
}

export const CONFIG_EXTENSIONS = ['ts', 'mts', 'cts', 'js', 'mjs', 'cjs']

export const PACKAGE_FILES = [
    '**/package.json',
    'pnpm-workspace.yaml',
    'aube-workspace.yaml',
    '.yarnrc.yml',
    ...LOCKFILES.map(([file]) => file),
]

export function packageJson(root: string, folder: string): PackageJson | undefined {
    try {
        const found: unknown = JSON.parse(readFileSync(join(root, folder, 'package.json'), 'utf8'))
        return found !== null && typeof found === 'object' && !Array.isArray(found)
            ? (found as PackageJson)
            : undefined
    } catch {
        return undefined
    }
}

export function hasDependency(root: string, folder: string, name: string): boolean {
    const manifest = packageJson(root, folder)
    return ['dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies'].some(
        (field) => {
            const listed = manifest?.[field]
            return listed !== null && typeof listed === 'object' && name in listed
        },
    )
}

const named = (value: unknown) => {
    const name = typeof value === 'string' ? value.split('@')[0] : undefined
    return MANAGERS.find((manager) => manager === name)
}

export function packageManager(root: string): PackageManager {
    const manifest = packageJson(root, '.')
    const engines = manifest?.['devEngines'] as { packageManager?: unknown } | undefined
    const declared = [engines?.packageManager]
        .flat()
        .map((engine) => (engine as { name?: unknown } | undefined)?.name)
    return (
        [...declared, manifest?.['packageManager']].map(named).find((manager) => manager) ??
        LOCKFILES.find(([file]) => existsSync(join(root, file)))?.[1] ??
        (existsSync(join(root, 'aube-workspace.yaml'))
            ? 'aube'
            : existsSync(join(root, 'pnpm-workspace.yaml'))
              ? 'pnpm'
              : 'npm')
    )
}

const modernYarn = (root: string) => {
    const declared = packageJson(root, '.')?.['packageManager']
    const version = typeof declared === 'string' ? declared.split('@')[1] : undefined
    const major = version === undefined ? undefined : majorVersion(version)
    return major === undefined ? existsSync(join(root, '.yarnrc.yml')) : major >= 2
}

const DEPENDENCY_FIELDS = ['dependencies', 'devDependencies', 'optionalDependencies']

const binaries = (root: string, folder: string, dependency: string): string[] => {
    const found = [folder, '.']
        .map((place) => packageJson(root, join(place, 'node_modules', dependency)))
        .find((manifest) => manifest !== undefined)
    const bin = found?.['bin']
    if (typeof bin === 'string') return [dependency.split('/').at(-1) ?? dependency]
    return bin !== null && typeof bin === 'object' ? Object.keys(bin) : []
}

const provides = (root: string, folder: string, tool: string) => {
    if (existsSync(join(root, folder, 'node_modules', '.bin', tool))) return true
    const manifest = packageJson(root, folder)
    return DEPENDENCY_FIELDS.flatMap((field) => {
        const listed = manifest?.[field]
        return listed !== null && typeof listed === 'object' ? Object.keys(listed) : []
    }).some(
        (dependency) =>
            dependency.split('/').at(-1) === tool ||
            binaries(root, folder, dependency).includes(tool),
    )
}

export function exec(root: string, command: string, folder = '.'): string {
    const manager = packageManager(root)
    const tool = command.trim().split(/\s+/)[0] ?? ''
    const fromRoot =
        manager === 'yarn' &&
        posix.normalize(folder.replaceAll('\\', '/')) !== '.' &&
        modernYarn(root) &&
        !provides(root, folder, tool)
    return `${fromRoot ? 'yarn run -T' : EXEC[manager]} ${command}`
}

export function findConfig(
    root: string,
    folder: string,
    base: string,
    extensions = CONFIG_EXTENSIONS,
): string | undefined {
    return extensions
        .map((extension) => `${base}.${extension}`)
        .find((file) => existsSync(join(root, folder, file)))
}

export function readOption(text: string, key: string): string | null | undefined {
    const set = new RegExp(`(?<![\\w$.])${key}\\s*:`, 'g')
    const quoted = `(['"\`])([^'"\`$\\\\]*)\\1`
    const here = `(?:path\\.)?(?:resolve|join)\\(\\s*(?:__dirname|import\\.meta\\.dirname)\\s*,\\s*${quoted}\\s*\\)`
    const literal = new RegExp(
        `(?<![\\w$.])${key}\\s*:\\s*(?:${quoted}|${here.replace('\\1', '\\3')})\\s*[,}\\n]`,
        'g',
    )
    const uses = [...text.matchAll(set)].length
    if (uses === 0) return undefined
    const literals = [...text.matchAll(literal)].map((match) => match[2] ?? match[4] ?? '')
    const [first = ''] = literals
    return literals.length === uses && new Set(literals).size === 1 && first !== '' ? first : null
}

export function outputGlob(folder: string, path: string): string | undefined {
    if (win32.isAbsolute(path)) return undefined
    const inRepository = posix.relative('.', posix.join(folder, path.replaceAll('\\', '/')))
    const inProject = posix.relative(folder, inRepository)
    if (inProject.split('/').every((part) => part === '..' || part === '')) return undefined
    if (inRepository.startsWith('..')) return undefined
    return inProject.startsWith('..') ? `{root}/${inRepository}/**` : `${inProject}/**`
}

export function outputsFrom(
    folder: string,
    config: string,
    key: string,
    fallback: string,
): string[] | undefined {
    const path = readOption(config, key)
    if (path === null) return undefined
    const output = outputGlob(folder, path ?? fallback)
    return output ? [output] : undefined
}

export function taskName(settings: Settings, key: string, fallback: string): string | false {
    const name = settings[key] ?? fallback
    if (name === false || (typeof name === 'string' && name.trim() !== '')) return name
    throw new Error(
        `the setting ${key} has to be a task name or false, not ${JSON.stringify(name)}`,
    )
}

const words = (line: string) => line.trim().split(/\s+/).join(' ')

export function toolTask(root: string, project: Project, tool: Tool): Task[] {
    if (tool.name === false) return []
    const steps = [tool.command].flat()
    const script = packageJson(root, project.folder)?.scripts?.[tool.name]
    const same = [steps.join(' && '), ...(tool.scripts ?? [])].map(words)
    if (typeof script === 'string' && !same.includes(words(script))) return []
    return [
        {
            project: project.name,
            name: tool.name,
            command: steps.map((step) => exec(root, step, project.folder)).join(' && '),
            ...(tool.settings ? { settings: tool.settings } : {}),
        },
    ]
}

const VERSIONED = ['dependencies', 'devDependencies', 'optionalDependencies']

export function majorVersion(range: string): number | undefined {
    const found = /^\s*[\^~=v]*(\d+)(?:\.|\s|$)/.exec(range)
    return found ? Number(found[1]) : undefined
}

export function withVersions(text: string, versions: Record<string, string>): string {
    const manifest = JSON.parse(text) as Record<string, unknown>
    let changed = false
    for (const field of VERSIONED) {
        const listed = manifest[field]
        if (listed === null || typeof listed !== 'object') continue
        const dependencies = listed as Record<string, unknown>
        for (const [name, version] of Object.entries(versions)) {
            const current = dependencies[name]
            if (typeof current !== 'string' || current === version) continue
            if (majorVersion(current) === undefined) continue
            dependencies[name] = version
            changed = true
        }
    }
    if (!changed) return text
    const indent = /^([ \t]+)"/m.exec(text)?.[1] ?? '  '
    const newline = text.includes('\r\n') ? '\r\n' : '\n'
    const written = JSON.stringify(manifest, null, indent).replaceAll('\n', newline)
    return /\r?\n$/.test(text) ? written + newline : written
}
