import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

export default definePlugin({
    watch: ['**/.storybook/main.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build-storybook')
        const dev = taskName(settings, 'dev', 'storybook')
        return projects.flatMap((project) =>
            !findConfig(root, join(project.folder, '.storybook'), 'main')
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
                          command: 'storybook dev',
                          scripts: ['storybook dev -p 6006'],
                          settings: { persistent: true, ready: { log: 'started' } },
                      }),
                  ],
        )
    },
})
