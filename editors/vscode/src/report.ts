import * as vscode from 'vscode'

import { AxleError, messageOf } from './model.ts'

export async function report(error: unknown): Promise<void> {
    const message = messageOf(error)
    const page = error instanceof AxleError ? error.page : undefined
    const choice = await vscode.window.showErrorMessage(
        message,
        ...(page ? ['Open Message Page'] : []),
    )
    if (choice && page) await vscode.env.openExternal(vscode.Uri.parse(page))
}
