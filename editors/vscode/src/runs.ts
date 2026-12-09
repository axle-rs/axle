import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import * as vscode from 'vscode'

import { commands } from './commands.ts'
import { summary } from './describe.ts'
import { parse, type Report } from './model.ts'
import { taskNames } from './places.ts'
import type { State } from './state.ts'

export const TYPE = 'axle'
const REPORTS = '.axle/runs'

type Definition = vscode.TaskDefinition & { task: string; only?: boolean }

export class Runs implements vscode.TaskProvider, vscode.Disposable {
    private readonly state: State
    private readonly folder: vscode.WorkspaceFolder
    readonly item: vscode.StatusBarItem
    private readonly watcher: vscode.FileSystemWatcher
    private readonly ended: vscode.Disposable

    constructor(state: State, folder: vscode.WorkspaceFolder) {
        this.state = state
        this.folder = folder
        this.item = vscode.window.createStatusBarItem(
            'axle.lastRun',
            vscode.StatusBarAlignment.Left,
        )
        this.item.name = 'Axle: Last Run'
        this.watcher = vscode.workspace.createFileSystemWatcher(
            new vscode.RelativePattern(folder, `${REPORTS}/*.json`),
            false,
            true,
            true,
        )
        this.watcher.onDidCreate((uri) => {
            this.show(uri.fsPath)
            void this.state.refresh()
        })
        this.ended = vscode.tasks.onDidEndTaskProcess((event) => {
            if (event.execution.task.definition.type !== TYPE) return
            const newest = this.reports().at(-1)
            if (newest) this.show(newest)
        })
        const newest = this.reports().at(-1)
        if (newest) this.show(newest)
    }

    task(name: string, only = false): vscode.Task | undefined {
        const axle = this.state.axle
        if (!axle) return undefined
        const definition: Definition = { type: TYPE, task: name, ...(only ? { only } : {}) }
        const args = ['run', name, '--summarize', ...(only ? ['--only'] : [])]
        const task = new vscode.Task(
            definition,
            this.folder,
            only ? `${name} --only` : name,
            TYPE,
            new vscode.ProcessExecution(axle.binary, args, { cwd: this.state.root }),
        )
        task.presentationOptions = {
            reveal: vscode.TaskRevealKind.Always,
            panel: vscode.TaskPanelKind.Dedicated,
        }
        return task
    }

    run(name: string, only = false): Thenable<vscode.TaskExecution | undefined> {
        const task = this.task(name, only)
        if (!task) {
            return vscode.window
                .showErrorMessage("Axle isn't installed in this repository.", 'Set Up Axle')
                .then((choice) =>
                    choice
                        ? vscode.commands.executeCommand(commands.setUp).then(() => undefined)
                        : undefined,
                )
        }
        return vscode.tasks.executeTask(task)
    }

    provideTasks(): vscode.Task[] {
        const repository = this.state.repository
        if (!repository) return []
        return taskNames(repository).flatMap((name) => this.task(name) ?? [])
    }

    resolveTask(task: vscode.Task): vscode.Task | undefined {
        const definition = task.definition as Partial<Definition>
        if (typeof definition.task !== 'string') return undefined
        const resolved = this.task(definition.task, definition.only === true)
        if (resolved) resolved.definition = task.definition
        return resolved
    }

    private reports(): string[] {
        const folder = join(this.state.root, REPORTS)
        try {
            return readdirSync(folder)
                .filter((name) => name.endsWith('.json'))
                .toSorted((left, right) => Number.parseInt(left, 10) - Number.parseInt(right, 10))
                .map((name) => join(folder, name))
        } catch {
            return []
        }
    }

    private show(path: string): void {
        let report: Report
        try {
            report = parse(readFileSync(path, 'utf8')) as Report
        } catch {
            return
        }
        this.item.text = summary(report)
        this.item.tooltip = `Axle finished this run ${new Date(report.finishedAt).toLocaleString()}. Click to open its report.`
        this.item.command = {
            title: 'Open Report',
            command: 'vscode.open',
            arguments: [vscode.Uri.file(path)],
        }
        this.item.show()
    }

    dispose(): void {
        this.watcher.dispose()
        this.ended.dispose()
        this.item.dispose()
    }
}
