import { type ChildProcess, spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

import { AxleError, parse } from './model.ts'

type Reply = {
    id?: number
    method?: string
    result?: unknown
    error?: { message?: string; data?: { code?: string } }
}

type Waiting = { resolve: (value: unknown) => void; reject: (reason: Error) => void }

export class Daemon {
    readonly binary: string
    private readonly child: ChildProcess
    private readonly waiting = new Map<number, Waiting>()
    private next = 1
    private ended: Error | undefined

    constructor(binary: string, root: string, changed: () => void) {
        this.binary = binary
        this.child = spawn(binary, ['daemon'], {
            cwd: root,
            env: { ...process.env, NO_COLOR: '1' },
            stdio: ['pipe', 'pipe', 'ignore'],
            windowsHide: true,
        })
        this.child.on('error', (error) => this.end(error.message))
        this.child.on('exit', (code) => this.end(`it stopped with exit code ${String(code)}`))
        this.child.stdin?.on('error', (error) => this.end(error.message))
        if (this.child.stdout) {
            createInterface({ input: this.child.stdout }).on('line', (line) => {
                let reply: Reply
                try {
                    reply = JSON.parse(line) as Reply
                } catch {
                    return
                }
                if (reply.method === 'changed') changed()
                else if (reply.id !== undefined) this.settle(reply)
            })
        }
    }

    isRunning(): boolean {
        return this.ended === undefined
    }

    list<T>(): Promise<T> {
        return this.ask<T>('list', {})
    }

    rehearse<T>(tasks: string[]): Promise<T> {
        return this.ask<T>('rehearse', { tasks })
    }

    dispose(): void {
        if (!this.isRunning()) return
        this.send({ jsonrpc: '2.0', method: 'exit' })
        this.child.stdin?.end()
        this.end('it was closed', false)
    }

    private async ask<T>(method: string, params: object): Promise<T> {
        if (this.ended) throw this.ended
        const id = this.next++
        const answer = new Promise<unknown>((resolve, reject) => {
            this.waiting.set(id, { resolve, reject })
        })
        this.send({ jsonrpc: '2.0', id, method, params })
        return parse(JSON.stringify(await answer)) as T
    }

    private send(message: object) {
        this.child.stdin?.write(`${JSON.stringify(message)}\n`)
    }

    private settle(reply: Reply) {
        const waiting = this.waiting.get(reply.id ?? -1)
        if (!waiting) return
        this.waiting.delete(reply.id ?? -1)
        if (reply.error) {
            const code = reply.error.data?.code
            waiting.reject(
                new AxleError(
                    reply.error.message ?? 'Axle failed without a message',
                    code ? `https://axlers.dev/docs/messages/${code}/` : undefined,
                ),
            )
        } else {
            waiting.resolve(reply.result)
        }
    }

    private end(reason: string, kill = true) {
        if (this.ended) return
        this.ended = new AxleError(`The Axle daemon stopped: ${reason}`)
        for (const waiting of this.waiting.values()) waiting.reject(this.ended)
        this.waiting.clear()
        if (kill && this.child.exitCode === null) this.child.kill()
    }
}
