import { randomBytes } from 'node:crypto'

import * as vscode from 'vscode'

import {
    type Add,
    hosted,
    inside,
    listed,
    NEEDS_NEWER_AXLE,
    request,
    type Run,
    runArguments,
    tooOld,
} from './generators.ts'
import { AxleError, hintOf, messageOf } from './model.ts'
import type { State } from './state.ts'

export class GeneratePanel implements vscode.Disposable {
    private readonly state: State
    private readonly extension: vscode.Uri
    private panel: vscode.WebviewPanel | undefined
    private readonly listening: vscode.Disposable

    constructor(state: State, extension: vscode.Uri) {
        this.state = state
        this.extension = extension
        this.listening = state.onDidChange(() => void this.reload())
    }

    private async reload(): Promise<void> {
        const panel = this.panel
        const axle = this.state.axle
        if (!panel || !axle) return
        try {
            const message = listed(await axle.json(['generate', '--json']))
            if (message) await panel.webview.postMessage(message)
        } catch {
            return
        }
    }

    async show(): Promise<void> {
        const axle = this.state.axle
        if (!axle) return
        const page = await axle.text(['generate', '--html']).catch((error: unknown) => {
            throw tooOld(messageOf(error)) ? new AxleError(NEEDS_NEWER_AXLE) : error
        })
        const panel = this.panel ?? this.create()
        panel.webview.html = hosted(
            page,
            randomBytes(16).toString('base64'),
            panel.webview.cspSource,
        )
        panel.reveal()
    }

    private create(): vscode.WebviewPanel {
        const panel = vscode.window.createWebviewPanel(
            'axle.generate',
            'Axle: Generate',
            vscode.ViewColumn.Active,
            { enableScripts: true, localResourceRoots: [], retainContextWhenHidden: true },
        )
        panel.iconPath = {
            light: vscode.Uri.joinPath(this.extension, 'media', 'axle-light.svg'),
            dark: vscode.Uri.joinPath(this.extension, 'media', 'axle-dark.svg'),
        }
        panel.webview.onDidReceiveMessage((message: unknown) => {
            const asked = request(message)
            if (asked?.kind === 'run') void this.run(panel, asked)
            if (asked?.kind === 'open') void this.open(asked.file)
            if (asked?.kind === 'add') void this.add(panel, asked)
        })
        panel.onDidDispose(() => {
            this.panel = undefined
        })
        this.panel = panel
        return panel
    }

    private async run(panel: vscode.WebviewPanel, run: Run): Promise<void> {
        const axle = this.state.axle
        if (!axle) return
        try {
            const json: unknown = await axle.json(runArguments(run))
            await panel.webview.postMessage({ kind: 'result', id: run.id, ok: true, json })
            if (!run.dryRun) await this.state.refresh()
        } catch (error) {
            await panel.webview.postMessage({
                kind: 'result',
                id: run.id,
                ok: false,
                error: messageOf(error),
                hint: hintOf(error),
            })
        }
    }

    private async add(panel: vscode.WebviewPanel, add: Add): Promise<void> {
        const axle = this.state.axle
        if (!axle) return
        try {
            await axle.text(['add', add.plugin])
            await panel.webview.postMessage({ kind: 'added', id: add.id, ok: true })
            await this.state.refresh()
        } catch (error) {
            await panel.webview.postMessage({
                kind: 'added',
                id: add.id,
                ok: false,
                error: messageOf(error),
                hint: hintOf(error),
            })
        }
    }

    private async open(file: string): Promise<void> {
        const axle = this.state.axle
        const relative = inside(file)
        if (!axle || relative === undefined) return
        await vscode.window.showTextDocument(vscode.Uri.file(`${axle.root}/${relative}`), {
            preview: false,
        })
    }

    dispose(): void {
        this.listening.dispose()
        this.panel?.dispose()
    }
}
