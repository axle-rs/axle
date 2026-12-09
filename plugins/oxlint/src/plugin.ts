import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

const configured = (root: string, folder: string) =>
    existsSync(join(root, folder, '.oxlintrc.json')) ||
    findConfig(root, folder, 'oxlint.config') !== undefined

export default definePlugin({
    watch: ['**/.oxlintrc.json', '**/oxlint.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint')
        return projects
            .filter((project) => configured(root, project.folder))
            .flatMap((project) =>
                toolTask(root, project, {
                    name: lint,
                    command: 'oxlint',
                    scripts: ['oxlint .'],
                    settings: {
                        inputs: ['default', '{root}/.oxlintrc.json', '{root}/oxlint.config.*'],
                        outputs: [],
                    },
                }),
            )
    },
})
