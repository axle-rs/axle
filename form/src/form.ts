type Kind = 'text' | 'choice' | 'choices' | 'yes-no'

export interface Variable {
    name: string
    prompt: string
    help: string | null
    kind: Kind
    default: string | null
    choices: string[] | null
    titles?: Record<string, string>
    pattern: string | null
    group: string | null
    advanced: boolean
    when: Record<string, string[]>
}

type Origin =
    | { kind: 'builtIn' }
    | { kind: 'repository' }
    | { kind: 'plugin'; plugin: string; title?: string | null }
    | { kind: 'notAdded'; plugin: string; about: string; official: boolean }

export interface Generator {
    name: string
    description: string
    origin: Origin
    variables: Variable[]
    folder: 'required' | 'optional' | 'none'
    creates?: 'app' | 'package' | null
    starters: { name: string; title: string; generator?: boolean }[]
}

export interface FormData {
    repository: string
    generators: Generator[]
}

export interface Filled {
    values: Record<string, string>
    folder: string
    starter: string
}

interface Change {
    file: string
    created: boolean
    diff: string
    contents?: string | null
}

export interface Planned {
    dryRun: boolean
    changes?: Change[]
    command?: string[]
    template?: string
    copy?: string
    folder?: string | null
    from?: string
    to?: string | null
    next?: string[]
}

interface Group {
    key: string
    title: string
    origin: Origin
    generators: Generator[]
}

interface Section {
    title: string
    advanced: boolean
    variables: Variable[]
}

type Control = 'switch' | 'pills' | 'segmented' | 'select' | 'text'

export interface Folder {
    folder: string
    files: { file: string; name: string; created: boolean }[]
}

export const YES = 'true'
export const NO = 'false'
const NAME = 'name'
const OPTIONS = 'Options'
const ADVANCED = 'Advanced'
const SEGMENTS = 4
const SEGMENT_LETTERS = 40
const RANKS: Record<Origin['kind'], number> = { repository: 0, plugin: 1, builtIn: 2, notAdded: 3 }
const SCRIPT = /\.(?:[cm]?[jt]sx?|css|scss|less|vue|svelte|astro|rs|kt|java|go|cs)$/u
const HASH = /(?:\.(?:ya?ml|toml|py|sh|rb)|(?:^|\/)(?:Dockerfile|\.\w*ignore))$/u
const JSON_FILE = /\.json[c5]?$/u
const KEYWORDS = new Set(
    (
        'import export from default const let var function return async await type interface ' +
        'if else for while new class extends implements satisfies typeof as of in true false ' +
        'null undefined this throw try catch FROM RUN COPY WORKDIR USER EXPOSE CMD ENV ARG'
    ).split(' '),
)
const TOKEN =
    /\/\/[^\n]*|\/\*[\s\S]*?\*\/|(?<!\S)#[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`|\b\d+(?:\.\d+)?\b|[A-Za-z_$][\w$-]*/gu
const NEXT = /[ \t]*(\S)/uy

export const split = (value: string) =>
    value
        .split(',')
        .map((part) => part.trim())
        .filter((part) => part !== '')

const official = (origin: Origin) => origin.kind === 'notAdded' && origin.official

const rank = (origin: Origin) =>
    RANKS[origin.kind] + (origin.kind === 'notAdded' && !official(origin) ? 1 : 0)

function grouped(origin: Origin) {
    if (origin.kind === 'plugin') {
        return { key: `plugin:${origin.plugin}`, title: origin.title ?? origin.plugin }
    }
    if (origin.kind === 'repository') return { key: origin.kind, title: 'This repository' }
    if (origin.kind === 'builtIn') return { key: origin.kind, title: 'Built in' }
    return official(origin)
        ? { key: 'notAdded:official', title: 'Official plugins you can add' }
        : { key: 'notAdded:community', title: 'Community plugins you can add' }
}

