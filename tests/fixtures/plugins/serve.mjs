import { appendFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

export function serve(handlers) {
    let root = '.'
    let settings = {}
    const lines = createInterface({ input: process.stdin })
    lines.on('line', async (line) => {
        const message = JSON.parse(line)
        if (message.method === 'exit') process.exit(0)
        if (message.method === 'initialize') {
            root = message.params.root
            settings = message.params.settings
            mkdirSync(join(root, '.axle'), { recursive: true })
            appendFileSync(join(root, '.axle', 'plugin-starts'), 'started\n')
        }
        const handler = handlers[message.method]
        if (message.id === undefined) {
            handler?.(message.params, root, settings)
            return
        }
        if (!handler) {
            process.stdout.write(
                JSON.stringify({ jsonrpc: '2.0', id: message.id, result: null }) + '\n',
            )
            return
        }
        try {
            const result = await handler(message.params, root, settings)
            process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: message.id, result }) + '\n')
        } catch (error) {
            process.stdout.write(
                JSON.stringify({
                    jsonrpc: '2.0',
                    id: message.id,
                    error: { code: -32000, message: error.message },
                }) + '\n',
            )
        }
    })
}
