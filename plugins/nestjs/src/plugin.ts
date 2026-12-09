import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import { PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

export default definePlugin({
    watch: ['**/nest-cli.json', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const start = taskName(settings, 'start', 'start')
        const apps = projects.filter((project) =>
            existsSync(join(root, project.folder, 'nest-cli.json')),
        )
        return apps.flatMap((project) => [
            ...toolTask(root, project, {
                name: build,
                command: 'nest build',
                settings: { outputs: ['dist/**'] },
            }),
            ...toolTask(root, project, {
                name: dev,
                command: 'nest start --watch',
                scripts: ['nest start -w'],
                settings: { persistent: true, ready: { log: 'successfully started' } },
            }),
            ...toolTask(root, project, {
                name: start,
                command: 'nest start',
                settings: { persistent: true, ready: { log: 'successfully started' } },
            }),
        ])
    },
})
