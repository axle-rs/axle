import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import { PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

const CONFIGS = ['biome.json', 'biome.jsonc']

const SETTINGS: TaskSettings = {
    inputs: ['default', ...CONFIGS.map((file) => `{root}/${file}`)],
    outputs: [],
}

export default definePlugin({
    watch: CONFIGS.map((file) => `**/${file}`).concat(PACKAGE_FILES),
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint')
        const check = taskName(settings, 'check', 'check')
        return projects.flatMap((project) =>
            CONFIGS.some((file) => existsSync(join(root, project.folder, file)))
                ? [
                      ...toolTask(root, project, {
                          name: lint,
                          command: 'biome lint .',
                          scripts: ['biome lint'],
                          settings: SETTINGS,
                      }),
                      ...toolTask(root, project, {
                          name: check,
                          command: 'biome check .',
                          scripts: ['biome check'],
                          settings: SETTINGS,
                      }),
                  ]
                : [],
        )
    },
})
