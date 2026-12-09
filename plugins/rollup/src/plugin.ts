import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    outputGlob,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const EXTENSIONS = ['js', 'mjs', 'cjs']

const outputs = (folder: string, config: string): string[] | undefined => {
    const dir = readOption(config, 'dir')
    const file = readOption(config, 'file')
    if (dir === null || file === null || (dir === undefined && file === undefined)) return undefined
    const found = [
        dir === undefined ? undefined : outputGlob(folder, dir),
        file === undefined ? undefined : outputGlob(folder, file)?.replace(/\/\*\*$/, ''),
    ].filter((output) => output !== undefined)
    return found.length > 0 ? found : undefined
}

export default definePlugin({
    watch: ['**/rollup.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'rollup.config', EXTENSIONS)
            if (!file) return []
            const found = outputs(
                project.folder,
                readFileSync(join(root, project.folder, file), 'utf8'),
            )
            return toolTask(root, project, {
                name: build,
                command: 'rollup --config',
                scripts: ['rollup -c'],
                ...(found ? { settings: { outputs: found } } : {}),
            })
        })
    },
})
