import { randomBytes } from 'node:crypto'

import * as vscode from 'vscode'

import { layout } from './layout.ts'
import type { Graph } from './model.ts'
import { page, type Message } from './page.ts'
import { definedAt, taskNames } from './places.ts'
import { report } from './report.ts'
import type { Runs } from './runs.ts'
import type { State } from './state.ts'
import { open } from './tasks.ts'

export class GraphPanel implements vscode.Disposable {
    private readonly state: State
    private readonly runs: Runs
    private panel: vscode.WebviewPanel | undefined

    constructor(state: State, runs: Runs) {
        this.state = state
        this.runs = runs
    }

    async show(name?: string): Promise<void> {
        const axle = this.state.axle
        const repository = this.state.repository
        if (!axle || !repository) return
        const chosen =
            name ??
            (await vscode.window.showQuickPick(taskNames(repository), {
                title: 'Show the graph of which task?',
            }))
        if (!chosen) return
        const graph = await axle.json<Graph>(['graph', chosen, '--format', 'json'])
        const panel = this.panel ?? this.create()
        panel.title = `Axle: ${chosen}`
        panel.webview.html = page(
            chosen,
            layout(graph.tasks),
            randomBytes(16).toString('base64'),
            panel.webview.cspSource,
        )
        panel.reveal()
    }

    private create(): vscode.WebviewPanel {
        const panel = vscode.window.createWebviewPanel(
            'axle.graph',
            'Axle',
            vscode.ViewColumn.Active,
            {
                enableScripts: true,
                localResourceRoots: [],
            },
        )
        panel.webview.onDidReceiveMessage((message: Partial<Message>) => {
            if (typeof message.task !== 'string') return
            if (message.kind === 'run') {
                this.runs.run(message.task).then(undefined, report)
                return
            }
            const repository = this.state.repository
            const location = repository && definedAt(repository, message.task)
            if (location) open(this.state.root, location).then(undefined, report)
        })
        panel.onDidDispose(() => {
            this.panel = undefined
        })
        this.panel = panel
        return panel
    }

    dispose(): void {
        this.panel?.dispose()
    }
}
