import {
    args,
    control,
    described,
    diffLines,
    groups,
    highlight,
    initial,
    matching,
    problems,
    sections,
    shell,
    shortName,
    split,
    title,
    tree,
    unset,
    visible,
    NO,
    YES,
} from './form.ts'
import type { Filled, FormData, Generator, Planned, Variable } from './form.ts'

interface Host {
    post(message: unknown): void
}

type Received =
    | { kind: 'result'; id: number; ok: boolean; json?: Planned; error?: string; hint?: string }
    | { kind: 'added'; id: number; ok: boolean; error?: string; hint?: string }
    | { kind: 'theme'; theme: string }
    | { kind: 'generators'; generators: Generator[] }

const PREVIEW_DELAY = 300
const FILE =
    '<svg viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/></svg>'
const KINDS: Record<string, string> = {
    ts: 'script',
    tsx: 'script',
    mts: 'script',
    cts: 'script',
    js: 'code',
    jsx: 'code',
    mjs: 'code',
    cjs: 'code',
    css: 'style',
    scss: 'style',
    json: 'data',
    toml: 'data',
    yaml: 'data',
    yml: 'data',
    md: 'text',
    mdx: 'text',
    astro: 'markup',
    vue: 'markup',
    svelte: 'markup',
    html: 'markup',
}
const TOAST_TIME = 2600

const element = (id: string) => {
    const found = document.getElementById(id)
    if (!found) throw new Error(`the page has no #${id}`)
    return found
}

const data = JSON.parse(element('form-data').textContent) as FormData
const host = (window as unknown as { axleHost?: Host }).axleHost
const list = element('list')
const form = element('form')
const treeView = element('tree')
const code = element('code')
const codeName = element('code-name')
const gutter = element('gutter')
const codeBox = element('code-box')
const counts = element('counts')
const command = element('command')
const search = element('search') as HTMLInputElement
const generateButton = element('generate') as HTMLButtonElement

const filledByName: Map<string, Filled> = new Map()
let current = groups(data.generators)[0]?.generators[0] as Generator
let planned: Planned | undefined
let chosenFile = ''
let asked = 0
let running = false
let previewing = 0
let timer: ReturnType<typeof setTimeout> | undefined
const touched: Set<string> = new Set()
const collapsed: Set<string> = new Set(['notAdded:official', 'notAdded:community'])

function make(
    tag: string,
    attributes: Record<string, string | boolean | undefined> = {},
    children: (Node | string)[] = [],
) {
    const made = document.createElement(tag)
    for (const [name, value] of Object.entries(attributes)) {
        if (value === undefined || value === false) continue
        if (name === 'text') made.textContent = String(value)
        else made.setAttribute(name, value === true ? '' : value)
    }
    made.append(...children)
    return made
}

function toast(text: string) {
    const shown = element('toast')
    element('toast-text').textContent = text
    shown.dataset['shown'] = 'true'
    setTimeout(() => {
        shown.dataset['shown'] = 'false'
    }, TOAST_TIME)
}

function themed(theme: string) {
    document.documentElement.dataset['theme'] = theme === 'light' ? 'light' : 'dark'
}

function fromEditor() {
    const classes = document.body.classList
    if (classes.contains('vscode-light') || classes.contains('vscode-high-contrast-light')) {
        themed('light')
    } else if (classes.contains('vscode-dark') || classes.contains('vscode-high-contrast')) {
        themed('dark')
    }
}

