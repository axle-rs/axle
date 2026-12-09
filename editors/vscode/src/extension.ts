import { relative, sep } from 'node:path'

import * as vscode from 'vscode'

import { commands, versionMessage } from './commands.ts'
import { GeneratePanel } from './generate.ts'
import { GraphPanel } from './graph.ts'
import { Language } from './language.ts'
import { Lenses } from './lenses.ts'
import type { Page } from './pages.ts'
import { owner } from './places.ts'
import { report } from './report.ts'
import { Runs, TYPE } from './runs.ts'
import { packageManager, type Step, steps } from './setup.ts'
import { files, manifest, State } from './state.ts'
import { type Node, Tasks } from './tasks.ts'
import { SCHEME, Texts, textUri } from './texts.ts'

const REFRESH_DELAY = 500

const guarded =
    <T extends unknown[]>(action: (...args: T) => unknown) =>
    async (...args: T) => {
        try {
            await action(...args)
        } catch (error) {
            await report(error)
        }
    }

function execute(
    folder: vscode.WorkspaceFolder,
    step: Step,
    shell: boolean,
): Promise<number | undefined> {
    const execution = shell
        ? new vscode.ShellExecution(step.command, step.args, { cwd: folder.uri.fsPath })
        : new vscode.ProcessExecution(step.command, step.args, { cwd: folder.uri.fsPath })
    const task = new vscode.Task(
        { type: TYPE, task: 'setup' },
        folder,
        'Set Up Axle',
        TYPE,
        execution,
    )
    return new Promise((resolve) => {
        const ended = vscode.tasks.onDidEndTaskProcess((event) => {
            if (event.execution.task === task || event.execution.task.name === task.name) {
                ended.dispose()
                resolve(event.exitCode)
            }
        })
        vscode.tasks.executeTask(task).then(undefined, () => {
            ended.dispose()
            resolve(undefined)
        })
    })
}

async function succeed(folder: vscode.WorkspaceFolder, step: Step, shell: boolean): Promise<void> {
    if ((await execute(folder, step, shell)) !== 0) {
        const command = [step.command, ...step.args].join(' ')
        throw new Error(`${command} failed, so Axle isn't set up yet.`)
    }
}

async function setUp(state: State, folder: vscode.WorkspaceFolder): Promise<void> {
    const found = manifest(state.root)
    if (!found) {
        throw new Error('Axle needs a package.json at the root of the repository to set up.')
    }
    const [init, install] = steps(packageManager(found, files(state.root)), state.axle?.binary)
    await succeed(folder, init, !state.axle)
    await succeed(folder, install, true)
    await state.refresh()
    void vscode.window.showInformationMessage('Axle is set up. Its tasks are in the Axle sidebar.')
}

const open = (title: string, page: Page, name: string) =>
    vscode.window.showTextDocument(textUri(title, page, name), { preview: true })

function projectOf(state: State, node?: Node) {
    if (node) return node.project
    const document = vscode.window.activeTextEditor?.document
    if (!document || !state.repository) return undefined
    const file = relative(state.root, document.uri.fsPath).split(sep).join('/')
    return owner(state.repository, file)
}

const taskName = (target: Node | string) =>
    typeof target === 'string'
        ? target
        : target.kind === 'task'
          ? `${target.project.name}#${target.task.name}`
          : undefined

export type Exports = { state: State; tasks: Tasks; runs: Runs }

export function activate(context: vscode.ExtensionContext): Exports | undefined {
    const { version } = context.extension.packageJSON as { version: string }
    const folder = vscode.workspace.workspaceFolders?.[0]
    context.subscriptions.push(
        vscode.commands.registerCommand(commands.showVersion, () =>
            vscode.window.showInformationMessage(versionMessage(version)),
        ),
    )
    if (!folder) return undefined
    const state = new State(folder.uri.fsPath)
    const tasks = new Tasks(state)
    const view = vscode.window.createTreeView('axle.tasks', {
        treeDataProvider: tasks,
        showCollapseAll: true,
    })
    const runs = new Runs(state, folder)
    const lenses = new Lenses(state)
    const graph = new GraphPanel(state, runs)
    const generate = new GeneratePanel(state, context.extensionUri)
    const language = new Language(state)
    let timer: NodeJS.Timeout | undefined
    const later = () => {
        clearTimeout(timer)
        timer = setTimeout(() => void state.refresh(), REFRESH_DELAY)
    }
    context.subscriptions.push(
        state,
        tasks,
        view,
        runs,
        lenses,
        graph,
        generate,
        language,
        ...watchers(folder, later),
        { dispose: () => clearTimeout(timer) },
        state.onDidChangeFiles(later),
        state.onDidChange(() => {
            view.message = state.problem?.message ?? ''
        }),
        vscode.tasks.registerTaskProvider(TYPE, runs),
        vscode.languages.registerCodeLensProvider({ pattern: '**/package.json' }, lenses),
        vscode.workspace.registerTextDocumentContentProvider(SCHEME, new Texts(state)),
        vscode.workspace.onDidChangeConfiguration((event) => {
            if (event.affectsConfiguration('axle.path')) void state.refresh()
        }),
        ...registered(state, runs, graph, generate, folder),
    )
    void state.refresh()
    return { state, tasks, runs }
}

function watchers(folder: vscode.WorkspaceFolder, changed: () => void): vscode.Disposable[] {
    return ['**/package.json', '**/axle.toml'].map((pattern) => {
        const watcher = vscode.workspace.createFileSystemWatcher(
            new vscode.RelativePattern(folder, pattern),
        )
        watcher.onDidCreate(changed)
        watcher.onDidChange(changed)
        watcher.onDidDelete(changed)
        return watcher
    })
}

function registered(
    state: State,
    runs: Runs,
    graph: GraphPanel,
    generate: GeneratePanel,
    folder: vscode.WorkspaceFolder,
): vscode.Disposable[] {
    return [
        vscode.commands.registerCommand(
            commands.refresh,
            guarded(() => state.refresh()),
        ),
        vscode.commands.registerCommand(
            commands.runTask,
            guarded((target: Node | string) => {
                const name = taskName(target)
                return name ? runs.run(name) : undefined
            }),
        ),
        vscode.commands.registerCommand(
            commands.runTaskOnly,
            guarded((target: Node | string) => {
                const name = taskName(target)
                return name ? runs.run(name, true) : undefined
            }),
        ),
        vscode.commands.registerCommand(
            commands.explainMiss,
            guarded((target: Node | string) => {
                const name = taskName(target)
                return name ? open(`why miss ${name}.txt`, 'miss', name) : undefined
            }),
        ),
        vscode.commands.registerCommand(
            commands.showSettings,
            guarded((node?: Node) => {
                const project = projectOf(state, node)
                if (!project) {
                    return vscode.window.showInformationMessage(
                        'Open a file inside a package to see its settings.',
                    )
                }
                return open(`${project.name} settings.txt`, 'show', project.name)
            }),
        ),
        vscode.commands.registerCommand(
            commands.showGraph,
            guarded((target?: Node | string | null) =>
                graph.show(target === undefined || target === null ? undefined : taskName(target)),
            ),
        ),
        vscode.commands.registerCommand(
            commands.generate,
            guarded(() => generate.show()),
        ),
        vscode.commands.registerCommand(
            commands.setUp,
            guarded(() => setUp(state, folder)),
        ),
    ]
}
