import { definePlugin, type DescribedProject, type SyncedFile } from '@axle-rs/plugin'

type Format = 'github' | 'gitlab' | 'bitbucket'

export type Settings = {
    format?: Format | Format[]
    default?: string[]
    projects?: Record<string, string[]>
    folders?: Record<string, string[]>
    tags?: Record<string, string[]>
    tagPrefix?: string | false
}

const PATHS: Record<Format, string> = {
    github: '.github/CODEOWNERS',
    gitlab: 'CODEOWNERS',
    bitbucket: '.bitbucket/CODEOWNERS',
}

const HEADER = [
    "# Written by Axle's owners plugin from [plugins.owners] in axle.toml.",
    "# Don't edit it: change the settings, then run axle sync.",
]

const TAG_PREFIX = 'owner:'

const isFormat = (found: unknown): found is Format =>
    typeof found === 'string' && Object.hasOwn(PATHS, found)

const formats = (format: unknown): Format[] => {
    const chosen: unknown[] = format === undefined ? ['github'] : [format].flat()
    const wrong = chosen.find((found) => !isFormat(found))
    if (wrong !== undefined) {
        throw new Error(
            `format ${JSON.stringify(wrong)} isn't one the owners plugin writes: use github, gitlab or bitbucket`,
        )
    }
    return [...new Set(chosen.filter(isFormat))]
}

const isOwnerList = (value: unknown): value is string[] =>
    Array.isArray(value) && value.every((owner) => typeof owner === 'string' && /^\S+$/.test(owner))

const owners = (value: unknown, where: string): string[] => {
    if (!isOwnerList(value)) {
        throw new Error(`${where} must be a list of owners, such as ["@acme/web"]`)
    }
    return value
}

const table = (value: unknown, key: string): Record<string, string[]> => {
    if (value === undefined) return {}
    if (typeof value !== 'object' || value === null || Array.isArray(value)) {
        throw new Error(`${key} must be a table of owners, such as ${key}.web = ["@acme/web"]`)
    }
    return Object.fromEntries(
        Object.entries(value).map(([name, found]) => [name, owners(found, `${key}.${name}`)]),
    )
}

const folder = (path: string) =>
    path
        .replaceAll('\\', '/')
        .replace(/^(\.\/)+/, '')
        .replace(/\/+$/, '')
        .replace(/^\.$/, '')

const pattern = (path: string) => (path === '' ? '*' : `/${path.replaceAll(' ', '\\ ')}/`)

const depth = (path: string) => (path === '' ? 0 : path.split('/').length)

const SETTINGS = ['format', 'default', 'projects', 'folders', 'tags', 'tagPrefix']

export function codeowners(projects: DescribedProject[], settings: Settings): string {
    const misspelled = Object.keys(settings).find((key) => !SETTINGS.includes(key))
    if (misspelled !== undefined) {
        throw new Error(
            `${misspelled} isn't a setting of the owners plugin: the settings are ${SETTINGS.join(', ')}`,
        )
    }
    const byProject = table(settings.projects, 'projects')
    const byFolder = table(settings.folders, 'folders')
    const byTag = table(settings.tags, 'tags')
    const prefix = settings.tagPrefix ?? TAG_PREFIX
    if (prefix !== false && (typeof prefix !== 'string' || prefix === '')) {
        throw new Error('tagPrefix must be text such as "owner:", or false')
    }
    const known = new Set(projects.map((project) => project.name))
    const unknown = Object.keys(byProject).find((name) => !known.has(name))
    if (unknown !== undefined) {
        throw new Error(`projects.${unknown} names a project Axle doesn't know`)
    }
    const rules = new Map<string, string[]>()
    if (settings.default !== undefined) rules.set('', owners(settings.default, 'default'))
    for (const [path, found] of Object.entries(byFolder)) rules.set(folder(path), found)
    for (const project of projects) {
        const path = folder(project.folder)
        const named =
            prefix === false
                ? []
                : project.tags
                      .filter((tag) => tag.startsWith(prefix) && tag.length > prefix.length)
                      .map((tag) => tag.slice(prefix.length))
        const tagged = [...new Set([...project.tags.flatMap((tag) => byTag[tag] ?? []), ...named])]
        const chosen =
            byProject[project.name] ??
            (Object.hasOwn(byFolder, path) || tagged.length === 0 ? undefined : tagged)
        if (chosen !== undefined) rules.set(path, chosen)
    }
    const lines = [...rules]
        .filter(([, found]) => found.length > 0)
        .toSorted(([one], [other]) => depth(one) - depth(other) || (one < other ? -1 : 1))
        .map(([path, found]) => [pattern(path), found.join(' ')] as const)
    const width = Math.max(0, ...lines.map(([shown]) => shown.length))
    return [
        ...HEADER,
        '',
        ...lines.map(([shown, found]) => `${shown.padEnd(width)}  ${found}`),
        '',
    ].join('\n')
}

export default definePlugin<Settings>({
    sync: (projects, { settings }): SyncedFile[] => {
        const contents = codeowners(projects, settings)
        return formats(settings.format).map((format) => ({ path: PATHS[format], contents }))
    },
})
