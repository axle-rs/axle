import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const SHARED = fileURLToPath(new URL('../plugins/java-shared', import.meta.url))
const COPIED = ['src', 'generators']

export function copyShared(plugin: string, shared = SHARED) {
    for (const folder of COPIED) {
        cpSync(join(shared, folder), join(plugin, folder), { recursive: true })
    }
}

if (import.meta.main) {
    copyShared(process.argv[2] ?? '.')
}
