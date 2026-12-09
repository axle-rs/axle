import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

const configured = (root: string, folder: string) => {
    if (findConfig(root, folder, 'vitest.config')) return true
    const vite = findConfig(root, folder, 'vite.config')
    return (
        vite !== undefined &&
        /(?<![\w$.])test\s*:/.test(readFileSync(join(root, folder, vite), 'utf8'))
    )
}

export default definePlugin({
    watch: ['**/vitest.config.*', '**/vite.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const test = taskName(settings, 'test', 'test')
        return projects
            .filter((project) => configured(root, project.folder))
            .flatMap((project) =>
                toolTask(root, project, {
                    name: test,
                    command: 'vitest run',
                    scripts: ['vitest'],
                    settings: { outputs: ['coverage/**'], arguments: ['{testFiles}'] },
                }),
            )
    },
})
