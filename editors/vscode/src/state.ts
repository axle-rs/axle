import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import * as vscode from 'vscode'

import { Axle, locate } from './axle.ts'
import { Daemon } from './daemon.ts'
import type { Project, Rehearsal, Rehearsed, Repository } from './model.ts'
import { taskNames } from './places.ts'
import { type Manifest, needsSetup, readManifest } from './setup.ts'

export const files = (folder: string): string[] => {
    try {
        return readdirSync(folder)
    } catch {
        return []
    }
}

export const manifest = (folder: string): Manifest | undefined => {
    try {
        return readManifest(readFileSync(join(folder, 'package.json'), 'utf8'))
    } catch {
        return undefined
    }
}

export class State implements vscode.Disposable {
    readonly root: string
    axle: Axle | undefined
    repository: Repository | undefined
    rehearsed = new Map<string, Rehearsed>()
    problem: Error | undefined
    private readonly changed = new vscode.EventEmitter<void>()
    readonly onDidChange = this.changed.event
    private readonly saved = new vscode.EventEmitter<void>()
    readonly onDidChangeFiles = this.saved.event
    private running: AbortController | undefined
    private daemon: Daemon | undefined
    private withoutDaemon: string | undefined

    constructor(root: string) {
        this.root = root
    }

    rehearsal(project: Project, task: string): Rehearsed | undefined {
        return this.rehearsed.get(`${project.name}#${task}`)
    }

    async refresh(): Promise<void> {
        this.running?.abort()
        const running = new AbortController()
        const superseded = () => running.signal.aborted
        this.running = running
        const setting = vscode.workspace.getConfiguration('axle').get<string>('path') ?? ''
        const binary = locate({ setting, root: this.root, env: process.env })
        this.axle = binary ? new Axle(binary, this.root) : undefined
        const setUp = needsSetup(manifest(this.root), files(this.root))
        await vscode.commands.executeCommand('setContext', 'axle.needsSetup', setUp)
        await vscode.commands.executeCommand('setContext', 'axle.found', Boolean(binary))
        if (!this.axle) {
            this.daemon?.dispose()
            this.daemon = undefined
            this.repository = undefined
            this.rehearsed.clear()
            this.problem = undefined
            this.changed.fire()
            return
        }
        try {
            const axle = this.axle
            const repository = await this.answer(
                (daemon) => daemon.list<Repository>(),
                () => axle.json<Repository>(['list', '--json'], running.signal),
            )
            if (superseded()) return
            this.repository = repository
            this.problem = undefined
            this.changed.fire()
            const names = taskNames(this.repository)
            if (names.length === 0) {
                this.rehearsed.clear()
                return
            }
            const rehearsal = await this.answer(
                (daemon) => daemon.rehearse<Rehearsal>(names),
                () => axle.json<Rehearsal>(['run', ...names, '--dry=json'], running.signal),
            )
            if (superseded()) return
            this.rehearsed = new Map(rehearsal.tasks.map((task) => [task.task, task]))
        } catch (error) {
            if (superseded()) return
            this.problem = error instanceof Error ? error : new Error(String(error))
        }
        this.changed.fire()
    }

    private async answer<T>(
        ask: (daemon: Daemon) => Promise<T>,
        run: () => Promise<T>,
    ): Promise<T> {
        const binary = this.axle?.binary
        if (this.daemon && this.daemon.binary !== binary) {
            this.daemon.dispose()
            this.daemon = undefined
        }
        if (!this.daemon?.isRunning() && binary && this.withoutDaemon !== binary) {
            this.daemon = new Daemon(binary, this.root, () => this.saved.fire())
        }
        const daemon = this.daemon
        if (daemon?.isRunning()) {
            try {
                return await ask(daemon)
            } catch (error) {
                if (daemon.isRunning()) throw error
                this.withoutDaemon = daemon.binary
            }
        }
        return run()
    }

    dispose(): void {
        this.running?.abort()
        this.daemon?.dispose()
        this.changed.dispose()
        this.saved.dispose()
    }
}