function followTheme() {
    if (!document.documentElement.dataset['theme']) {
        themed(matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark')
    }
    fromEditor()
    new MutationObserver(fromEditor).observe(document.body, { attributeFilter: ['class'] })
}

function fileIcon(name: string) {
    const dot = name.lastIndexOf('.')
    const extension = dot < 0 ? '' : name.slice(dot + 1).toLowerCase()
    const icon = make('span', {
        class: 'kind',
        'data-kind': KINDS[extension] ?? 'other',
        'aria-hidden': 'true',
    })
    icon.innerHTML = FILE
    return icon
}

const filled = () => {
    const found = filledByName.get(current.name) ?? initial(current)
    filledByName.set(current.name, found)
    return found
}

function drawList() {
    const shown = matching(data.generators, search.value)
    list.replaceChildren()
    if (shown.length === 0) {
        list.append(make('p', { class: 'empty', text: 'No generator matches.' }))
        return
    }
    const searching = search.value.trim() !== ''
    for (const group of groups(shown)) {
        const open = searching || !collapsed.has(group.key)
        const header = make(
            'button',
            { type: 'button', class: 'group', 'aria-expanded': String(open), disabled: searching },
            [
                make('span', { class: 'chevron', 'aria-hidden': 'true' }),
                make('span', { class: 'title', text: group.title }),
                make('span', { class: 'count', text: String(group.generators.length) }),
            ],
        )
        header.addEventListener('click', () => {
            if (open) collapsed.add(group.key)
            else collapsed.delete(group.key)
            drawList()
        })
        list.append(header)
        if (!open) continue
        for (const generator of group.generators) {
            const button = make('button', {
                type: 'button',
                class: 'generator',
                title: generator.description,
                'aria-current': generator.name === current.name ? 'true' : undefined,
                text: shortName(generator),
            })
            button.addEventListener('click', () => choose(generator))
            list.append(button)
        }
    }
}

function choose(generator: Generator) {
    current = generator
    planned = undefined
    chosenFile = ''
    touched.clear()
    drawList()
    drawForm()
    refresh()
}

function field(variable: Variable) {
    const values = filled().values
    const id = `variable-${variable.name}`
    const problemLine = make('p', { class: 'problem', id: `${id}-problem` })
    const help = variable.help
        ? make('p', { class: 'help', id: `${id}-help`, text: variable.help })
        : undefined
    const describedBy = [help ? `${id}-help` : '', `${id}-problem`].filter(Boolean).join(' ')
    const kind = control(variable)
    const value = values[variable.name] ?? unset(variable)
    let input: HTMLElement
    const set = (next: string) => {
        values[variable.name] = next
        touched.add(variable.name)
        changed()
    }
    if (kind === 'switch') {
        const box = make('input', {
            type: 'checkbox',
            id,
            'aria-describedby': describedBy,
        }) as HTMLInputElement
        box.checked = value === YES
        box.addEventListener('change', () => set(box.checked ? YES : NO))
        input = make('label', { class: 'switch' }, [
            box,
            make('span', { class: 'track', 'aria-hidden': 'true' }),
            make('span', { class: 'label', text: variable.prompt }),
        ])
    } else if (kind === 'pills') {
        const chosen = new Set(split(value))
        input = make('div', {
            class: 'pills',
            role: 'group',
            'aria-labelledby': `${id}-label`,
            'aria-describedby': describedBy,
        })
        for (const choice of variable.choices ?? []) {
            const button = make('button', {
                type: 'button',
                'aria-pressed': String(chosen.has(choice)),
                text: title(variable, choice),
            })
            button.addEventListener('click', () => {
                if (chosen.has(choice)) chosen.delete(choice)
                else chosen.add(choice)
                button.setAttribute('aria-pressed', String(chosen.has(choice)))
                set((variable.choices ?? []).filter((each) => chosen.has(each)).join(','))
            })
            input.append(button)
        }
    } else if (kind === 'segmented') {
        input = make('div', {
            class: 'segmented',
            role: 'radiogroup',
            'aria-labelledby': `${id}-label`,
            'aria-describedby': describedBy,
        })
        for (const choice of variable.choices ?? []) {
            const button = make('button', {
                type: 'button',
                'aria-pressed': String(choice === value),
                text: title(variable, choice),
            })
            button.addEventListener('click', () => {
                for (const each of input.querySelectorAll('button'))
                    each.setAttribute('aria-pressed', 'false')
                button.setAttribute('aria-pressed', 'true')
                set(choice)
            })
            input.append(button)
        }
    } else if (kind === 'select') {
        const select = make('select', { id, 'aria-describedby': describedBy }) as HTMLSelectElement
        if (!(variable.choices ?? []).includes(value))
            select.append(new Option('Choose…', '', true, true))
        for (const choice of variable.choices ?? [])
            select.append(new Option(title(variable, choice), choice, false, choice === value))
        select.addEventListener('change', () => set(select.value))
        input = select
    } else {
        const text = make('input', {
            type: 'text',
            id,
            class: variable.pattern ? 'text mono' : 'text',
            value,
            placeholder: variable.default ?? '',
            spellcheck: 'false',
            autocomplete: 'off',
            'aria-describedby': describedBy,
        }) as HTMLInputElement
        text.addEventListener('input', () => set(text.value))
        input = text
    }
    const label =
        kind === 'switch'
            ? []
            : [make('label', { class: 'label', id: `${id}-label`, for: id, text: variable.prompt })]
    return make('div', { class: 'field', 'data-variable': variable.name }, [
        ...label,
        input,
        problemLine,
        ...(help ? [help] : []),
    ])
}

function placement() {
    const nodes = []
    const values = filled()
    if (current.starters.length > 0) {
        const select = make('select', { id: 'starter' }) as HTMLSelectElement
        select.append(
            new Option('Empty: a package.json and a source file', '', false, values.starter === ''),
        )
        for (const starter of current.starters)
            select.append(
                new Option(starter.title, starter.name, false, values.starter === starter.name),
            )
        select.addEventListener('change', () => {
            const handed = current.starters.find(
                (starter) => starter.generator === true && starter.name === select.value,
            )
            const generator = data.generators.find((each) => each.name === handed?.name)
            if (generator) {
                choose(generator)
                return
            }
            values.starter = select.value
            changed()
        })
        nodes.push(
            make('div', { class: 'field' }, [
                make('label', { class: 'label', for: 'starter', text: 'Start from' }),
                select,
                make('p', {
                    class: 'help',
                    text: "A framework's own tool, an Axle template or a plugin generator.",
                }),
            ]),
        )
    }
    if (current.folder !== 'none') {
        const input = make('input', {
            type: 'text',
            id: 'folder',
            class: 'text mono',
            value: values.folder,
            placeholder: current.folder === 'required' ? 'packages/name' : 'Picked for you',
            spellcheck: 'false',
            autocomplete: 'off',
            'aria-describedby': 'folder-problem',
        }) as HTMLInputElement
        input.addEventListener('input', () => {
            values.folder = input.value
            touched.add('--folder')
            changed()
        })
        nodes.push(
            make('div', { class: 'field', 'data-variable': '--folder' }, [
                make('label', { class: 'label', for: 'folder', text: 'Folder' }),
                input,
                make('p', { class: 'problem', id: 'folder-problem' }),
                make('p', {
                    class: 'help',
                    text: 'Relative to the repository. Left empty, the generator picks it.',
                }),
            ]),
        )
    }
    return nodes
}

function addPlugin(plugin: string) {
    if (!host) {
        toast('Copy the command and run it in a terminal.')
        return
    }
    asked += 1
    running = true
    generateButton.disabled = true
    note(`Adding the ${plugin} plugin…`, 'working')
    host.post({ kind: 'add', id: asked, plugin })
}

function drawNotAdded(plugin: string, about: string) {
    const button = make('button', {
        type: 'button',
        class: 'button primary add-plugin',
        text: `Add the ${plugin} plugin`,
    })
    button.addEventListener('click', () => addPlugin(plugin))
    form.append(
        make('div', { class: 'section' }, [
            make('h3', { text: 'Plugin' }),
            make('p', { class: 'help', text: about }),
            make('p', {
                class: 'help',
                text: `Add it to axle.toml to fill in this generator's options. Its generators then join the list.`,
            }),
            button,
        ]),
    )
    drawState()
}

function drawForm() {
    const origin = current.origin
    const pill =
        origin.kind === 'plugin'
            ? `plugin ${origin.plugin}`
            : origin.kind === 'repository'
              ? 'this repository'
              : origin.kind === 'notAdded'
                ? 'not added'
                : 'built in'
    form.replaceChildren(
        make('div', { class: 'heading' }, [
            make('div', {}, [
                make('h2', { text: current.name }),
                make('p', { text: current.description }),
            ]),
            make('span', { class: 'pill', text: pill }),
        ]),
    )
    if (origin.kind === 'notAdded') {
        drawNotAdded(origin.plugin, origin.about)
        return
    }
    const where = placement()
    const listed = sections(current)
    if (listed.length === 0 && where.length === 0) {
        form.append(
            make('div', { class: 'section' }, [
                make('p', { class: 'help', text: 'This generator takes no options.' }),
            ]),
        )
    }
    for (const section of listed) {
        const fields = section.variables.map(field)
        if (section.advanced) {
            form.append(
                make('details', { class: 'section' }, [
                    make('summary', { text: section.title }),
                    ...fields,
                ]),
            )
        } else {
            form.append(
                make('div', { class: 'section' }, [make('h3', { text: section.title }), ...fields]),
            )
        }
    }
    if (where.length > 0)
        form.append(
            make('div', { class: 'section' }, [make('h3', { text: 'Where it goes' }), ...where]),
        )
    drawState()
}

function drawState() {
    const values = filled()
    const wrong = problems(current, values)
    for (const wrapper of form.querySelectorAll('[data-variable]')) {
        const name = (wrapper as HTMLElement).dataset['variable'] ?? ''
        const variable = current.variables.find((each) => each.name === name)
        if (variable) (wrapper as HTMLElement).hidden = !visible(variable, values.values)
        const reason = touched.has(name) ? (wrong[name] ?? '') : ''
        const line = wrapper.querySelector('.problem')
        if (line) line.textContent = reason
        const input = wrapper.querySelector('.text')
        if (input) input.setAttribute('aria-invalid', String(reason !== ''))
    }
    command.textContent = shell(args(current, values, { short: true }))
    const missing = current.origin.kind !== 'notAdded' && Object.keys(wrong).length > 0
    generateButton.disabled = running || missing
    generateButton.title = missing ? 'Fill in the options first.' : ''
}

function changed() {
    drawState()
    clearTimeout(timer)
    timer = setTimeout(refresh, PREVIEW_DELAY)
}

function note(text: string, kind: string = '', hint: string = '') {
    const lines = hint ? [make('p', { text }), make('p', { class: 'hint', text: hint })] : []
    treeView.replaceChildren(
        make('div', { class: `note ${kind}`.trim(), text: hint ? undefined : text }, lines),
    )
    counts.replaceChildren()
    codeBox.hidden = true
}

function refresh() {
    if (current.origin.kind === 'notAdded') {
        note('Add the plugin to see the files this generator writes.')
        return
    }
    const values = filled()
    const wrong = Object.values(problems(current, values))
    if (wrong.length > 0) {
        note('Fill in the options to see the files it writes.')
        return
    }
    if (!host) {
        note(
            'Open this form from VS Code or a JetBrains IDE to see the files before they are written.',
        )
        return
    }
    asked += 1
    previewing = asked
    if (!planned) note('Working out the files…', 'working')
    host.post({ kind: 'run', id: asked, dryRun: true, args: args(current, values) })
}

function drawPreview(result: Planned) {
    planned = result
    const changes = result.changes ?? []
    const lines = described(result)
    treeView.replaceChildren()
    counts.replaceChildren()
    for (const line of lines) treeView.append(make('div', { class: 'note', text: line }))
    const created = changes.filter((change) => change.created).length
    if (created > 0) counts.append(make('span', { class: 'tag', text: `${String(created)} new` }))
    if (changes.length > created)
        counts.append(
            make('span', {
                class: 'tag changed',
                text: `${String(changes.length - created)} changed`,
            }),
        )
    if (changes.length === 0) {
        if (lines.length === 0)
            treeView.append(
                make('div', { class: 'note', text: 'It writes nothing with these options.' }),
            )
        codeBox.hidden = true
        return
    }
    if (!changes.some((change) => change.file === chosenFile)) chosenFile = changes[0]?.file ?? ''
    for (const folder of tree(changes)) {
        const icon =
            '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>'
        const heading = make('div', { class: 'folder' })
        heading.innerHTML = icon
        heading.append(folder.folder === '' ? 'repository root' : folder.folder)
        treeView.append(heading)
        for (const file of folder.files) {
            const button = make(
                'button',
                {
                    type: 'button',
                    class: 'file',
                    'aria-current': file.file === chosenFile ? 'true' : undefined,
                },
                [
                    fileIcon(file.name),
                    make('span', { class: 'name', text: file.name }),
                    ...(file.created
                        ? []
                        : [make('span', { class: 'tag changed', text: 'changed' })]),
                ],
            )
            button.addEventListener('click', () => {
                chosenFile = file.file
                drawPreview(result)
            })
            treeView.append(button)
        }
    }
    const change = changes.find((each) => each.file === chosenFile)
    if (!change) return
    codeBox.hidden = false
    const at = change.file.lastIndexOf('/')
    codeName.replaceChildren(
        fileIcon(change.file),
        make('span', { class: 'path', text: change.file.slice(0, at + 1) }),
        make('span', { class: 'file-name', text: change.file.slice(at + 1) }),
    )
    code.innerHTML =
        change.created && typeof change.contents === 'string'
            ? highlight(change.contents, change.file)
            : diffLines(change.diff)
    const count = code.textContent.replace(/\n$/u, '').split('\n').length
    gutter.textContent = Array.from({ length: count }, (_, index) => String(index + 1)).join('\n')
}

function drawWritten(result: Planned) {
    const changes = result.changes ?? []
    const written =
        changes.length > 0
            ? `Wrote ${String(changes.length)} ${changes.length === 1 ? 'file' : 'files'}.`
            : described(result).join('\n') || 'Done.'
    treeView.replaceChildren(
        make('div', { class: 'note', text: [written, ...(result.next ?? [])].join('\n\n') }),
    )
    counts.replaceChildren(make('span', { class: 'tag', text: 'done' }))
    for (const change of changes) {
        const button = make('button', { type: 'button', class: 'file', title: 'Open it' }, [
            fileIcon(change.file),
            make('span', { class: 'name', text: change.file }),
        ])
        button.addEventListener('click', () => host?.post({ kind: 'open', file: change.file }))
        treeView.append(button)
    }
    codeBox.hidden = true
    toast(written)
}

function generate() {
    if (current.origin.kind === 'notAdded') {
        addPlugin(current.origin.plugin)
        return
    }
    const values = filled()
    if (Object.keys(problems(current, values)).length > 0) return
    if (!host) {
        toast('Copy the command and run it in a terminal.')
        return
    }
    asked += 1
    running = true
    generateButton.disabled = true
    note('Generating…', 'working')
    host.post({ kind: 'run', id: asked, dryRun: false, args: args(current, values) })
}

function empty() {
    list.replaceChildren()
    form.replaceChildren(make('p', { class: 'empty', text: 'This repository has no generators.' }))
    treeView.replaceChildren()
    counts.replaceChildren()
    codeBox.hidden = true
}

function replaced(generators: Generator[]) {
    if (JSON.stringify(generators) === JSON.stringify(data.generators)) return
    const shown = data.generators.length > 0
    const before = JSON.stringify(current)
    data.generators = generators
    const kept = shown ? generators.find((each) => each.name === current.name) : undefined
    const first = groups(generators)[0]?.generators[0]
    if (!kept) {
        if (first) choose(first)
        else empty()
        return
    }
    current = kept
    drawList()
    if (JSON.stringify(kept) === before) return
    drawForm()
    refresh()
}

function receive(message: Received) {
    if (message.kind === 'theme') {
        themed(message.theme)
        return
    }
    if (message.kind === 'generators') {
        replaced(message.generators)
        return
    }
    if (message.id !== asked) return
    running = false
    drawState()
    if (message.kind === 'added') {
        if (message.ok) note('Added. Loading its generators…', 'working')
        else note(message.error ?? 'Axle stopped without saying why.', 'bad', message.hint)
        return
    }
    if (!message.ok || !message.json) {
        planned = undefined
        note(message.error ?? 'Axle stopped without saying why.', 'bad', message.hint)
        return
    }
    if (message.id === previewing && message.json.dryRun) drawPreview(message.json)
    else drawWritten(message.json)
}

;(window as unknown as { axleForm?: { receive: typeof receive } }).axleForm = { receive }

element('repository').textContent = data.repository
element('shortcut').textContent = navigator.userAgent.includes('Mac') ? '⌘ ↵' : 'Ctrl ↵'
search.addEventListener('input', drawList)
generateButton.addEventListener('click', generate)
element('copy').addEventListener('click', () => {
    void navigator.clipboard.writeText(command.textContent).then(() => toast('Command copied.'))
})
document.addEventListener('keydown', (event) => {
    const typing =
        event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement
    if (event.key === '/' && !typing) {
        event.preventDefault()
        search.focus()
    }
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) generate()
})
followTheme()
if (data.generators.length > 0) {
    drawList()
    drawForm()
    refresh()
} else {
    empty()
}
