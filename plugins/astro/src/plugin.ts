import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import {
    findConfig,
    outputsFrom,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const READY: TaskSettings = { persistent: true, ready: { log: 'Local' } }

export default definePlugin({
    watch: ['**/astro.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const preview = taskName(settings, 'preview', 'preview')
        const check = taskName(settings, 'typecheck', 'typecheck')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'astro.config')
            if (!file) return []
            const config = readFileSync(join(root, project.folder, file), 'utf8')
            const found = outputsFrom(project.folder, config, 'outDir', 'dist')
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: 'astro build',
                    ...(found ? { settings: { outputs: found } } : {}),
                }),
                ...toolTask(root, project, {
                    name: dev,
                    command: 'astro dev',
                    scripts: ['astro'],
                    settings: READY,
                }),
                ...toolTask(root, project, {
                    name: preview,
                    command: 'astro preview',
                    settings: build ? { ...READY, dependsOn: [build] } : READY,
                }),
                ...toolTask(root, project, {
                    name: check,
                    command: 'astro check',
                    settings: build ? { outputs: [], dependsOn: [build] } : { outputs: [] },
                }),
            ]
        })
    },
})
