import { relative, sep } from 'node:path'

import * as vscode from 'vscode'

import { commands } from './commands.ts'
import { description } from './describe.ts'
import { lenses } from './places.ts'
import type { State } from './state.ts'

export class Lenses implements vscode.CodeLensProvider, vscode.Disposable {
    private readonly changed = new vscode.EventEmitter<void>()
    readonly onDidChangeCodeLenses = this.changed.event
    private readonly state: State
    private readonly subscription: vscode.Disposable

    constructor(state: State) {
        this.state = state
        this.subscription = state.onDidChange(() => this.changed.fire())
    }

    provideCodeLenses(document: vscode.TextDocument): vscode.CodeLens[] {
        const repository = this.state.repository
        if (!repository) return []
        const file = relative(this.state.root, document.uri.fsPath).split(sep).join('/')
        return lenses(repository, file).flatMap(({ line, task }) => {
            const range = new vscode.Range(line, 0, line, 0)
            const run = new vscode.CodeLens(range, {
                title: '$(play) Run with Axle',
                tooltip: `axle run ${task}`,
                command: commands.runTask,
                arguments: [task],
            })
            const rehearsed = this.state.rehearsed.get(task)
            const ran = description(rehearsed, Date.now())
            return ran ? [run, new vscode.CodeLens(range, { title: ran, command: '' })] : [run]
        })
    }

    dispose(): void {
        this.subscription.dispose()
        this.changed.dispose()
    }
}