export function groups(generators: Generator[]): Group[] {
    const found: Map<string, Group> = new Map()
    for (const generator of generators) {
        const { origin } = generator
        const { key, title } = grouped(origin)
        const group = found.get(key) ?? { key, title, origin, generators: [] }
        group.generators.push(generator)
        found.set(key, group)
    }
    return [...found.values()].toSorted(
        (one, other) =>
            rank(one.origin) - rank(other.origin) || one.title.localeCompare(other.title),
    )
}

export const shortName = (generator: Generator) =>
    generator.origin.kind === 'plugin'
        ? generator.name.slice(generator.origin.plugin.length + 1)
        : generator.name

export function matching(generators: Generator[], query: string) {
    const words = query.toLowerCase().split(/\s+/u).filter(Boolean)
    return generators.filter((generator) => {
        const text = `${generator.name} ${generator.description}`.toLowerCase()
        return words.every((word) => text.includes(word))
    })
}

export const unset = (variable: Variable) =>
    variable.default ?? (variable.kind === 'yes-no' ? NO : '')

export function initial(generator: Generator): Filled {
    const values: Record<string, string> = {}
    for (const variable of generator.variables) values[variable.name] = unset(variable)
    return { values, folder: '', starter: '' }
}

export function visible(variable: Variable, values: Record<string, string>) {
    return Object.entries(variable.when).every(([name, wanted]) => {
        const given = split(values[name] ?? '')
        return wanted.some((value) => given.includes(value))
    })
}

export function problem(variable: Variable, value: string): string | undefined {
    const choices = variable.choices ?? []
    if (variable.kind === 'yes-no') {
        return value === YES || value === NO ? undefined : 'Choose yes or no.'
    }
    if (variable.kind === 'choices') {
        const chosen = split(value)
        const unknown = chosen.find((choice) => !choices.includes(choice))
        if (unknown !== undefined) return `${unknown} isn't one of the choices.`
        const twice = chosen.find((choice, index) => chosen.indexOf(choice) !== index)
        return twice === undefined ? undefined : `${twice} is chosen twice.`
    }
    if (value.trim() === '') return 'Fill this in.'
    if (variable.kind === 'choice' && !choices.includes(value)) {
        return `Choose one of ${choices.join(', ')}.`
    }
    if (variable.pattern !== null && !new RegExp(`^(?:${variable.pattern})$`, 'u').test(value)) {
        return "This value doesn't have the form it needs."
    }
    return undefined
}

export function problems(generator: Generator, filled: Filled): Record<string, string> {
    const found: Record<string, string> = {}
    for (const variable of generator.variables) {
        if (!visible(variable, filled.values)) continue
        const reason = problem(variable, filled.values[variable.name] ?? '')
        if (reason !== undefined) found[variable.name] = reason
    }
    if (generator.folder === 'required' && filled.folder.trim() === '') {
        found['--folder'] = 'Give the folder it goes to.'
    }
    return found
}

export function sections(generator: Generator): Section[] {
    const found: Map<string, Section> = new Map()
    const advanced: Variable[] = []
    for (const variable of generator.variables) {
        if (variable.advanced) {
            advanced.push(variable)
            continue
        }
        const title = variable.group ?? OPTIONS
        const section = found.get(title) ?? { title, advanced: false, variables: [] }
        section.variables.push(variable)
        found.set(title, section)
    }
    const listed = [...found.values()]
    if (advanced.length > 0) listed.push({ title: ADVANCED, advanced: true, variables: advanced })
    return listed
}

export const title = (variable: Variable, choice: string) => variable.titles?.[choice] ?? choice

export function control(variable: Variable): Control {
    if (variable.kind === 'yes-no') return 'switch'
    if (variable.kind === 'choices') return 'pills'
    if (variable.kind === 'text') return 'text'
    const choices = (variable.choices ?? []).map((choice) => title(variable, choice))
    const letters = choices.join('').length
    return choices.length <= SEGMENTS && letters <= SEGMENT_LETTERS ? 'segmented' : 'select'
}

