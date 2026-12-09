import { readFileSync } from 'node:fs'
import { join, posix, win32 } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import {
    findConfig,
    hasDependency,
    outputGlob,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const READY: TaskSettings = { persistent: true, ready: { log: 'Local' } }

const outputs = (folder: string, config: string): string[] | undefined => {
    const root = readOption(config, 'root')
    const outDir = readOption(config, 'outDir')
    if (root === null || outDir === null) return undefined
    const dir = outDir ?? 'dist'
    const output = outputGlob(folder, win32.isAbsolute(dir) ? dir : posix.join(root ?? '.', dir))
    return output ? [output] : undefined
}

const ownedElsewhere = (root: string, folder: string) =>
    findConfig(root, folder, 'react-router.config') !== undefined ||
    hasDependency(root, folder, '@sveltejs/kit')

export default definePlugin({
    watch: ['**/vite.config.*', '**/react-router.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const preview = taskName(settings, 'preview', 'preview')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'vite.config')
            if (!file || ownedElsewhere(root, project.folder)) return []
            const config = readFileSync(join(root, project.folder, file), 'utf8')
            const found = outputs(project.folder, config)
            const built = toolTask(root, project, {
                name: build,
                command: 'vite build',
                ...(found ? { settings: { outputs: found } } : {}),
            })
            if (readOption(config, 'lib') !== undefined) return built
            return [
                ...built,
                ...toolTask(root, project, {
                    name: dev,
                    command: 'vite',
                    scripts: ['vite dev', 'vite serve'],
                    settings: READY,
                }),
                ...toolTask(root, project, {
                    name: preview,
                    command: 'vite preview',
                    settings: build ? { ...READY, dependsOn: [build] } : READY,
                }),
            ]
        })
    },
})
