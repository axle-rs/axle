import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    outputsFrom,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

export default definePlugin({
    watch: ['**/rspack.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'rspack.config')
            if (!file) return []
            const config = readFileSync(join(root, project.folder, file), 'utf8')
            const found = outputsFrom(project.folder, config, 'path', 'dist')
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: 'rspack build',
                    scripts: ['rspack'],
                    ...(found ? { settings: { outputs: found } } : {}),
                }),
                ...(config.includes('devServer')
                    ? toolTask(root, project, {
                          name: dev,
                          command: 'rspack serve',
                          scripts: ['rspack dev'],
                          settings: { persistent: true, ready: { log: 'compiled' } },
                      })
                    : []),
            ]
        })
    },
})