export function args(generator: Generator, filled: Filled, options: { short?: boolean } = {}) {
    if (generator.origin.kind === 'notAdded') return ['generate', generator.name, '--add']
    const listed = ['generate', generator.name]
    for (const variable of generator.variables) {
        if (!visible(variable, filled.values)) continue
        const value = filled.values[variable.name] ?? ''
        if (options.short === true && value === unset(variable)) continue
        if (variable.name === NAME && value !== '' && !value.startsWith('-')) {
            listed.splice(2, 0, value)
            continue
        }
        listed.push('--set', `${variable.name}=${value}`)
    }
    if (generator.folder !== 'none' && filled.folder.trim() !== '') {
        listed.push('--folder', filled.folder.trim())
    }
    if (filled.starter !== '' && generator.starters.some(({ name }) => name === filled.starter)) {
        listed.push('--with', filled.starter)
    }
    return listed
}

export const shell = (words: string[]) =>
    ['axle', ...words]
        .map((word) =>
            /^[\w@%+=:,./#-]+$/u.test(word) ? word : `"${word.replaceAll('"', '\\"')}"`,
        )
        .join(' ')

export function tree(changes: Change[]): Folder[] {
    const found: Map<string, Folder> = new Map()
    for (const change of changes) {
        const at = change.file.lastIndexOf('/')
        const folder = at < 0 ? '' : change.file.slice(0, at)
        const entry = found.get(folder) ?? { folder, files: [] }
        entry.files.push({
            file: change.file,
            name: change.file.slice(at + 1),
            created: change.created,
        })
        found.set(folder, entry)
    }
    return [...found.values()]
}

export function described(planned: Planned): string[] {
    const lines: string[] = []
    if (planned.command) lines.push(`Runs ${planned.command.join(' ')}`)
    if (planned.template) lines.push(`Copies the ${planned.template} template`)
    if (planned.copy) lines.push(`Copies ${planned.copy}`)
    if (planned.folder) lines.push(`Into ${planned.folder}`)
    if (planned.from) {
        lines.push(
            planned.to ? `Moves ${planned.from} to ${planned.to}` : `Removes ${planned.from}`,
        )
    }
    return lines
}

export const escape = (text: string) =>
    text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')

export function highlight(text: string, file: string) {
    const script = SCRIPT.test(file)
    const hash = HASH.test(file)
    const json = JSON_FILE.test(file)
    if (!script && !hash && !json) return escape(text)
    let html = ''
    let last = 0
    for (const match of text.matchAll(TOKEN)) {
        const token = match[0]
        const at = match.index
        NEXT.lastIndex = at + token.length
        const after = NEXT.exec(text)?.[1]
        let kind = ''
        if (token.startsWith('//') || token.startsWith('/*')) kind = script ? 'comment' : ''
        else if (token.startsWith('#')) kind = hash ? 'comment' : ''
        else if (/^["'`]/u.test(token)) kind = after === ':' && !script ? 'key' : 'string'
        else if (/^\d/u.test(token)) kind = 'number'
        else if (
            hash &&
            after === ':' &&
            /^[\s-]*$/u.test(text.slice(text.lastIndexOf('\n', at) + 1, at))
        )
            kind = 'key'
        else if (script && KEYWORDS.has(token)) kind = 'keyword'
        else if (hash && /^[A-Z]+$/u.test(token) && KEYWORDS.has(token)) kind = 'keyword'
        if (kind === '' && !token.startsWith('#') && !token.startsWith('/')) continue
        html += escape(text.slice(last, at))
        html += kind === '' ? escape(token) : `<span class="${kind}">${escape(token)}</span>`
        last = at + token.length
    }
    return html + escape(text.slice(last))
}

export function diffLines(diff: string) {
    return diff
        .split('\n')
        .map((line) => {
            const kind = line.startsWith('+') ? 'added' : line.startsWith('-') ? 'removed' : ''
            return kind === '' ? escape(line) : `<span class="${kind}">${escape(line)}</span>`
        })
        .join('\n')
}
