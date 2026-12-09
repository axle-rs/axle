import { readFileSync } from 'node:fs'
import { join, posix } from 'node:path'

import {
    definePlugin,
    type DescribedProject,
    type SyncedFile,
    type TaskSettings,
} from '@axle-rs/plugin'
import {
    findConfig,
    majorVersion,
    outputGlob,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
    withVersions,
} from '@axle-rs/plugin/javascript'

const READY: TaskSettings = { persistent: true, ready: { log: 'Ready' } }
const LATEST = 16
const VERSIONS = { next: '^16.0.0', 'eslint-config-next': '^16.0.0' }
const LINT = 'next lint'

type Manifest = Record<string, Record<string, string> | undefined>

const upgraded = (root: string, project: DescribedProject, changes: string[]) => {
    const path = posix.join(project.folder, 'package.json')
    let before: string
    try {
        before = readFileSync(join(root, path), 'utf8')
    } catch {
        return undefined
    }
    const manifest = JSON.parse(before) as Manifest
    const listed = { ...manifest['dependencies'], ...manifest['devDependencies'] }
    const major = listed['next'] === undefined ? undefined : majorVersion(listed['next'])
    if (major === undefined || major >= LATEST) return undefined
    let text = withVersions(before, VERSIONS)
    changes.push(`${project.name}: next ${listed['next']} is now ${VERSIONS.next}`)
    const scripts = Object.entries(manifest['scripts'] ?? {}).filter(([, command]) =>
        command.includes(LINT),
    )
    for (const [name, command] of scripts) {
        const replaced = command.replaceAll(LINT, 'eslint .')
        text = text.replace(JSON.stringify(command), JSON.stringify(replaced))
        changes.push(
            `${project.name}: the ${name} script runs eslint . instead of next lint, which Next.js 16 removed${listed['eslint'] === undefined ? '; add eslint to devDependencies' : ''}`,
        )
    }
    return { path, contents: text }
}

const outputs = (folder: string, config: string): string[] | undefined => {
    const distDir = readOption(config, 'distDir')
    if (distDir === null) return undefined
    const output = outputGlob(folder, distDir ?? '.next')
    return output ? [output, `!${output.replace(/\*\*$/, 'cache/**')}`] : undefined
}

export default definePlugin({
    watch: ['**/next.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const start = taskName(settings, 'start', 'start')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'next.config')
            if (!file) return []
            const found = outputs(
                project.folder,
                readFileSync(join(root, project.folder, file), 'utf8'),
            )
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: 'next build',
                    ...(found ? { settings: { outputs: found } } : {}),
                }),
                ...toolTask(root, project, { name: dev, command: 'next dev', settings: READY }),
                ...toolTask(root, project, {
                    name: start,
                    command: 'next start',
                    settings: build ? { ...READY, dependsOn: [build] } : READY,
                }),
            ]
        })
    },
    upgrade: (projects, { root }) => {
        const changes: string[] = []
        const files = projects
            .map((project) => upgraded(root, project, changes))
            .filter((file): file is SyncedFile => file !== undefined)
        return { files, changes }
    },
})
