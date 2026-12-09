import assert from 'node:assert/strict'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

import * as vscode from 'vscode'

import type { Exports } from '../../src/extension.ts'
import type { Node } from '../../src/tasks.ts'

const TIMEOUT = 60_000

async function until(what: string, check: () => boolean, deadline = Date.now() + TIMEOUT) {
    if (check()) return
    if (Date.now() > deadline) throw new Error(`Timed out waiting for ${what}.`)
    await sleep(100)
    await until(what, check, deadline)
}

const icon = (item: vscode.TreeItem) =>
    item.iconPath instanceof vscode.ThemeIcon ? item.iconPath.id : undefined

function finished(name: string): Promise<number | undefined> {
    return new Promise((resolve) => {
        const ended = vscode.tasks.onDidEndTaskProcess((event) => {
            if (event.execution.task.definition['task'] !== name) return
            ended.dispose()
            resolve(event.exitCode)
        })
    })
}

export async function run(): Promise<void> {
    const extension = vscode.extensions.getExtension<Exports>('axle-rs.axle')
    assert.ok(extension, 'the extension is installed')
    const exports = await extension.activate()
    assert.ok(exports, 'the extension found the workspace folder')
    const { state, tasks, runs } = exports
    await until('the dry run of every task', () => state.rehearsed.size > 0)
    assert.equal(state.problem, undefined)

    const projects = tasks.getChildren()
    assert.deepEqual(
        projects.map((node) => node.project.name),
        ['@fixture/core', '@fixture/left', '@fixture/right', '@fixture/web'],
    )
    const web = projects.find((node) => node.project.name === '@fixture/web')
    assert.ok(web)
    const build = () => {
        const node = tasks
            .getChildren(web)
            .find((child: Node) => child.kind === 'task' && child.task.name === 'build')
        assert.ok(node)
        return tasks.getTreeItem(node)
    }
    assert.equal(icon(build()), 'circle-large-outline')

    const manifest = vscode.Uri.file(join(state.root, 'packages/web/package.json'))
    await vscode.workspace.openTextDocument(manifest)
    const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>(
        'vscode.executeCodeLensProvider',
        manifest,
    )
    assert.deepEqual(
        lenses
            .filter((lens) => lens.command?.command === 'axle.runTask')
            .map((lens) => lens.command?.arguments?.[0]),
        ['@fixture/web#build', '@fixture/web#test', '@fixture/web#broken'],
    )

    const provided = await vscode.tasks.fetchTasks({ type: 'axle' })
    assert.ok(provided.some((task) => task.definition['task'] === 'build'))

    const exit = finished('@fixture/web#build')
    await runs.run('@fixture/web#build')
    assert.equal(await exit, 0)
    await until('the status bar to show the run', () => runs.item.text === '$(check) 4 tasks')
    await until('the sidebar to show the task as cached', () => icon(build()) === 'pass-filled')
    assert.match(String(build().description), /^cached · /)

    await vscode.workspace.fs.writeFile(
        vscode.Uri.file(join(state.root, 'packages/web/index.js')),
        new TextEncoder().encode('changed\n'),
    )
    await until('a save to show the task is out of date', () => icon(build()) !== 'pass-filled')

    const settings = await vscode.workspace.openTextDocument(join(state.root, 'axle.toml'))
    const append = (text: string) => {
        const edit = new vscode.WorkspaceEdit()
        edit.insert(settings.uri, settings.positionAt(settings.getText().length), text)
        return vscode.workspace.applyEdit(edit)
    }
    await append('\n[tasks.build]\noutputz = []\n')
    await until('the language server to find the mistake', () =>
        vscode.languages
            .getDiagnostics(settings.uri)
            .some((found) => found.source === 'axle' && found.message.includes('outputz')),
    )
    await append('\n[run]\ncontinue = ')
    const completions = await vscode.commands.executeCommand<vscode.CompletionList>(
        'vscode.executeCompletionItemProvider',
        settings.uri,
        settings.positionAt(settings.getText().length),
    )
    assert.ok(
        completions.items.some((item) => item.label === '"dependencies-successful"'),
        'continue is completed with its values',
    )
}
