import * as vscode from 'vscode'
import { LanguageClient } from 'vscode-languageclient/node'

import { messageOf } from './model.ts'
import type { State } from './state.ts'

export class Language implements vscode.Disposable {
    private readonly state: State
    private readonly subscription: vscode.Disposable
    private client: LanguageClient | undefined
    private binary: string | undefined
    private queue: Promise<void> = Promise.resolve()

    constructor(state: State) {
        this.state = state
        this.subscription = state.onDidChange(() => this.update())
    }

    private update(): void {
        const binary = this.state.axle?.binary
        if (binary === this.binary) return
        this.binary = binary
        this.queue = this.queue
            .then(() => this.start(binary))
            .catch((error: unknown) => {
                const reason = messageOf(error)
                void vscode.window.showErrorMessage(
                    `Axle's language server for axle.toml couldn't start: ${reason}`,
                )
            })
    }

    private async start(binary: string | undefined): Promise<void> {
        await this.stop()
        if (!binary) return
        const client = new LanguageClient(
            'axle',
            'Axle',
            { command: binary, args: ['lsp'], options: { cwd: this.state.root } },
            { documentSelector: [{ scheme: 'file', pattern: '**/axle.toml' }] },
        )
        this.client = client
        await client.start()
    }

    private async stop(): Promise<void> {
        const client = this.client
        this.client = undefined
        if (client?.isRunning()) await client.dispose()
    }

    async dispose(): Promise<void> {
        this.subscription.dispose()
        await this.queue
        await this.stop()
    }
}
