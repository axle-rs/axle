import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import {
    findConfig,
    outputGlob,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const FOLDERS = { outputFolder: 'playwright-report', outputDir: 'test-results' }

const outputs = (folder: string, config: string) => {
    const found = Object.entries(FOLDERS).map(([key, fallback]) => {
        const value = readOption(config, key)
        return value === null ? undefined : outputGlob(folder, value ?? fallback)
    })
    return found.every((output) => output !== undefined) ? found : undefined
}

export default definePlugin({
    watch: ['**/playwright.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const e2e = taskName(settings, 'e2e', 'e2e')
        const cache = settings['cache'] ?? false
        if (typeof cache !== 'boolean') {
            throw new TypeError(
                `the setting cache has to be true or false, not ${JSON.stringify(cache)}`,
            )
        }
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'playwright.config')
            if (!file) return []
            const found = outputs(
                project.folder,
                readFileSync(join(root, project.folder, file), 'utf8'),
            )
            const task: TaskSettings = {
                cache,
                passThroughEnv: ['PLAYWRIGHT_*'],
                ...(found ? { outputs: found } : {}),
            }
            return toolTask(root, project, {
                name: e2e,
                command: 'playwright test',
                settings: task,
            })
        })
    },
})
