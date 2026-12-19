import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

const section = (config: string, name: string) =>
    new RegExp(`(?<![\\w$.])${name}\\s*:`).test(config)

export default definePlugin({
    watch: ['**/cypress.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const e2e = taskName(settings, 'e2e', 'e2e')
        const component = taskName(settings, 'component', 'component')
        const open = taskName(settings, 'open', 'e2e:open')
        const cache = settings['cache'] ?? false
        if (typeof cache !== 'boolean') {
            throw new TypeError(
                `the setting cache has to be true or false, not ${JSON.stringify(cache)}`,
            )
        }
        const task: TaskSettings = {
            cache,
            passThroughEnv: ['CYPRESS_*'],
            outputs: ['cypress/screenshots/**', 'cypress/videos/**'],
        }
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'cypress.config')
            if (!file) return []
            const config = readFileSync(join(root, project.folder, file), 'utf8')
            return [
                ...(section(config, 'e2e')
                    ? [
                          ...toolTask(root, project, {
                              name: e2e,
                              command: 'cypress run',
                              settings: task,
                          }),
                          ...toolTask(root, project, {
                              name: open,
                              command: 'cypress open',
                              settings: { interactive: true, cache: false },
                          }),
                      ]
                    : []),
                ...(section(config, 'component')
                    ? toolTask(root, project, {
                          name: component,
                          command: 'cypress run --component',
                          settings: task,
                      })
                    : []),
            ]
        })
    },
})
