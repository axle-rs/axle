import { spawn } from 'node:child_process'

import { findBinary } from './binary.ts'

const SIGNALS: NodeJS.Signals[] = ['SIGINT', 'SIGTERM', 'SIGHUP']

export function launch(name: string, args: readonly string[]): void {
    let binary: string
    try {
        binary = findBinary()
    } catch (error) {
        console.error(`${name}: ${error instanceof Error ? error.message : String(error)}`)
        process.exit(1)
    }

    const child = spawn(binary, args, { stdio: 'inherit' })

    for (const signal of SIGNALS) {
        process.on(signal, (received) => {
            if (received !== 'SIGINT' && process.platform !== 'win32') child.kill(received)
        })
    }

    child.on('error', (error) => {
        console.error(`${name}: couldn't start ${binary}: ${error.message}`)
        process.exit(1)
    })

    child.on('exit', (code, signal) => {
        if (signal) {
            for (const forwarded of SIGNALS) process.removeAllListeners(forwarded)
            process.kill(process.pid, signal)
            return
        }
        process.exit(code ?? 1)
    })
}
