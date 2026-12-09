import { createInterface } from 'node:readline'

for await (const _ of createInterface({ input: process.stdin })) {
    const error = { code: -32_700, message: 'the line is not JSON' }
    process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', id: null, error })}\n`)
}
