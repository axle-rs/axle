import { join } from 'node:path'

import * as vscode from 'vscode'

import { type CacheState, cacheState, description, tooltip } from './describe.ts'
import type { Location, Project, Task } from './model.ts'
import { taskId } from './places.ts'
import type { State } from './state.ts'

export type Node =
    | { kind: 'project'; project: Project }
    | { kind: 'task'; project: Project; task: Task }

const ICONS: Record<CacheState, vscode.ThemeIcon> = {
    cached: new vscode.ThemeIcon('pass-filled', new vscode.ThemeColor('testing.iconPassed')),
    changed: new vscode.ThemeIcon('circle-large-outline'),
    waiting: new vscode.ThemeIcon('clock'),
    uncached: new vscode.ThemeIcon('circle-slash'),
    unknown: new vscode.ThemeIcon('circle-small'),
}

const TOOLTIPS: Record<CacheState, string> = {
    cached: "Its inputs haven't changed, so it would come from the cache.",
    changed: 'Its inputs changed since it last ran, so it would run.',
    waiting: 'Whether it would come from the cache depends on what the tasks it waits for produce.',
    uncached: 'It is never cached.',
    unknown: '',
}

export function open(root: string, location: Location): Thenable<vscode.TextEditor> {
    const line = Math.max(0, location.line - 1)
    return vscode.window.showTextDocument(vscode.Uri.file(join(root, location.file)), {
        selection: new vscode.Range(line, 0, line, 0),
    })
}

export class Tasks implements vscode.TreeDataProvider<Node>, vscode.Disposable {
    private readonly changed = new vscode.EventEmitter<Node | undefined>()
    readonly onDidChangeTreeData = this.changed.event
    private readonly state: State
    private readonly subscription: vscode.Disposable

    constructor(state: State) {
        this.state = state
        this.subscription = state.onDidChange(() => this.changed.fire(undefined))
    }

    getChildren(node?: Node): Node[] {
        if (!node) {
            return (this.state.repository?.packages ?? []).map((project) => ({
                kind: 'project',
                project,
            }))
        }
        if (node.kind === 'project') {
            return node.project.tasks.map((task) => ({ kind: 'task', project: node.project, task }))
        }
        return []
    }

    getTreeItem(node: Node): vscode.TreeItem {
        if (node.kind === 'project') {
            const item = new vscode.TreeItem(
                node.project.name,
                vscode.TreeItemCollapsibleState.Collapsed,
            )
            item.description = node.project.path
            item.iconPath = new vscode.ThemeIcon(
                node.project.kind === 'package' ? 'package' : 'folder',
            )
            item.contextValue = 'project'
            item.id = `project:${node.project.name}`
            return item
        }
        const { project, task } = node
        const rehearsed = this.state.rehearsal(project, task.name)
        const cache = cacheState(rehearsed)
        const item = new vscode.TreeItem(task.name, vscode.TreeItemCollapsibleState.None)
        item.id = `task:${taskId(project, task)}`
        item.description = description(rehearsed, Date.now())
        item.iconPath = task.persistent ? new vscode.ThemeIcon('server-process') : ICONS[cache]
        item.contextValue = task.cache ? 'task.cached' : 'task'
        item.tooltip = new vscode.MarkdownString(
            tooltip(taskId(project, task), task, TOOLTIPS[cache]),
        )
        if (task.definedAt) {
            item.command = {
                command: 'vscode.open',
                title: 'Open',
                arguments: [
                    vscode.Uri.file(join(this.state.root, task.definedAt.file)),
                    {
                        selection: new vscode.Range(
                            task.definedAt.line - 1,
                            0,
                            task.definedAt.line - 1,
                            0,
                        ),
                    },
                ],
            }
        }
        return item
    }

    dispose(): void {
        this.subscription.dispose()
        this.changed.dispose()
    }
}
