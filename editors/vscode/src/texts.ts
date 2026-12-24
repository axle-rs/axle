import * as vscode from 'vscode'

import { NOT_INSTALLED } from './commands.ts'
import { messageOf } from './model.ts'
import { type Page, pageCommand, pageQuery } from './pages.ts'
import type { State } from './state.ts'

export const SCHEME = 'axle'

export const textUri = (title: string, page: Page, name: string) =>
    vscode.Uri.from({ scheme: SCHEME, path: `/${title}`, query: pageQuery(page, name) })

export class Texts implements vscode.TextDocumentContentProvider {
    private readonly state: State

    constructor(state: State) {
        this.state = state
    }

    async provideTextDocumentContent(uri: vscode.Uri): Promise<string> {
        const axle = this.state.axle
        if (!axle) return NOT_INSTALLED
        const args = pageCommand(uri.query)
        if (!args) return "This isn't a page Axle can show."
        try {
            return await axle.text(args)
        } catch (error) {
            return messageOf(error)
        }
    }
}
