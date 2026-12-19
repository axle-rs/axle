import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    PACKAGE_FILES,
    packageJson,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const ALONGSIDE = 'lint:oxlint'

const configured = (root: string, folder: string) =>
    existsSync(join(root, folder, '.oxlintrc.json')) ||
    findConfig(root, folder, 'oxlint.config') !== undefined

export default definePlugin({
    watch: ['**/.oxlintrc.json', '**/oxlint.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint')
        return projects
            .filter((project) => configured(root, project.folder))
            .flatMap((project) => {
                const task = (name: string | false) =>
                    toolTask(root, project, {
                        name,
                        command: 'oxlint',
                        scripts: ['oxlint .'],
                        settings: {
                            inputs: ['default', '{root}/.oxlintrc.json', '{root}/oxlint.config.*'],
                            outputs: [],
                        },
                    })
                const found = task(lint)
                if (found.length > 0 || lint !== 'lint') return found
                const script = packageJson(root, project.folder)?.scripts?.['lint']
                return typeof script === 'string' && !script.includes('oxlint')
                    ? task(ALONGSIDE)
                    : found
            })
    },
})
