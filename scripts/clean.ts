import { existsSync, readdirSync, rmSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

import { THIRD_PARTY } from './licenses.ts'

const ROOT_OUTPUTS = [
    'target',
    '.axle',
    THIRD_PARTY,
    'editors/jetbrains/build',
    'npm/axle/bin',
    'npm/create-axle/bin',
    'npm/create-axle-plugin/bin',
    'plugins/cargo/target',
    'plugins/dotnet/tests/bin',
    'plugins/dotnet/tests/obj',
    'plugins/gradle/build',
    'plugins/gradle/generators/java.ts',
    'plugins/gradle/src/axle/plugin',
    'plugins/java-shared/build',
    'plugins/maven/build',
    'plugins/maven/generators/java.ts',
    'plugins/maven/src/axle/plugin',
]
const OUTPUT_FOLDERS = new Set([
    'node_modules',
    'dist',
    'out',
    'coverage',
    '.astro',
    '.gradle',
    '.intellijPlatform',
    '.kotlin',
])
const OUTPUT_FILE = /(\.(vsix|tgz|tsbuildinfo|log)|^\.DS_Store|^Thumbs\.db)$/
const PACKAGE_FOLDERS = new Set(['editors', 'npm', 'plugins'])
const GENERATED = new Set(['LICENSE.md', THIRD_PARTY])

function walk(folder: string, found: string[], packageFolder: (folder: string) => boolean) {
    for (const entry of readdirSync(folder, { withFileTypes: true })) {
        const path = join(folder, entry.name)
        if (entry.isDirectory()) {
            if (entry.name === '.git' || found.includes(path)) continue
            if (OUTPUT_FOLDERS.has(entry.name)) found.push(path)
            else walk(path, found, packageFolder)
        } else if (OUTPUT_FILE.test(entry.name)) {
            found.push(path)
        } else if (GENERATED.has(entry.name) && packageFolder(folder)) {
            found.push(path)
        }
    }
}

export function cleanTargets(root: string): string[] {
    const found = ROOT_OUTPUTS.map((name) => join(root, name)).filter((path) => existsSync(path))
    const packageFolder = (folder: string) => {
        const parts = relative(root, folder).split(/[\\/]/)
        return parts.length === 2 && PACKAGE_FOLDERS.has(parts[0] ?? '')
    }
    walk(root, found, packageFolder)
    return found
}

if (import.meta.main) {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const targets = cleanTargets(root)
    for (const path of targets) {
        rmSync(path, { recursive: true, force: true })
        console.log(`removed ${relative(root, path)}`)
    }
    console.log(targets.length ? 'Clean: only source code is left.' : 'Already clean.')
}
