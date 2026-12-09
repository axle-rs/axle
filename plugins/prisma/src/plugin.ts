import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join, posix } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    outputGlob,
    packageJson,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const DEFAULT_OUTPUT = 'node_modules/.prisma/client/**'
const SCHEMAS = ['prisma/schema.prisma', 'schema.prisma', 'prisma/schema']

const schemaPath = (root: string, folder: string): string | undefined => {
    const declared = (packageJson(root, folder)?.['prisma'] as { schema?: unknown } | undefined)
        ?.schema
    const candidates = typeof declared === 'string' ? [declared] : SCHEMAS
    return candidates.find((path) => existsSync(join(root, folder, path)))
}

const schemaFiles = (root: string, folder: string, path: string): string[] => {
    const full = join(root, folder, path)
    if (!statSync(full).isDirectory()) return [path]
    return readdirSync(full)
        .filter((file) => file.endsWith('.prisma'))
        .map((file) => posix.join(path, file))
}

const outputs = (root: string, folder: string, path: string): string[] | undefined => {
    const base = statSync(join(root, folder, path)).isDirectory() ? path : posix.dirname(path)
    const found = schemaFiles(root, folder, path).flatMap((file) =>
        [
            ...readFileSync(join(root, folder, file), 'utf8').matchAll(
                /generator\s+\w+\s*\{[^}]*?\boutput\s*=\s*"([^"]+)"/g,
            ),
        ].map((match) => match[1] ?? ''),
    )
    if (found.length === 0) return [DEFAULT_OUTPUT]
    const globs = found.map((output) => outputGlob(folder, posix.join(base, output)))
    return globs.every((glob) => glob !== undefined) ? globs : undefined
}

export default definePlugin({
    watch: ['**/*.prisma', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const generate = taskName(settings, 'generate', 'generate')
        return projects.flatMap((project) => {
            const path = schemaPath(root, project.folder)
            if (!path) return []
            const found = outputs(root, project.folder, path)
            return toolTask(root, project, {
                name: generate,
                command: 'prisma generate',
                ...(found ? { settings: { outputs: found } } : {}),
            })
        })
    },
})
