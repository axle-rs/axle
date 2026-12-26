import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    PACKAGE_FILES,
    packageJson,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const DEV = 'storybook dev'
const ON_ITS_PORT = /^\s*storybook\s+dev\s+-p\s+6006\s*$/

export default definePlugin({
    watch: ['**/.storybook/main.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build-storybook')
        const dev = taskName(settings, 'dev', 'storybook')
        return projects.flatMap((project) => {
            const script =
                dev === false ? undefined : packageJson(root, project.folder)?.scripts?.[dev]
            const ported = typeof script === 'string' && ON_ITS_PORT.test(script)
            return !findConfig(root, join(project.folder, '.storybook'), 'main')
                ? []
                : [
                      ...toolTask(root, project, {
                          name: build,
                          command: 'storybook build',
                          settings: {
                              inputs: ['default', '.storybook/**'],
                              outputs: ['storybook-static/**'],
                          },
                      }),
                      ...toolTask(root, project, {
                          name: dev,
                          command: ported ? `${DEV} -p 6006` : DEV,
                          settings: { persistent: true, ready: { log: 'Local:' } },
                      }),
                  ]
        })
    },
})
